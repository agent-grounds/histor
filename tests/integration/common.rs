//! A temporary home per test and a hand-written append, so a test can build
//! the chains histor's own verbs do not write yet.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub struct Env {
    pub dir: PathBuf,
}

/// The histor the tests run, when the replica proof's unisolated bound
/// names one; unset, the build's own. §FS-acceptance.7 item 7
pub static HISTOR: OnceLock<PathBuf> = OnceLock::new();

/// The histor binary the tests run.
pub fn histor_bin() -> &'static Path {
    HISTOR
        .get()
        .map_or(Path::new(env!("CARGO_BIN_EXE_histor")), PathBuf::as_path)
}

pub struct Run {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Run {
    pub fn out(&self) -> String {
        String::from_utf8(self.stdout.clone()).unwrap()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.stdout)
            .unwrap_or_else(|e| panic!("stdout {:?}: {e}", self.out()))
    }

    /// The `histor.error.v1` envelope on stderr.
    pub fn error(&self) -> Value {
        let v: Value = serde_json::from_slice(&self.stderr).unwrap();
        assert_eq!(v["schema"], "histor.error.v1");
        v
    }
}

/// `cmd` run by a shell that limits its data segment to `kib` KiB and then
/// becomes it, so the limit binds `cmd` from its first allocation and an
/// allocation past it fails. A test that bounds a child's memory this way
/// reads nothing the child inherited from the test process when it forked.
pub fn data_limited(cmd: &Command, kib: usize) -> Command {
    let mut sh = Command::new("/bin/sh");
    sh.arg("-c")
        .arg(format!("ulimit -d {kib} && exec \"$0\" \"$@\""))
        .arg(cmd.get_program())
        .args(cmd.get_args());
    if let Some(dir) = cmd.get_current_dir() {
        sh.current_dir(dir);
    }
    for (k, v) in cmd.get_envs() {
        match v {
            Some(v) => sh.env(k, v),
            None => sh.env_remove(k),
        };
    }
    sh
}

/// Writes `body` as the executable `path`, mode 0755, through a child
/// shell, so the file is never open for writing in this process: a child
/// another test thread forks meanwhile cannot inherit that descriptor and
/// fail the script's exec `ETXTBSY` until it execs itself (#60).
pub fn executable(path: &Path, body: &str) {
    let mut sh = Command::new("/bin/sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    sh.stdin.take().unwrap().write_all(body.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "writing {path:?}");
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Canonical JSON for the ASCII, control-free values these tests write:
/// serde_json's map is sorted and its compact form has no whitespace.
pub fn canonical(v: &Value) -> Vec<u8> {
    let mut out = serde_json::to_vec(v).unwrap();
    out.push(b'\n');
    out
}

impl Env {
    pub fn new(tag: &str) -> Env {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("histor-it-{tag}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("home")).unwrap();
        Env { dir }
    }

    pub fn histor(&self, args: &[&str]) -> Run {
        self.histor_with(args, &[])
    }

    /// The directory git stops at when it looks for a repository: the one
    /// that holds this home, so a temporary directory inside another
    /// repository never lends a test that repository.
    pub fn ceiling(&self) -> &Path {
        self.dir.parent().expect("a test home has a parent")
    }

    /// The `histor` command in this home, not yet run.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(histor_bin());
        cmd.args(args)
            .current_dir(&self.dir)
            .env("GIT_CEILING_DIRECTORIES", self.ceiling())
            .env("HOME", self.dir.join("home"))
            .env("XDG_DATA_HOME", self.dir.join("data"))
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env_remove("HISTOR_SCOPES");
        cmd
    }

    pub fn histor_with(&self, args: &[&str], env: &[(&str, &str)]) -> Run {
        let mut cmd = self.command(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        Run {
            code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: out.stderr,
        }
    }

    pub fn vault(&self, scope: &str) -> PathBuf {
        self.dir.join("data").join("histor").join(scope)
    }

    pub fn scope_file(&self, scope: &str) -> PathBuf {
        self.dir
            .join("config")
            .join("histor")
            .join("scopes")
            .join(format!("{scope}.toml"))
    }

    /// `histor init <scope>`, asserted to succeed.
    pub fn init(&self, scope: &str) -> PathBuf {
        let r = self.histor(&["init", scope]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        self.vault(scope)
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Starts each of `calls` once the one before waits on the vault's lock,
/// which the caller holds through `lock`, the vault's `lock` file, until all
/// of them wait; then releases it and returns their runs in order. So every
/// call has made each decision it makes before its append when the first of
/// them appends. `None` without `/proc/locks` to see a wait in.
pub fn racing(lock: &Path, calls: Vec<Command>) -> Option<Vec<Run>> {
    if !Path::new("/proc/locks").is_file() {
        return None;
    }
    let held = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock)
        .unwrap();
    held.lock().unwrap();
    let mut children = Vec::new();
    for mut cmd in calls {
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let waiting = format!(" {} ", child.id());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !fs::read_to_string("/proc/locks")
            .unwrap()
            .lines()
            .any(|l| l.contains("->") && l.contains(&waiting))
        {
            assert!(
                child.try_wait().unwrap().is_none(),
                "exited before the lock"
            );
            assert!(
                std::time::Instant::now() < deadline,
                "never waited on the lock"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        children.push(child);
    }
    drop(held);
    let runs = children.into_iter().map(|c| {
        let out = c.wait_with_output().unwrap();
        Run {
            code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: out.stderr,
        }
    });
    Some(runs.collect())
}

pub fn head(vault: &Path) -> String {
    fs::read_to_string(vault.join("HEAD"))
        .unwrap()
        .trim_end()
        .to_string()
}

pub fn set_head(vault: &Path, record: &str) {
    fs::write(vault.join("HEAD"), format!("{record}\n")).unwrap();
}

pub fn record_path(vault: &Path, record: &str) -> PathBuf {
    let h = record.strip_prefix("record:").unwrap();
    vault
        .join("records/sha256")
        .join(&h[..2])
        .join(format!("{}.json", &h[2..]))
}

pub fn object_path(vault: &Path, object: &str) -> PathBuf {
    let h = object.strip_prefix("object:").unwrap();
    vault
        .join("objects/sha256")
        .join(&h[..2])
        .join(format!("{}.zst", &h[2..]))
}

pub fn read_record(vault: &Path, record: &str) -> Value {
    serde_json::from_slice(&fs::read(record_path(vault, record)).unwrap()).unwrap()
}

/// Stores an object as one zstd frame, as histor does, and returns its id.
pub fn put_object(vault: &Path, bytes: &[u8]) -> String {
    let id = format!("object:{}", sha256(bytes));
    let p = object_path(vault, &id);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, zstd::stream::encode_all(bytes, 3).unwrap()).unwrap();
    id
}

/// Stores the synthetic policy object a hand-written `bind`, `capture` or
/// `loss` names, as histor's writer names one, and returns its id; other
/// kinds name none. §FS-verify.2 item 1
pub fn policy_for(vault: &Path, kind: &str) -> Option<String> {
    let policy = json!({"schema": "histor.policy.v1",
                        "scope": {"name": "synthetic", "sources": {"rhei": true}}});
    matches!(kind, "bind" | "capture" | "loss").then(|| put_object(vault, &canonical(&policy)))
}

/// Writes a capture record file by hand, after `parent`, without moving `HEAD`.
pub fn write_record(vault: &Path, parent: &str, work: &[&str], body: Option<&str>) -> String {
    let p = read_record(vault, parent);
    let seq: u64 = p["seq"].as_str().unwrap().parse().unwrap();
    let policy = policy_for(vault, "capture");
    let mut objects: Vec<&str> = body.into_iter().chain(policy.as_deref()).collect();
    objects.sort();
    objects.dedup();
    let v = json!({
        "schema": "histor.record.v1",
        "scope": p["scope"],
        "seq": (seq + 1).to_string(),
        "parent": parent,
        "kind": "capture",
        "work": work,
        "policy": policy,
        "tree": null,
        "body": body,
        "objects": objects,
        "erasure": null,
    });
    write_bytes(vault, &canonical(&v))
}

/// Stores record bytes under their own hash.
pub fn write_bytes(vault: &Path, bytes: &[u8]) -> String {
    let id = format!("record:{}", sha256(bytes));
    let p = record_path(vault, &id);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
    id
}

/// A hand append: the record, then `HEAD`, as a completed append leaves them.
pub fn append(vault: &Path, work: &[&str], body: Option<&[u8]>) -> String {
    let body = body.map(|b| put_object(vault, b));
    let id = write_record(vault, &head(vault), work, body.as_deref());
    set_head(vault, &id);
    id
}

pub const WORK_A: &str = "histor:v1:0123456789abcdef0123456789abcdef";
pub const WORK_B: &str = "histor:v1:fedcba9876543210fedcba9876543210";

/// A hand append of any kind: `objects` is the sorted union of the policy
/// [`policy_for`] gives the kind, the tree, the body and `extra`, as histor
/// writes it.
pub fn append_record(
    vault: &Path,
    kind: &str,
    work: &[&str],
    tree: Option<&str>,
    body: Option<&str>,
    extra: &[&str],
    erasure: Value,
) -> String {
    let parent = head(vault);
    let p = read_record(vault, &parent);
    let seq: u64 = p["seq"].as_str().unwrap().parse().unwrap();
    let policy = policy_for(vault, kind);
    let mut objects: Vec<&str> = tree
        .into_iter()
        .chain(body)
        .chain(policy.as_deref())
        .chain(extra.iter().copied())
        .collect();
    objects.sort();
    objects.dedup();
    let v = json!({
        "schema": "histor.record.v1",
        "scope": p["scope"],
        "seq": (seq + 1).to_string(),
        "parent": parent,
        "kind": kind,
        "work": work,
        "policy": policy,
        "tree": tree,
        "body": body,
        "objects": objects,
        "erasure": erasure,
    });
    let id = write_bytes(vault, &canonical(&v));
    set_head(vault, &id);
    id
}

/// A synthetic `histor.event.v1` body.
pub fn event(relations: Value, details: Value) -> Value {
    json!({
        "schema": "histor.event.v1",
        "source": {"origin": "rhei", "kind": "run", "native_id": null,
                   "adapter_version": "test-v1"},
        "observed_at": "2026-01-01T00:00:00Z",
        "source_event_id": null,
        "relations": relations,
        "coverage": [],
        "omitted": [],
        "details": details,
    })
}
