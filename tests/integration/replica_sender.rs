//! A synthetic origin and its sender configuration, and a scripted home that
//! plays the protocol against `histor replica send --stdio` frame by frame,
//! so a test can answer, misbehave or stop at any point.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::{canonical, head, read_record, record_path, sha256, Env};

pub const HELLO: u8 = 0x01;
pub const STATE: u8 = 0x02;
pub const RECORD: u8 = 0x03;
pub const NEED: u8 = 0x04;
pub const OBJECT: u8 = 0x05;
pub const GONE: u8 = 0x06;
pub const COMMIT: u8 = 0x07;
pub const RECEIPT: u8 = 0x08;
pub const REFUSED: u8 = 0x09;
pub const NEXT: u8 = 0x0a;
pub const BYE: u8 = 0x0b;
pub const ABORT: u8 = 0x0c;
pub const DATA: u8 = 0x0d;

/// A pin no test runs: the sender in these tests verifies nothing.
const PIN: &str =
    "/usr/bin/true@sha256:0000000000000000000000000000000000000000000000000000000000000000";

/// One origin: a temporary home with a scope `work`, and a sender
/// configuration whose state directory is beside it.
pub struct Origin {
    pub env: Env,
    pub vault: PathBuf,
    pub scope: String,
    pub config: PathBuf,
    pub state: PathBuf,
}

impl Origin {
    pub fn new(tag: &str) -> Origin {
        let env = Env::new(tag);
        let vault = env.init("work");
        Origin::with(env, vault)
    }

    /// An origin of the vault at `vault`, in `env`.
    pub fn with(env: Env, vault: PathBuf) -> Origin {
        let scope = read_record(&vault, &head(&vault))["scope"]
            .as_str()
            .unwrap()
            .to_string();
        let o = Origin {
            config: env.dir.join("sender.toml"),
            state: env.dir.join("state"),
            env,
            vault,
            scope,
        };
        o.configure(&[("work", &o.scope.clone(), &o.vault.clone())], "");
        o
    }

    pub fn uid(&self) -> u32 {
        fs::metadata(&self.vault).unwrap().uid()
    }

    /// Writes the configuration with `rows` and `extra` top-level lines.
    pub fn configure(&self, rows: &[(&str, &str, &Path)], extra: &str) {
        let mut t = format!(
            "schema = \"histor.sender.v1\"\norganization = \"demo\"\norigin_uid = {}\n\
             state = \"{}\"\nmax_record_bytes = 65536\nmax_object_bytes = 1048576\n\
             ack_verifier = \"{PIN}\"\ncontrol_verifier = \"{PIN}\"\n{extra}",
            self.uid(),
            self.state.display()
        );
        for (name, id, vault) in rows {
            t.push_str(&format!(
                "\n[[scope]]\nname = \"{name}\"\nid = \"{id}\"\nvault = \"{}\"\n",
                vault.display()
            ));
        }
        fs::write(&self.config, t).unwrap();
    }

    /// `histor replica send --config <this>`, then `args`, its observations
    /// aged first, so every record already written has passed the hold.
    pub fn command(&self, args: &[&str]) -> Command {
        self.age();
        self.unaged(args)
    }

    /// `histor replica send --config <this>`, then `args`, with the
    /// observations left as the sender wrote them.
    pub fn unaged(&self, args: &[&str]) -> Command {
        let mut cmd = self.env.command(&["replica", "send", "--config"]);
        cmd.arg(&self.config).args(args);
        cmd
    }

    /// Starts `send --stdio` with a scripted home on its other end.
    pub fn stdio(&self, args: &[&str]) -> Peer {
        let mut cmd = self.command(&["--stdio"]);
        cmd.args(args);
        Peer::spawn(cmd)
    }

    /// The canonical bytes of record `id` in the origin vault.
    pub fn record_bytes(&self, id: &str) -> Vec<u8> {
        fs::read(record_path(&self.vault, id)).unwrap()
    }

    /// The results the last run logged, one per scope.
    pub fn logged(&self) -> Vec<Value> {
        let text = fs::read_to_string(self.state.join("log.jsonl")).unwrap_or_default();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let last = lines.last().map(|l| l["at"].clone());
        lines
            .into_iter()
            .filter(|l| Some(&l["at"]) == last.as_ref())
            .map(|l| l["result"].clone())
            .collect()
    }

    /// The stored state of this origin's scope.
    pub fn stored(&self) -> Value {
        let p = self
            .state
            .join("scopes")
            .join(&self.scope)
            .join("state.json");
        serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
    }
}

/// A head as the wire writes it.
pub fn head_of(seq: u64, id: &str) -> Value {
    json!({"seq": seq.to_string(), "head": id})
}

/// A state frame of `scope` with `verdict` and home's `head`.
pub fn state(scope: &str, verdict: &str, head: Value) -> Value {
    json!({
        "scope": scope, "epoch": "1", "verdict": verdict, "code": null, "head": head,
        "fork_seq": null, "max_record_bytes": "65536", "max_object_bytes": "1048576",
        "session_bytes": "16777216", "repair": false, "acks": [], "resume": null,
        "control": null,
    })
}

/// A refused state frame of `scope` with `code`; a forbidden scope has no
/// epoch.
pub fn refused_state(scope: &str, code: &str) -> Value {
    let mut v = state(scope, "refused", Value::Null);
    v["code"] = json!(code);
    if code == "scope_forbidden" {
        v["epoch"] = Value::Null;
    }
    v
}

/// What the sender answered for one needed id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Object(String, Vec<u8>),
    Gone(String),
}

/// The scripted home: frames from the sender arrive on a channel, so a read
/// never waits past its limit, and the sender is killed when the peer drops.
/// A gated peer reads a frame only when one is asked for, so a sender whose
/// frame passes the pipe's buffer waits inside it until the test reads on.
pub struct Peer {
    child: Child,
    to: Option<ChildStdin>,
    from: Receiver<(u8, Vec<u8>)>,
    ask: Option<Sender<()>>,
}

impl Peer {
    pub fn spawn(cmd: Command) -> Peer {
        Peer::start(cmd, false)
    }

    pub fn gated(cmd: Command) -> Peer {
        Peer::start(cmd, true)
    }

    fn start(mut cmd: Command, gated: bool) -> Peer {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = child.stdout.take().unwrap();
        let (tx, from) = mpsc::channel();
        let (ask, asked) = mpsc::channel::<()>();
        std::thread::spawn(move || loop {
            if gated && asked.recv().is_err() {
                return;
            }
            let mut h = [0u8; 5];
            if out.read_exact(&mut h).is_err() {
                return;
            }
            let mut p = vec![0u8; u32::from_be_bytes(h[..4].try_into().unwrap()) as usize];
            if out.read_exact(&mut p).is_err() || tx.send((h[4], p)).is_err() {
                return;
            }
        });
        Peer {
            to: child.stdin.take(),
            child,
            from,
            ask: gated.then_some(ask),
        }
    }

    /// The sender's next frame; `None` once it ended its output.
    pub fn next(&mut self) -> Option<(u8, Vec<u8>)> {
        if let Some(ask) = &self.ask {
            let _ = ask.send(());
        }
        match self.from.recv_timeout(Duration::from_secs(30)) {
            Ok(f) => Some(f),
            Err(mpsc::RecvTimeoutError::Disconnected) => None,
            Err(mpsc::RecvTimeoutError::Timeout) => panic!("the sender sent nothing for 30 s"),
        }
    }

    /// The next frame, which must be of `kind`; a control payload parsed.
    pub fn expect(&mut self, kind: u8) -> Value {
        let (k, p) = self.next().expect("the sender ended its output");
        assert_eq!(k, kind, "frame {k:#04x} where {kind:#04x} was due");
        match kind {
            RECORD | DATA => Value::from(p.len()),
            _ => {
                let v: Value = serde_json::from_slice(&p).unwrap();
                assert_eq!(canonical(&v), p, "a non-canonical payload");
                v
            }
        }
    }

    /// The next record frame's bytes.
    pub fn record(&mut self) -> Vec<u8> {
        let (k, p) = self.next().expect("the sender ended its output");
        assert_eq!(k, RECORD, "frame {k:#04x} where a record was due");
        p
    }

    /// The sender's answer to one needed id: an object frame and its data,
    /// checked to hash to its id, or `gone`.
    pub fn answer(&mut self) -> Sent {
        let (k, p) = self.next().expect("the sender ended its output");
        let h: Value = serde_json::from_slice(&p).unwrap();
        let id = h["id"].as_str().unwrap().to_string();
        if k == GONE {
            return Sent::Gone(id);
        }
        assert_eq!(k, OBJECT, "frame {k:#04x} where an answer was due");
        let size: usize = h["size"].as_str().unwrap().parse().unwrap();
        let mut bytes = Vec::new();
        while bytes.len() < size {
            let (k, p) = self.next().expect("the sender ended inside an object");
            assert_eq!(k, DATA);
            assert!(p.len() <= 1 << 20);
            bytes.extend(p);
        }
        let hashed = format!("object:{}", sha256(&bytes));
        assert_eq!(id, hashed, "plaintext hashes to the id");
        Sent::Object(id, bytes)
    }

    /// Plays home for one unit, `records` its `(seq, id)` in order: each
    /// record frame must be the origin's bytes, and home needs, in one page,
    /// every object it names that `have` lacks; then `commit` and the
    /// receipt of the last record. `have` is what home never asks for: what
    /// it was sent, and the targets of each intent it has read. A `gone`
    /// stages nothing, so a later record that names the id asks again, as
    /// home does (§FS-replica.6 item 3). The answers, in order.
    pub fn unit(
        &mut self,
        o: &Origin,
        records: &[(u64, &str)],
        have: &mut BTreeSet<String>,
    ) -> Vec<Sent> {
        let mut answers = Vec::new();
        for (_, id) in records {
            assert_eq!(self.record(), o.record_bytes(id));
            let rec = read_record(&o.vault, id);
            let strings = |v: &Value| -> Vec<String> {
                v.as_array()
                    .into_iter()
                    .flatten()
                    .map(|x| x.as_str().unwrap().to_string())
                    .collect()
            };
            let need: Vec<String> = strings(&rec["objects"])
                .into_iter()
                .filter(|x| !have.contains(x))
                .collect();
            if !need.is_empty() {
                self.send(NEED, &json!({ "ids": need }));
                for _ in &need {
                    let a = self.answer();
                    if let Sent::Object(got, _) = &a {
                        have.insert(got.clone());
                    }
                    answers.push(a);
                }
            }
            self.send(NEED, &json!({"ids": []}));
            if rec["kind"] == "erase-intent" {
                have.extend(strings(&rec["erasure"]["targets"]));
            }
        }
        self.expect(COMMIT);
        let (seq, last) = records.last().unwrap();
        let head = head_of(*seq, last);
        self.send(
            RECEIPT,
            &json!({"scope": o.scope, "epoch": "1", "head": head}),
        );
        answers
    }

    pub fn raw(&mut self, bytes: &[u8]) {
        let _ = self.to.as_mut().unwrap().write_all(bytes);
        let _ = self.to.as_mut().unwrap().flush();
    }

    pub fn send(&mut self, kind: u8, v: &Value) {
        self.raw(&crate::replica_peer::json(kind, v));
    }

    /// Closes home's end and waits for the sender: its exit and stderr.
    pub fn finish(mut self) -> (i32, Vec<u8>) {
        drop(self.to.take());
        while self.next().is_some() {}
        let code = crate::replica_peer::exits_within(&mut self.child, Duration::from_secs(30));
        let mut err = Vec::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_end(&mut err)
            .unwrap();
        (code.expect("the sender did not exit"), err)
    }
}

impl Peer {
    /// Closes home's end and waits for a sender that must have aborted at
    /// a failpoint.
    #[cfg(feature = "failpoints")]
    pub fn aborted(mut self) {
        drop(self.to.take());
        while self.next().is_some() {}
        let status = self.child.wait().unwrap();
        assert_eq!(status.code(), None, "the sender did not abort: {status}");
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
