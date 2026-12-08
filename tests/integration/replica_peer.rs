//! A scripted frame speaker for `histor replica receive`, and the synthetic
//! home it speaks to: a receiving tree, `incoming`, a control directory
//! with signed epoch controls, a session lock and an enrollment. The
//! handshake, admission and erasure tests share it. A session needs the
//! self-owned enrollment only a `failpoints` build reads, so a default
//! build uses part of it.
#![cfg_attr(not(feature = "failpoints"), allow(dead_code))]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::{canonical, sha256, Env};

pub const HELLO: u8 = 0x01;
pub const STATE: u8 = 0x02;
pub const REFUSED: u8 = 0x09;
pub const NEXT: u8 = 0x0a;
pub const BYE: u8 = 0x0b;

/// One frame: a big-endian u32 length, the type and the payload.
pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = (payload.len() as u32).to_be_bytes().to_vec();
    f.push(kind);
    f.extend_from_slice(payload);
    f
}

/// A control frame of `v`'s canonical bytes.
pub fn json(kind: u8, v: &Value) -> Vec<u8> {
    frame(kind, &canonical(v))
}

/// The frames of `bytes`, each control payload parsed.
pub fn frames(mut bytes: &[u8]) -> Vec<(u8, Value)> {
    let mut out = Vec::new();
    while bytes.len() >= 5 {
        let len = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
        let payload = &bytes[5..5 + len];
        let v = serde_json::from_slice(payload).unwrap_or_else(|_| Value::from(payload.len()));
        assert_eq!(canonical(&v), payload, "home sent a non-canonical payload");
        out.push((bytes[4], v));
        bytes = &bytes[5 + len..];
    }
    assert!(bytes.is_empty(), "home's output ends inside a frame");
    out
}

/// A version 1 hello offering `scopes`.
pub fn hello(scopes: Vec<Value>) -> Value {
    json!({
        "schema": "histor.replica.v1", "protocol": 1, "histor": "0.1.0",
        "record_schema": "histor.record.v1", "max_record_bytes": "1048576",
        "scopes": scopes, "acked": [],
    })
}

/// One offered scope of epoch 1, offering through `offer`.
pub fn offered(scope: &str, offer: Option<(u64, &str)>, kinds: &[&str]) -> Value {
    let head = offer.map(|(seq, h)| json!({"seq": seq.to_string(), "head": h}));
    json!({"scope": scope, "epoch": "1", "control": null, "origin": head, "offer": head,
           "sticky": null, "kinds": kinds})
}

/// The hello's `control` of a sender that accepted the record `h` holds
/// now for `scope`'s epoch `n`: its SHA-256, null on epoch 1 or when there
/// is none. §FS-replica.4 item 2
pub fn accepted(h: &Home, scope: &str, n: &str) -> Value {
    let path = h.control.join("epochs").join(format!("{scope}.e{n}.json"));
    match (n, fs::read(path)) {
        ("1", _) | (_, Err(_)) => Value::Null,
        (_, Ok(bytes)) => json!(sha256(&bytes)),
    }
}

/// A whole session: the hello, a `next` per scope, then `bye`.
pub fn session(scopes: Vec<Value>) -> Vec<u8> {
    let n = scopes.len();
    let mut input = json(HELLO, &hello(scopes));
    for _ in 0..n {
        input.extend(json(NEXT, &json!({})));
    }
    input.extend(json(BYE, &json!({})));
    input
}

/// What one receive did: its exit, its frames and its stderr.
pub struct Received {
    pub code: i32,
    pub frames: Vec<(u8, Value)>,
    pub stderr: Vec<u8>,
}

impl Received {
    /// The state frames, in order.
    pub fn states(&self) -> Vec<&Value> {
        self.frames
            .iter()
            .filter(|(t, _)| *t == STATE)
            .map(|(_, v)| v)
            .collect()
    }

    /// The `histor.error.v1` envelope, the one thing on stderr.
    pub fn error(&self) -> Value {
        let v: Value = serde_json::from_slice(&self.stderr).unwrap();
        assert_eq!(
            canonical(&v),
            self.stderr,
            "stderr is one canonical envelope"
        );
        v
    }

    /// Stderr as text, for a message.
    pub fn error_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// Standard padded base64, as the wire carries a relayed file.
pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            match i <= c.len() {
                true => out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char),
                false => out.push('='),
            }
        }
    }
    out
}

/// Where [`script`] writes, when the replica proof's unisolated bound
/// names its scratch directory; unset, the build's temporary directory.
/// §FS-acceptance.7 item 7
pub static SCRIPTS: OnceLock<PathBuf> = OnceLock::new();

/// A synthetic program and its pin. Written once, under its own digest, so
/// no test writes an executable another test may be starting.
pub fn script(body: &str) -> String {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let pin = sha256(body.as_bytes());
    let dir = SCRIPTS
        .get()
        .map_or(Path::new(env!("CARGO_TARGET_TMPDIR")), PathBuf::as_path);
    let path = dir.join(format!("histor-verify-{}", &pin[..16]));
    if !path.exists() {
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        crate::common::executable(&tmp, body);
        fs::rename(&tmp, &path).unwrap();
    }
    format!("{}@sha256:{pin}", path.display())
}

/// A synthetic verifier: it accepts a statement whose `.sig` holds its
/// SHA-256, and only in home's fixed environment, `PATH` alone, so a
/// variable the peer's session set never reaches it. §FS-replica.2 item 4
pub fn verifier() -> String {
    static PIN: OnceLock<String> = OnceLock::new();
    PIN.get_or_init(|| {
        script(
            "#!/bin/sh\n[ \"$PATH\" = /usr/bin:/bin ] && [ -z \"$SSH_ORIGINAL_COMMAND$LC_ALL$HOME\" ] \
             && [ \"$(sha256sum < \"$1\" | cut -d ' ' -f 1)\" = \"$(cat \"$1.sig\")\" ]\n",
        )
    })
    .clone()
}

/// Writes `bytes` at `path` with mode 0444, replacing what is there: the
/// only self-owned file a `failpoints` build's guard accepts.
pub fn read_only(path: &Path, bytes: &[u8]) {
    let _ = fs::remove_file(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o444)).unwrap();
}

/// A synthetic home in a fresh temporary home directory.
pub struct Home {
    pub env: Env,
    pub tree: PathBuf,
    pub control: PathBuf,
    pub enrollment: PathBuf,
}

impl Home {
    pub fn new(tag: &str) -> Home {
        let env = Env::new(tag);
        let dir = env.dir.join("home-side");
        for d in ["tree", "incoming", "control/epochs"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        // The one lock a test can own that a `failpoints` build takes.
        read_only(&dir.join("session.lock"), b"");
        Home {
            tree: dir.join("tree"),
            control: dir.join("control"),
            enrollment: dir.join("home.toml"),
            env,
        }
    }

    pub fn uid(&self) -> u32 {
        fs::metadata(&self.tree).unwrap().uid()
    }

    /// The enrollment text of this home's uid with one row per scope.
    pub fn enrollment_text(&self, scopes: &[&str], verifier: &str) -> String {
        let dir = self.tree.parent().unwrap().display().to_string();
        let mut t = format!(
            "schema = \"histor.home.v1\"\n\n[[receiver]]\nuser = \"replica-test\"\nuid = {}\n\
             organization = \"demo\"\ntree = \"{dir}/tree\"\nincoming = \"{dir}/incoming\"\n\
             control = \"{dir}/control\"\nsession_lock = \"{dir}/session.lock\"\nretired = false\n\
             max_object_bytes = 1048576\nmax_record_bytes = 65536\nsession_bytes = 16777216\n\
             day_bytes = 67108864\nday_records = 1000\nallow_same_device = true\n",
            self.uid()
        );
        for s in scopes {
            t.push_str(&format!(
                "\n[[receiver.scope]]\nid = \"{s}\"\npolicies = []\nepoch = 1\nfrozen = []\n\
                 control_verifier = \"{verifier}\"\n"
            ));
        }
        t
    }

    /// Enrolls `scopes`, read-only, each with a signed epoch 1 control.
    pub fn enroll(&self, scopes: &[&str]) {
        read_only(
            &self.enrollment,
            self.enrollment_text(scopes, &verifier()).as_bytes(),
        );
        for s in scopes {
            self.control(s, &epoch_control(s, 1));
        }
    }

    /// Places a control record and its signature for epoch 1 of `scope`.
    pub fn control(&self, scope: &str, statement: &[u8]) {
        let path = self.control.join("epochs").join(format!("{scope}.e1.json"));
        read_only(&path, statement);
        read_only(
            &path.with_extension("json.sig"),
            sha256(statement).as_bytes(),
        );
    }

    /// `histor replica receive --enrollment <this home's>`, then `args`.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut cmd = self.env.command(&["replica", "receive", "--enrollment"]);
        cmd.arg(&self.enrollment).args(args);
        cmd
    }

    /// Runs one receive on `input`, closing its input after it.
    pub fn receive(&self, cmd: &mut Command, input: Vec<u8>) -> Received {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        // A receive that refuses before the hello reads none of it.
        let writer = std::thread::spawn(move || drop(stdin.write_all(&input)));
        let out = child.wait_with_output().unwrap();
        writer.join().unwrap();
        Received {
            code: out.status.code().unwrap_or(-1),
            frames: frames(&out.stdout),
            stderr: out.stderr,
        }
    }

    /// A local vault of a fresh scope, moved into the tree as its epoch 1,
    /// and its scope id.
    pub fn epoch(&self, name: &str) -> (String, PathBuf) {
        let local = self.env.init(name);
        let genesis = crate::common::read_record(&local, &crate::common::head(&local));
        let scope = genesis["scope"].as_str().unwrap().to_string();
        let epoch = self.tree.join(format!("{scope}.e1"));
        fs::rename(&local, &epoch).unwrap();
        (scope, epoch)
    }
}

/// An epoch 1 control record of `scope`.
pub fn epoch_control(scope: &str, epoch: u64) -> Vec<u8> {
    canonical(&json!({
        "schema": "histor.epoch.v1", "scope": scope, "old_epoch": null, "old_head": null,
        "receipted": null, "corrected": null, "epoch": epoch.to_string(),
        "endpoint": "demo-m1.e1", "rejected": [], "carried": [],
    }))
}

/// Waits at most `limit` for `child` to exit, killing it after.
pub fn exits_within(child: &mut Child, limit: Duration) -> Option<i32> {
    let start = Instant::now();
    while start.elapsed() < limit {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// A digest of every path, mode and byte under `dir`, symlinks unfollowed.
pub fn tree_hash(dir: &Path) -> String {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<u8>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            let meta = fs::symlink_metadata(&p).unwrap();
            out.extend(
                format!(
                    "{} {:o}\n",
                    p.strip_prefix(root).unwrap().display(),
                    meta.mode()
                )
                .bytes(),
            );
            if meta.is_dir() {
                walk(&p, root, out);
            } else if meta.is_file() {
                let mut bytes = Vec::new();
                fs::File::open(&p).unwrap().read_to_end(&mut bytes).unwrap();
                out.extend(sha256(&bytes).bytes());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    sha256(&out)
}
