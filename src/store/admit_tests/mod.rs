//! Foreign admission through `chain::admit`, unit-tested without any
//! protocol: a synthetic replica epoch, units of synthetic records, and
//! buffers written as receive leaves them. §FS-replica.6 §FS-replica.14

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::admit::{Unit, UnitCheck};
use super::chain::{self, Appended, Draft, Plan, CRASH_BEFORE_HEAD};
use super::records::{ErasureHeader, Kind, Record};
use super::testing::TempDir;
use super::vault::{self, Modes, Vault};
use super::view::{Pins, SessionView};
use super::{lock, objects, records, Error, Store, FAIL_FSYNC_AFTER};
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::model::trees::{Entry, Mode, Tree};

pub(super) const LIMIT: Duration = lock::BOUND;
pub(super) const POLICY: &[u8] = b"{\"schema\":\"histor.test.policy.v1\"}\n";

pub(super) fn scope() -> ScopeId {
    ScopeId::from_hex(&"5".repeat(32)).unwrap()
}

pub(super) fn policy() -> ObjectId {
    objects::hash(POLICY)
}

pub(super) fn pins(scope: ScopeId) -> Pins {
    Pins {
        scope,
        policies: [policy()].into(),
        max_record_bytes: 1 << 20,
        max_object_bytes: 1 << 20,
    }
}

/// A replica epoch of `scope()` holding its genesis, its view, and an
/// `.incoming` directory for buffers.
pub(super) struct Home {
    _t: Option<TempDir>,
    pub store: Store,
    pub view: SessionView,
    incoming: PathBuf,
    buffers: usize,
}

pub(super) fn home(tag: &str) -> Home {
    let t = TempDir::new(tag);
    let h = home_in(&t.0);
    Home { _t: Some(t), ..h }
}

/// [`home`] in a directory the caller keeps: `dir/tree` and `dir/incoming`.
pub(super) fn home_in(dir: &Path) -> Home {
    let tree = dir.join("tree");
    let incoming = dir.join("incoming");
    fs::create_dir(&tree).unwrap();
    fs::create_dir(&incoming).unwrap();
    let (store, view) = epoch(&tree, &scope());
    Home {
        _t: None,
        store,
        view,
        incoming,
        buffers: 0,
    }
}

/// Creates epoch 1 of `scope` in `tree`, its genesis from the pinned id.
fn epoch(tree: &Path, scope: &ScopeId) -> (Store, SessionView) {
    let root = vault::replica_root(tree, scope, 1);
    let v = Vault::create_replica(&root, Modes::REPLICA).unwrap();
    chain::genesis(&v, scope).unwrap();
    let store = Store::open_replica(&root, Modes::REPLICA).unwrap();
    let view = SessionView::build(&store.vault, pins(scope.clone())).unwrap();
    (store, view)
}

impl Home {
    /// A buffer of `bytes`, as receive leaves one in `.incoming`.
    pub fn buffer(&mut self, bytes: &[u8]) -> (ObjectId, PathBuf) {
        self.buffers += 1;
        let p = self.incoming.join(format!("buffer-{}", self.buffers));
        fs::write(&p, bytes).unwrap();
        (objects::hash(bytes), p)
    }

    pub fn admit(&mut self, unit: &Unit) -> Result<Appended, Error> {
        chain::admit(&self.store, &mut self.view, unit.clone(), LIMIT)
    }

    /// The head as `(id, seq)`, what the next record extends.
    pub fn tip(&self) -> (RecordId, u64) {
        let id = self.store.head().unwrap();
        let seq = self.store.record(&id).unwrap().seq;
        (id, seq)
    }

    /// A unit of `records` with buffers of `bytes`.
    pub fn unit(&mut self, records: &[&Record], bytes: &[&[u8]]) -> Unit {
        Unit {
            records: records.iter().map(|r| r.encode().1).collect(),
            buffers: bytes.iter().map(|b| self.buffer(b)).collect(),
            gone: BTreeSet::new(),
        }
    }

    /// Every file and directory below the vault, with its size.
    pub fn files(&self) -> BTreeSet<(PathBuf, u64)> {
        let mut out = BTreeSet::new();
        let mut todo = vec![self.store.vault.root().to_path_buf()];
        while let Some(dir) = todo.pop() {
            for e in fs::read_dir(&dir).unwrap().flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    todo.push(e.path());
                }
                out.insert((e.path(), if m.is_dir() { 0 } else { m.len() }));
            }
        }
        out
    }

    pub fn tmp_is_empty(&self) -> bool {
        fs::read_dir(self.store.vault.tmp()).unwrap().count() == 0
    }
}

/// A record of `kind` after `prev`, with nothing else.
pub(super) fn after(prev: &(RecordId, u64), kind: Kind) -> Record {
    Record {
        seq: prev.1 + 1,
        parent: Some(prev.0.clone()),
        kind,
        ..Record::genesis(scope())
    }
}

/// `(id, seq)` of a record, what the next record extends.
pub(super) fn tip(r: &Record) -> (RecordId, u64) {
    (r.encode().0, r.seq)
}

/// A `capture` after `prev` with the pinned policy, the body `body`, and
/// `more` objects besides.
pub(super) fn capture(prev: &(RecordId, u64), body: &[u8], more: &[&ObjectId]) -> Record {
    let mut r = after(prev, Kind::Capture);
    r.policy = Some(policy());
    r.body = Some(objects::hash(body));
    let mut all: BTreeSet<ObjectId> = more.iter().map(|o| (*o).clone()).collect();
    all.extend([policy(), objects::hash(body)]);
    r.objects = all.into_iter().collect();
    r
}

/// An `erase-intent` of `targets` after `prev`, or the `erase-complete` of
/// `intent`.
pub(super) fn erasure(
    prev: &(RecordId, u64),
    targets: &[&ObjectId],
    intent: Option<RecordId>,
) -> Record {
    let kind = match intent {
        None => Kind::EraseIntent,
        Some(_) => Kind::EraseComplete,
    };
    let mut r = after(prev, kind);
    r.erasure = Some(ErasureHeader {
        targets: targets.iter().map(|o| (*o).clone()).collect(),
        reason_code: "owner_request".into(),
        authority_ref: None,
        intent,
    });
    r
}

/// A tree of one file entry naming `object`.
fn tree_of(object: &[u8]) -> Vec<u8> {
    let t = Tree::new(vec![Entry {
        path: b"f".to_vec(),
        kind: "file".into(),
        mode: Mode::File,
        object: Some(objects::hash(object)),
        bytes: object.len() as u64,
    }])
    .unwrap();
    crate::store::canonical::to_bytes(&t.to_value()).unwrap()
}

/// Sets `p`'s permission bits.
fn set_mode(p: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
}

/// Whether the read-only mode a test gave `dir` binds this process: it
/// does not bind root, and a test that relies on it then passes over.
fn read_only_binds(dir: &Path) -> bool {
    let probe = dir.join("probe");
    let bypassed = fs::write(&probe, b"").is_ok();
    let _ = fs::remove_file(&probe);
    !bypassed
}

fn code(r: Result<Appended, Error>) -> &'static str {
    r.expect_err("refused").code
}

/// Whether this process runs the body of the test `name` under umask
/// 022. The test's own run starts its one child under that umask, which
/// answers true and runs the body, then answers false once the child
/// passed: std has no umask call, and histor makes no `unsafe` one.
fn under_umask_022(name: &str) -> bool {
    if std::env::var_os("HISTOR_UNIT_UMASK_CHILD").is_some() {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        assert!(status.lines().any(|l| l == "Umask:\t0022"), "{status}");
        return true;
    }
    let out = std::process::Command::new("sh")
        .args(["-c", "umask 022 && exec \"$0\" \"$@\""])
        .arg(std::env::current_exe().unwrap())
        .args([name, "--exact", "--test-threads=1"])
        .env("HISTOR_UNIT_UMASK_CHILD", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}{stderr}");
    assert!(
        stdout.contains("1 passed"),
        "the child ran no test: {stdout}"
    );
    false
}

#[cfg(feature = "failpoints")]
mod armed;
mod checks;
mod cleanup;
mod commit;
mod sessions;
