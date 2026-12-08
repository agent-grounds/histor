//! The sender's reads of an origin and the units it cuts from them: the
//! safe opener's rule behind a swapped directory, a cut's chain and its
//! erasures, the minimal unit an erasure extends, and a chain rewritten
//! under a cut. §FS-replica.9 item 2 §FS-replica.5 items 1-2

use std::fs;
use std::os::unix::fs::{symlink, MetadataExt};

use serde_json::json;

use super::cut::Chain;
use super::origin::{Fault, Origin};
use crate::model::ids::{ObjectId, RecordId, ScopeId, WorkId};
use crate::store::chain::{self, Draft, Plan};
use crate::store::records::{self, Kind};
use crate::store::safe::Case;
use crate::store::testing::TempDir;
use crate::store::vault::Vault;
use crate::store::{erasure, Store};

/// A vault of scope `7…7` with a capture per body, each its own record.
struct Fixture {
    _t: TempDir,
    store: Store,
    scope: ScopeId,
    uid: u32,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let t = TempDir::new(tag);
        let v = Vault::create(&t.0.join("v")).unwrap();
        let scope = ScopeId::from_hex(&"7".repeat(32)).unwrap();
        chain::genesis(&v, &scope).unwrap();
        let uid = fs::metadata(v.root()).unwrap().uid();
        let store = Store::open(v.root()).unwrap();
        Fixture {
            _t: t,
            store,
            scope,
            uid,
        }
    }

    fn origin(&self, uid: u32) -> Origin {
        Origin::new(self.store.vault.root(), uid, 1 << 16)
    }

    fn capture(&self, body: &[u8]) -> RecordId {
        let appended = chain::append(&self.store, |t| {
            let mut d = Draft::new(Kind::Capture);
            d.work = vec![WorkId::from_hex(&"9".repeat(32)).unwrap()];
            d.body = Some(t.put_object(body)?);
            Ok::<_, crate::store::Error>(Plan::Append(d))
        });
        appended.unwrap().unwrap().record
    }

    /// Erases `target`: an intent, then its completion.
    fn erase(&self, target: &ObjectId) {
        let body = |reason: &ObjectId| {
            json!({"schema": "histor.event.v1",
                   "source": {"origin": "histor", "kind": "erase", "native_id": null,
                              "adapter_version": "histor-erase-v1"},
                   "observed_at": "2026-01-01T00:00:00Z", "source_event_id": null,
                   "relations": [], "coverage": [], "omitted": [],
                   "details": {"reason": reason.to_string()}})
        };
        erasure::erase(&self.store, target, "owner_request", body, b"synthetic").unwrap();
    }
}

/// §FS-replica.9 item 2: a records directory swapped for a symlink to files
/// the owner owns is read, with no path containment; the same file is
/// refused as `owner` when the configured uid is another's.
#[test]
fn a_swapped_directory_is_read_and_a_non_owner_file_behind_it_refused() {
    let f = Fixture::new("origin-swapped");
    let r = f.capture(b"behind a swapped directory");
    let file = records::path(&f.store.vault, &r);
    let dir = file.parent().unwrap();
    let moved = f.store.vault.root().with_file_name("moved");
    fs::rename(dir, &moved).unwrap();
    symlink(&moved, dir).unwrap();
    assert!(f.origin(f.uid).record(&r).is_ok());
    let other = f.origin(f.uid + 1).record(&r).map(|_| ());
    assert_eq!(other, Err(Fault::Refused(Case::Owner)));
}

/// §FS-replica.9 item 1: a genesis that is not the configured scope is
/// `identity_conflict`.
#[test]
fn a_genesis_of_another_scope_is_identity_conflict() {
    let f = Fixture::new("origin-identity");
    let other = ScopeId::from_hex(&"8".repeat(32)).unwrap();
    let got = Chain::read(&f.origin(f.uid), &other).map(|_| ());
    assert_eq!(got, Err(Fault::Identity));
    assert!(Chain::read(&f.origin(f.uid), &f.scope).is_ok());
}

/// §FS-replica.5 items 1-2: a unit is one record, extended through the
/// intent and the completion of an erasure that withholds an object it
/// names; one the offer does not reach waits. An intent read again after
/// the cut names its targets.
#[test]
fn a_unit_is_extended_through_the_erasure_of_its_object() {
    let f = Fixture::new("origin-unit");
    let o = f.origin(f.uid);
    let r1 = f.capture(b"to be erased");
    f.capture(b"kept");
    let mut c = Chain::read(&o, &f.scope).unwrap();
    assert_eq!((c.unit(1, 2), c.unit(2, 2)), (Some((1, 1)), Some((2, 2))));
    let x = chain_body(&c, 1);
    f.erase(&x);
    let new = c.reread(&o).unwrap();
    assert_eq!(new.into_iter().collect::<Vec<_>>(), vec![x.clone()]);
    assert_eq!(c.head().seq, 4);
    assert_eq!(c.erased_at(&x), Some(3));
    assert_eq!(c.unit(1, 3), None, "the unit passes the offer: it waits");
    assert_eq!(c.unit(1, 4), Some((1, 4)));
    assert_eq!((c.unit(2, 4), c.unit(3, 4)), (Some((2, 2)), Some((3, 3))));
    assert_eq!(c.at(1), Some(&r1));
    let kinds: Vec<&str> = c.kinds(1, 4).iter().map(|k| k.as_str()).collect();
    assert_eq!(kinds, ["capture", "erase-complete", "erase-intent"]);
}

fn chain_body(c: &Chain, seq: u64) -> ObjectId {
    c.record(seq).body.clone().unwrap()
}

/// §FS-replica.5 item 2: a `HEAD` that left the cut's chain is
/// `origin_rewritten`, with `truncated` when the chain is shorter.
#[test]
fn a_chain_rewritten_under_the_cut_is_origin_rewritten() {
    let f = Fixture::new("origin-rewritten");
    let o = f.origin(f.uid);
    let r1 = f.capture(b"one");
    f.capture(b"two");
    let mut c = Chain::read(&o, &f.scope).unwrap();
    let head = chain::head_path(&f.store.vault);
    fs::write(&head, format!("{r1}\n")).unwrap();
    assert_eq!(c.reread(&o), Err(Fault::Rewritten { truncated: true }));
    let mut c2 = Chain::read(&o, &f.scope).unwrap();
    f.capture(b"another two");
    assert!(
        c2.reread(&o).is_ok(),
        "a chain that grew from the cut is read on"
    );
    fs::write(&head, format!("{r1}\n")).unwrap();
    f.capture(b"a fork");
    let got = c2.reread(&o);
    assert_eq!(got, Err(Fault::Rewritten { truncated: false }));
}

/// §FS-replica.5 item 2: a record past the cut whose `seq` skips ahead of
/// its parent's is refused when `HEAD` is read again, and nothing of it is
/// indexed, so no unit reaches past the chain.
#[test]
fn a_record_past_the_cut_that_skips_a_seq_is_refused() {
    let f = Fixture::new("origin-skip");
    let o = f.origin(f.uid);
    let r1 = f.capture(b"one");
    let mut c = Chain::read(&o, &f.scope).unwrap();
    let (mut r, _) = records::read(&f.store.vault, &r1).unwrap();
    r.seq += 40;
    r.parent = Some(r1.clone());
    let (id, bytes) = r.encode();
    let path = records::path(&f.store.vault, &id);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, bytes).unwrap();
    fs::write(chain::head_path(&f.store.vault), format!("{id}\n")).unwrap();
    assert_eq!(c.reread(&o), Err(Fault::Unreadable));
    assert_eq!(c.head().seq, 1, "nothing was indexed");
    assert_eq!(c.unit(1, 1), Some((1, 1)));
}
