//! An interactive peer for `histor replica receive`: each frame home
//! answers is read as it comes, so a test answers need pages as a sender
//! does; and what a test reads of home's tree after. Admission's tests
//! share it. Only a `failpoints` build reads the self-owned enrollment a
//! test can write.
#![cfg_attr(not(feature = "failpoints"), allow(dead_code))]

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::canonical;
use crate::replica_chain::Objects;
use crate::replica_peer::{json, Home, HELLO, NEXT, REFUSED};

pub const RECORD: u8 = 0x03;
pub const NEED: u8 = 0x04;
pub const OBJECT: u8 = 0x05;
pub const GONE: u8 = 0x06;
pub const COMMIT: u8 = 0x07;
pub const RECEIPT: u8 = 0x08;
pub const ABORT: u8 = 0x0c;
pub const DATA: u8 = 0x0d;

/// A running `receive` the test speaks to frame by frame.
pub struct Peer {
    pub child: Child,
    stdin: Option<ChildStdin>,
    frames: Receiver<(u8, Vec<u8>)>,
}

const WAIT: Duration = Duration::from_secs(30);

impl Peer {
    pub fn start(cmd: &mut Command) -> Peer {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let mut out = child.stdout.take().unwrap();
        let (tx, frames) = mpsc::channel();
        std::thread::spawn(move || loop {
            let mut head = [0u8; 5];
            if out.read_exact(&mut head).is_err() {
                return;
            }
            let mut payload = vec![0u8; u32::from_be_bytes(head[..4].try_into().unwrap()) as usize];
            if out.read_exact(&mut payload).is_err() || tx.send((head[4], payload)).is_err() {
                return;
            }
        });
        Peer {
            child,
            stdin,
            frames,
        }
    }

    /// Sends raw bytes; a home that has gone is not an error here.
    pub fn raw(&mut self, bytes: &[u8]) {
        if let Some(s) = self.stdin.as_mut() {
            let _ = s.write_all(bytes).and_then(|_| s.flush());
        }
    }

    pub fn send(&mut self, kind: u8, v: &Value) {
        self.raw(&json(kind, v));
    }

    /// The next frame home sends, its control payload parsed, or `None`
    /// once home's output ends.
    pub fn recv(&mut self) -> Option<(u8, Value)> {
        let (t, p) = match self.frames.recv_timeout(WAIT) {
            Ok(f) => f,
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            Err(e) => panic!("home sent nothing for {WAIT:?}: {e}"),
        };
        let v: Value = serde_json::from_slice(&p).unwrap();
        assert_eq!(canonical(&v), p, "home sent a non-canonical payload");
        Some((t, v))
    }

    /// Sends the hello and returns the state frames of `scopes`.
    pub fn hello(&mut self, scopes: Vec<Value>) -> Vec<Value> {
        let n = scopes.len();
        self.send(HELLO, &crate::replica_peer::hello(scopes));
        (0..n)
            .map(|_| self.recv().expect("a state frame").1)
            .collect()
    }

    /// Sends one object: its header and its data in frames of `chunk`.
    pub fn object(&mut self, id: &str, bytes: &[u8], chunk: usize) {
        self.send(OBJECT, &json!({"id": id, "size": bytes.len().to_string()}));
        for c in bytes.chunks(chunk.max(1)) {
            self.raw(&crate::replica_peer::frame(DATA, c));
        }
    }

    /// Sends a record and answers each need page, an id from `have` with
    /// its bytes and any other with `gone`, until home's empty page; the
    /// pages it asked, or the frame that ended the exchange instead.
    pub fn record(
        &mut self,
        bytes: &[u8],
        have: &Objects,
    ) -> Result<Vec<Vec<String>>, (u8, Value)> {
        self.raw(&crate::replica_peer::frame(RECORD, bytes));
        self.answer(have)
    }

    /// Answers need pages until home's empty page.
    pub fn answer(&mut self, have: &Objects) -> Result<Vec<Vec<String>>, (u8, Value)> {
        let mut pages = Vec::new();
        loop {
            let Some((t, v)) = self.recv() else {
                return Err((0, Value::Null));
            };
            if t != NEED {
                return Err((t, v));
            }
            let ids: Vec<String> = v["ids"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_str().unwrap().into())
                .collect();
            if ids.is_empty() {
                return Ok(pages);
            }
            for id in &ids {
                match have.get(id) {
                    Some(b) => self.object(id, b, 1 << 20),
                    None => self.send(GONE, &json!({"id": id})),
                }
            }
            pages.push(ids);
        }
    }

    /// Sends `commit` and returns home's answer.
    pub fn commit(&mut self) -> (u8, Value) {
        self.send(COMMIT, &json!({}));
        self.recv().expect("a receipt or a refusal")
    }

    /// Sends each record of a unit, answering its pages, then commits.
    pub fn unit(&mut self, records: &[&[u8]], have: &Objects) -> (u8, Value) {
        for r in records {
            if let Err(f) = self.record(r, have) {
                return f;
            }
        }
        self.commit()
    }

    pub fn next(&mut self) {
        self.send(NEXT, &json!({}));
    }

    /// Waits at most `limit` for home to exit with its input still open,
    /// and returns the exit and stderr.
    pub fn exit_within(mut self, limit: Duration) -> (Option<i32>, String) {
        let code = crate::replica_peer::exits_within(&mut self.child, limit);
        let mut err = String::new();
        if let Some(mut e) = self.child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        (code, err)
    }

    /// Waits at most `limit` for home to exit, killing it after: its status
    /// when it exited on its own, `None` when it had to be killed.
    pub fn status_within(mut self, limit: Duration) -> Option<std::process::ExitStatus> {
        let start = std::time::Instant::now();
        while start.elapsed() < limit {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        None
    }

    /// Closes the input and returns the exit, the frames left and stderr.
    pub fn finish(mut self) -> (i32, Vec<(u8, Value)>, String) {
        drop(self.stdin.take());
        let mut rest = Vec::new();
        while let Some(f) = self.recv() {
            rest.push(f);
        }
        let mut err = String::new();
        if let Some(mut e) = self.child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        let code = self.child.wait().unwrap().code().unwrap_or(-1);
        (code, rest, err)
    }
}

/// Whether this is the child the test `name` runs itself in: a test that
/// streams much through this process runs in a child of its own, so the
/// memory it leaves resident does not count in the peak `ru_maxrss` the
/// bounded-memory tests read, which a forked child starts from. In the
/// parent this runs the child, asserts it passed, and returns `false`.
pub fn isolated(name: &str) -> bool {
    const CHILD: &str = "HISTOR_TEST_ISOLATED";
    if std::env::var_os(CHILD).is_some() {
        return true;
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--test-threads=1", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("1 passed"),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    false
}

/// Waits for a `failpoints` build to stop at the paused point `name`.
pub fn paused(dir: &Path, name: &str) {
    let start = std::time::Instant::now();
    while !dir.join(name).exists() {
        assert!(start.elapsed() < WAIT, "home never reached {name}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Lets a paused point go on.
pub fn resume(dir: &Path, name: &str) {
    fs::remove_file(dir.join(name)).unwrap();
}

/// A receive of `h` with `HISTOR_FAILPOINT` set to `directives` and its
/// pause directory, which it returns.
pub fn armed(h: &Home, directives: &str) -> (Command, PathBuf) {
    let dir = h.env.dir.join("pause");
    fs::create_dir_all(&dir).unwrap();
    let mut cmd = h.command(&[]);
    cmd.env("HISTOR_FAILPOINT", directives)
        .env("HISTOR_FAILPOINT_PAUSE", &dir);
    (cmd, dir)
}

/// The one buffer file of a session in the incoming directory of `scope`.
pub fn buffer(h: &Home, scope: &str, n: u32) -> PathBuf {
    let epoch = incoming(h).join(format!("{scope}.e1"));
    let session = fs::read_dir(&epoch)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    session.join(n.to_string())
}

/// Ends a session at `bye` and checks it exits 0 with nothing more sent.
pub fn bye(mut p: Peer) {
    p.send(crate::replica_peer::BYE, &json!({}));
    let (code, rest, err) = p.finish();
    assert_eq!((code, rest.len()), (0, 0), "{rest:?} {err}");
}

/// The object file of `id` in vault `v`.
pub fn object_file(v: &Path, id: &str) -> PathBuf {
    let hex = id.trim_start_matches("object:");
    let dir = v.join("objects/sha256").join(&hex[..2]);
    dir.join(format!("{}.zst", &hex[2..]))
}

/// A receipt's head, `(seq, head)`.
pub fn receipt(f: &(u8, Value)) -> (u64, String) {
    assert_eq!(f.0, RECEIPT, "{f:?}");
    let h = &f.1["head"];
    (
        h["seq"].as_str().unwrap().parse().unwrap(),
        h["head"].as_str().unwrap().into(),
    )
}

/// A refused frame's code.
pub fn refused(f: &(u8, Value)) -> &str {
    assert_eq!(f.0, REFUSED, "{f:?}");
    f.1["code"].as_str().unwrap()
}

/// Every regular file below `dir`, by its path from `dir`.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            match fs::symlink_metadata(&p) {
                Ok(m) if m.is_dir() => todo.push(p),
                _ => out.push(p.strip_prefix(dir).unwrap().to_path_buf()),
            }
        }
    }
    out.sort();
    out
}

/// The record and object files of an epoch's vault, what a refusal leaves
/// unchanged.
pub fn held(vault: &Path) -> Vec<PathBuf> {
    let mut out = files(&vault.join("records"));
    out.extend(files(&vault.join("objects")));
    out
}

/// The buffer files left below `h`'s `incoming`: a cut or refused unit
/// leaves none, while its session lives too. §FS-replica.14 item 5
pub fn buffers(h: &Home) -> Vec<PathBuf> {
    files(&incoming(h))
}

/// What a refusal of `scope` leaves: its vault's records and objects as
/// `before`, no vault at all when `before` is empty, its `tmp/` empty, and
/// no buffer. §FS-replica.14 item 5 §FS-replica.6 item 7
pub fn unchanged(h: &Home, scope: &str, before: &[PathBuf]) {
    let v = vault(h, scope);
    assert_eq!(held(&v), before, "the vault's records and objects");
    assert_eq!(v.exists(), !before.is_empty(), "a vault only once admitted");
    assert_eq!(files(&v.join("tmp")), Vec::<PathBuf>::new(), "V/tmp");
    assert_eq!(buffers(h), Vec::<PathBuf>::new(), "the buffers");
}

/// An epoch's vault under `h`'s tree.
pub fn vault(h: &Home, scope: &str) -> PathBuf {
    h.tree.join(format!("{scope}.e1"))
}

/// The incoming directory beside `h`'s tree.
pub fn incoming(h: &Home) -> PathBuf {
    h.tree.parent().unwrap().join("incoming")
}

/// The session directories left in `incoming`, which a session removes.
pub fn sessions_left(h: &Home) -> usize {
    fs::read_dir(incoming(h))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| fs::read_dir(e.path()).map(|d| d.count()).unwrap_or(0))
        .sum()
}

/// The ledger lines of `h`'s tree, each checked canonical and within 4 KiB.
pub fn ledger(h: &Home) -> Vec<Value> {
    let mut out = Vec::new();
    for f in files(&h.tree)
        .into_iter()
        .filter(|f| f.to_string_lossy().contains(".ledger."))
    {
        for line in fs::read(h.tree.join(f))
            .unwrap()
            .split_inclusive(|b| *b == b'\n')
        {
            assert!(line.len() <= 4096);
            let v: Value = serde_json::from_slice(line).unwrap();
            assert_eq!(canonical(&v), line, "a ledger line is canonical");
            out.push(v);
        }
    }
    out
}
