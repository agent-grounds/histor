//! The sender's state directory: one `histor.sender-state.v1` per scope, the
//! run log, the rotation and the lock. It holds no key. Every write is a
//! temporary file, fsync, rename and a directory fsync; `store::publish_file`
//! needs a vault, so it is not reused. §FS-replica.9 item 6

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::guard::Process;
use super::hold::Observations;
use super::proto::{decimal, epoch, fields, object_id, opt, parse, Head};
use crate::model::ids::{ObjectId, ScopeId};
use crate::store::canonical;
use crate::store::safe::{self, Rule};

pub const SCHEMA: &str = "histor.sender-state.v1";

/// The modes of every directory and file the sender writes. §FS-replica.9 item 6
const DIR_MODE: u32 = 0o755;
const FILE_MODE: u32 = 0o644;

/// The cap of a state file read back, past which none is written.
/// §FS-replica.9 item 6
pub(super) const CAP: u64 = 16 << 20;

/// Why the state directory cannot be used: `usage` before any scope, or a
/// second run's `lock_failed`. §FS-replica.9 item 6
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Usage(&'static str),
    Locked,
}

/// The codes that stick to a scope until an accepted epoch.
/// §FS-replica.13 item 6
pub const STICKY: [&str; 2] = ["origin_rewritten", "replica_home_regressed"];

/// One scope's durable state. The erasure lists are typed when read and
/// written by `ack_verify`. §FS-replica.9 item 6
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeState {
    pub epoch: u64,
    pub receipt: Option<Head>,
    /// The scope's own sticky code, one of [`STICKY`]. §FS-replica.13 item 6
    pub sticky: Option<&'static str>,
    pub intents: Vec<Value>,
    pub echo: Vec<Value>,
    pub rejected: Vec<Value>,
    /// The largest record sent. §FS-replica.9 item 9
    pub record_bytes: u64,
    /// The policy id home last refused as unpinned.
    pub policy: Option<ObjectId>,
}

impl Default for ScopeState {
    fn default() -> ScopeState {
        ScopeState {
            epoch: 1,
            receipt: None,
            sticky: None,
            intents: Vec::new(),
            echo: Vec::new(),
            rejected: Vec::new(),
            record_bytes: 0,
            policy: None,
        }
    }
}

impl ScopeState {
    pub fn to_value(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "epoch": canonical::decimal(self.epoch),
            "receipt": self.receipt.as_ref().map(Head::to_value),
            "sticky": self.sticky.map(|c| json!({"code": c})),
            "intents": self.intents,
            "echo": self.echo,
            "rejected": self.rejected,
            "capacity": {
                "record_bytes": canonical::decimal(self.record_bytes),
                "policy": self.policy.as_ref().map(ToString::to_string),
            },
        })
    }

    /// Decodes a state file strictly: exactly its fields, typed.
    pub fn from_bytes(bytes: &[u8]) -> Option<ScopeState> {
        let v = parse(bytes).ok()?;
        let keys = [
            "schema", "epoch", "receipt", "sticky", "intents", "echo", "rejected", "capacity",
        ];
        let m = fields(&v, &keys).ok()?;
        let list = |k: &str| m[k].as_array().cloned();
        let capacity = fields(&m["capacity"], &["record_bytes", "policy"]).ok()?;
        (m["schema"] == SCHEMA).then_some(())?;
        let sticky = opt(&m["sticky"], |v| {
            let c = fields(v, &["code"])?["code"].as_str();
            let known = STICKY.into_iter().find(|k| Some(*k) == c);
            known.ok_or(super::proto::Malformed("not a sticky code"))
        })
        .ok()?;
        let lists = [list("intents")?, list("echo")?, list("rejected")?];
        super::ack_verify::well_formed(&lists).then_some(())?;
        let [intents, echo, rejected] = lists;
        Some(ScopeState {
            epoch: epoch(&m["epoch"]).ok()?,
            receipt: opt(&m["receipt"], Head::from_value).ok()?,
            sticky,
            intents,
            echo,
            rejected,
            record_bytes: decimal(&capacity["record_bytes"]).ok()?,
            policy: opt(&capacity["policy"], object_id).ok()?,
        })
    }
}

/// The state directory, its lock held for the run. §FS-replica.9 item 6
pub struct StateDir {
    root: PathBuf,
    uid: u32,
    /// The run's lock; status reads without one.
    _lock: Option<File>,
}

impl StateDir {
    /// Opens `root`, creating it when absent, and refuses one that is not a
    /// directory, another uid owns, or that is group- or world-writable;
    /// then takes `<root>/lock` without waiting. §FS-replica.9 item 6
    pub fn open(root: &Path, p: &Process) -> Result<StateDir, Refusal> {
        let uid = p
            .uids
            .map(|(_, e)| e)
            .ok_or(Refusal::Usage("the process's uid cannot be read"))?;
        let absent =
            matches!(fs::symlink_metadata(root), Err(e) if e.kind() == io::ErrorKind::NotFound);
        if absent {
            mkdir(root).map_err(|_| Refusal::Usage("the state directory cannot be created"))?;
        }
        let meta = fs::symlink_metadata(root)
            .map_err(|_| Refusal::Usage("the state directory cannot be read"))?;
        if !meta.is_dir() {
            return Err(Refusal::Usage("the state directory is not a directory"));
        }
        if meta.uid() != uid {
            return Err(Refusal::Usage("another uid owns the state directory"));
        }
        if meta.mode() & 0o022 != 0 {
            return Err(Refusal::Usage(
                "the state directory is group- or world-writable",
            ));
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(FILE_MODE)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join("lock"))
            .map_err(|_| Refusal::Usage("the state directory's lock cannot be opened"))?;
        let ours = lock.metadata().is_ok_and(|m| m.is_file() && m.uid() == uid);
        let mode = fs::Permissions::from_mode(FILE_MODE);
        if !ours || lock.set_permissions(mode).is_err() {
            return Err(Refusal::Usage(
                "the state directory's lock is not a regular file of this uid",
            ));
        }
        // Only a lock another run holds is `lock_failed`. §FS-replica.9 item 6
        match lock.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Err(Refusal::Locked),
            Err(fs::TryLockError::Error(_)) => {
                return Err(Refusal::Usage("the state directory's lock cannot be taken"))
            }
        }
        Ok(StateDir {
            root: root.to_path_buf(),
            uid,
            _lock: Some(lock),
        })
    }

    /// Opens `root` to read it, as `status` does: no lock taken and nothing
    /// created, its files read as its owner's. `None` when it does not
    /// exist; one that is not a directory, or that is group- or
    /// world-writable, is `usage`. §FS-replica.9 item 9
    pub fn peek(root: &Path) -> Result<Option<StateDir>, &'static str> {
        let meta = match fs::symlink_metadata(root) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("the state directory cannot be read"),
            Ok(m) => m,
        };
        if !meta.is_dir() || meta.mode() & 0o022 != 0 {
            return Err("the state directory is not a directory, or is group- or world-writable");
        }
        Ok(Some(StateDir {
            root: root.to_path_buf(),
            uid: meta.uid(),
            _lock: None,
        }))
    }

    fn scope_dir(&self, id: &ScopeId) -> PathBuf {
        self.root.join("scopes").join(id.hex())
    }

    /// Opens a file of the directory, one its uid owns with one link; `None`
    /// when it is absent.
    fn open_file(&self, path: &Path) -> io::Result<Option<File>> {
        let rule = Rule {
            owner: Some(self.uid),
            one_link: true,
        };
        match safe::open(path, rule) {
            Ok((f, _)) => Ok(Some(f)),
            Err(safe::Refusal::Io(e)) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(safe::Refusal::Io(e)) => Err(e),
            Err(safe::Refusal::Case(c)) => Err(io::Error::other(c.as_str())),
        }
    }

    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        (self.open_file(path)?)
            .map(|f| safe::read_capped(f, CAP))
            .transpose()
    }

    /// Opens a file directly under the root as the others are read.
    pub fn open_root(&self, name: &str) -> io::Result<Option<File>> {
        self.open_file(&self.root.join(name))
    }

    /// A scope's state: the stored one, or a fresh one at epoch 1. A state
    /// file that cannot be read or decoded is `io_failed`.
    pub fn scope(&self, id: &ScopeId) -> Result<ScopeState, ()> {
        match self.read(&self.scope_dir(id).join("state.json")) {
            Ok(None) => Ok(ScopeState::default()),
            Ok(Some(bytes)) => ScopeState::from_bytes(&bytes).ok_or(()),
            Err(_) => Err(()),
        }
    }

    /// Stores a scope's state durably; one that would pass the cap it is
    /// read back with is not written, so a stored state can always be read.
    /// §FS-replica.9 item 6
    pub fn store(&self, id: &ScopeId, s: &ScopeState) -> io::Result<()> {
        let bytes = canonical::to_bytes(&s.to_value()).map_err(io::Error::other)?;
        if bytes.len() as u64 > CAP {
            return Err(io::Error::other(
                "the state would pass the cap it is read with",
            ));
        }
        durable(&self.made(&["scopes", id.hex()])?, "state.json", &bytes)
    }

    /// A scope's observations; none when the file is absent. One that
    /// cannot be read or decoded is `io_failed`. §FS-replica.9 item 6
    pub fn observations(&self, id: &ScopeId) -> Result<Observations, ()> {
        match self.read(&self.scope_dir(id).join("observations.json")) {
            Ok(None) => Ok(Observations::default()),
            Ok(Some(bytes)) => Observations::from_bytes(&bytes).ok_or(()),
            Err(_) => Err(()),
        }
    }

    /// Stores a scope's observations durably. §FS-replica.9 items 3 and 6
    pub fn store_observations(&self, id: &ScopeId, o: &Observations) -> io::Result<()> {
        let dir = self.made(&["scopes", id.hex()])?;
        durable(&dir, "observations.json", &o.to_bytes())
    }

    /// The directory `parts` names under the root, each level made when
    /// absent and its parent synced.
    fn made(&self, parts: &[&str]) -> io::Result<PathBuf> {
        let mut d = self.root.clone();
        for p in parts {
            d.push(p);
            match mkdir(&d) {
                Ok(()) => File::open(d.parent().expect("under the root"))?.sync_all()?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Ok(d)
    }

    /// A file directly under the root, read capped; `None` when absent.
    pub fn read_root(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.read(&self.root.join(name))
    }

    /// Writes a file directly under the root, or under its subdirectory
    /// `sub`, durably; its path.
    pub fn write_root(&self, sub: &[&str], name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let dir = self.made(sub)?;
        durable(&dir, name, bytes)?;
        Ok(dir.join(name))
    }

    /// Removes a file directly under the root in one durable step.
    pub fn remove_root(&self, name: &str) -> io::Result<()> {
        match fs::remove_file(self.root.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        File::open(&self.root)?.sync_all()
    }

    /// Appends one canonical line `{at, hold, result}` per scope to
    /// `log.jsonl`, after a LF when it does not end in one. §FS-replica.9 item 6
    pub fn log(&self, at: &str, hold: &str, results: &[Value]) -> io::Result<()> {
        let mut lines = Vec::new();
        for r in results {
            let line = canonical::to_bytes(&json!({"at": at, "hold": hold, "result": r}));
            lines.extend(line.map_err(io::Error::other)?);
        }
        let mut f = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .mode(FILE_MODE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(self.root.join("log.jsonl"))?;
        f.set_permissions(fs::Permissions::from_mode(FILE_MODE))?;
        let len = f.metadata()?.len();
        f.write_all(&super::ledger::after_lf(&f, len, &lines)?)?;
        f.sync_data()
    }

    /// The scope the next run offers first, if one is stored.
    pub fn rotation(&self) -> Option<ScopeId> {
        let bytes = self.read(&self.root.join("rotation")).ok()??;
        let text = std::str::from_utf8(&bytes).ok()?;
        ScopeId::from_hex(text.strip_suffix('\n')?)
    }

    pub fn set_rotation(&self, id: &ScopeId) -> io::Result<()> {
        durable(&self.root, "rotation", format!("{}\n", id.hex()).as_bytes())
    }
}

/// Creates a directory and sets its mode, whatever the umask.
/// §FS-replica.9 item 6
fn mkdir(d: &Path) -> io::Result<()> {
    DirBuilder::new().mode(DIR_MODE).create(d)?;
    fs::set_permissions(d, fs::Permissions::from_mode(DIR_MODE))
}

/// Writes `name` in `dir`: a temporary file beside it, fsync, rename and a
/// directory fsync. A temporary file a crash left is replaced here.
/// §FS-replica.9 item 6 §FS-replica.14 item 5
fn durable(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    let wrote = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(FILE_MODE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)?;
        f.set_permissions(fs::Permissions::from_mode(FILE_MODE))?;
        f.write_all(bytes)?;
        f.sync_all()?;
        failpoint!("send.mid_state_rename" if name == "state.json");
        fs::rename(&tmp, dir.join(name))
    })();
    if wrote.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    wrote?;
    File::open(dir)?.sync_all()
}
