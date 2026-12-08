//! An acknowledgement's shape, the typed erasure lists of a state file, an
//! intent's `targets_digest` and the organization's fault entries.
//! §FS-replica.10 items 3-4 and 6 §FS-replica.9 item 6 §FS-replica.13 item 6

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::ack_verify::{shape, well_formed, LIVE_REMOVED, MAX_REJECTED, SCHEMA};
use super::guard::Process;
use super::resume::{Cause, Faults};
use super::state::{self, ScopeState, StateDir};
use crate::model::ids::{hex, ObjectId, ScopeId};
use crate::store::testing::TempDir;
use crate::store::{canonical, erasure};

fn intent() -> String {
    format!("record:{}", "b".repeat(64))
}

fn statement(edit: fn(&mut Value)) -> Vec<u8> {
    let mut v = json!({
        "schema": SCHEMA, "scope": "a".repeat(32), "epoch": "1", "intent": intent(),
        "targets_digest": format!("sha256:{}", "c".repeat(64)),
        "milestone": LIVE_REMOVED, "snapshot": "tank/replica@daily:1-x",
    });
    edit(&mut v);
    canonical::to_bytes(&v).unwrap()
}

/// §FS-replica.10 item 6: only canonical JSON of exactly the fields, each
/// of its type, is an acknowledgement; its milestone is a binding.
#[test]
fn only_the_exact_shape_is_an_acknowledgement() {
    let ack = shape(&statement(|_| {})).unwrap();
    assert_eq!((ack.key.0, ack.key.1.to_string()), (1, intent()));
    let confirmed = shape(&statement(|v| v["milestone"] = json!("confirmed")));
    assert_eq!(confirmed.unwrap().milestone, "confirmed");
    let bad: [fn(&mut Value); 13] = [
        |v| v["schema"] = json!("histor.ack.v2"),
        |v| v["extra"] = json!(null),
        |v| drop(v.as_object_mut().unwrap().remove("snapshot")),
        |v| v["epoch"] = json!("0"),
        |v| v["epoch"] = json!(1),
        |v| v["intent"] = json!("b".repeat(64)),
        |v| v["scope"] = json!("a".repeat(31)),
        |v| v["targets_digest"] = json!(format!("sha1:{}", "c".repeat(64))),
        |v| v["targets_digest"] = json!(format!("sha256:{}", "C".repeat(64))),
        |v| v["snapshot"] = json!(""),
        |v| v["snapshot"] = json!("s".repeat(256)),
        |v| v["snapshot"] = json!("tank replica"),
        |v| v["milestone"] = json!(1),
    ];
    for (i, edit) in bad.into_iter().enumerate() {
        assert_eq!(shape(&statement(edit)), None, "{i}");
    }
    let mut spaced = statement(|_| {});
    spaced.insert(1, b' ');
    assert_eq!(shape(&spaced), None, "not canonical");
}

/// §FS-replica.9 item 6: a state file's erasure lists hold their typed
/// entries only, and `rejected` at most 256.
#[test]
fn a_state_file_holds_only_typed_erasure_entries() {
    let time = "2026-12-08T00:00:00.000000Z";
    let digest = format!("sha256:{}", "c".repeat(64));
    let pending = json!({"epoch": "1", "intent": intent(), "targets_digest": digest,
                         "sent_at": time, "ack": null});
    let mut acked = pending.clone();
    acked["ack"] = json!({"snapshot": "s@1", "verified_at": time});
    let echo = json!({"epoch": "1", "intent": intent()});
    let rejected = json!({"epoch": "2", "intent": intent(), "why": "not_run"});
    let good = [
        vec![pending.clone(), acked],
        vec![echo.clone()],
        vec![rejected.clone()],
    ];
    assert!(well_formed(&good));
    let edit = |v: &Value, k: &str, x: Value| {
        let mut v = v.clone();
        v[k] = x;
        v
    };
    for lists in [
        [
            vec![edit(&pending, "sent_at", json!("yesterday"))],
            vec![],
            vec![],
        ],
        [
            vec![edit(&pending, "ack", json!({"snapshot": "s"}))],
            vec![],
            vec![],
        ],
        [
            vec![edit(&pending, "targets_digest", json!("d"))],
            vec![],
            vec![],
        ],
        [vec![], vec![edit(&echo, "why", json!("binding"))], vec![]],
        [vec![], vec![edit(&echo, "epoch", json!("0"))], vec![]],
        [vec![], vec![], vec![edit(&rejected, "why", json!("other"))]],
        [vec![], vec![], vec![rejected.clone(); MAX_REJECTED + 1]],
    ] {
        assert!(!well_formed(&lists), "{lists:?}");
    }
    let state = ScopeState {
        intents: vec![pending],
        echo: vec![echo],
        ..ScopeState::default()
    };
    let bytes = canonical::to_bytes(&state.to_value()).unwrap();
    assert_eq!(ScopeState::from_bytes(&bytes), Some(state.clone()));
    let mut v = state.to_value();
    v["echo"] = json!([{"epoch": "1"}]);
    let bytes = canonical::to_bytes(&v).unwrap();
    assert_eq!(ScopeState::from_bytes(&bytes), None, "an untyped entry");
}

/// §FS-replica.10 item 3: the digest of the sorted targets' canonical
/// array, its trailing LF included, whatever their order in the intent.
#[test]
fn a_targets_digest_is_of_the_sorted_canonical_array() {
    let x = ObjectId::from_hex(&"1".repeat(64)).unwrap();
    let y = ObjectId::from_hex(&"2".repeat(64)).unwrap();
    let d = erasure::targets_digest(&[y.clone(), x.clone()]);
    assert_eq!(d, erasure::targets_digest(&[x.clone(), y.clone()]));
    let bytes = format!("[\"{x}\",\"{y}\"]\n");
    assert_eq!(d, format!("sha256:{}", hex(&Sha256::digest(bytes))));
}

/// §FS-replica.13 item 6: an `ack` fault's entry as `faults.json` holds
/// it, each naming the one before it as `prior`, its fault id its canonical
/// bytes' SHA-256, and a fault of a cause, scope and epoch already recorded
/// adds none; a file that is no array of entries is not read.
#[test]
fn a_fault_is_recorded_once_each_naming_the_one_before() {
    let t = TempDir::new("sender-faults");
    let dir = StateDir::open(&t.0.join("state"), &Process::current()).unwrap();
    let mut f = Faults::read(&dir).unwrap();
    assert!(f.0.is_empty());
    let (a, b) = (
        ScopeId::from_hex(&"a".repeat(32)).unwrap(),
        ScopeId::from_hex(&"b".repeat(32)).unwrap(),
    );
    let at = "2026-12-08T00:00:00.000000Z";
    f.add(&dir, "demo", (Cause::Ack, &a, 1), at).unwrap();
    let later = "2026-12-09T00:00:00.000000Z";
    f.add(&dir, "demo", (Cause::Ack, &a, 1), later).unwrap();
    f.add(&dir, "demo", (Cause::Ack, &a, 2), at).unwrap();
    f.add(&dir, "demo", (Cause::Ack, &b, 1), at).unwrap();
    let file = t.0.join("state/faults.json");
    let entries: Vec<Value> = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(
        entries[0],
        json!({"organization": "demo", "cause": "ack", "scope": a.hex(), "epoch": "1",
               "at": at, "prior": null})
    );
    for (n, pair) in entries.windows(2).enumerate() {
        let id = hex(&Sha256::digest(canonical::to_bytes(&pair[0]).unwrap()));
        assert_eq!(
            (f.0[n].id().hex(), &pair[1]["prior"]),
            (id.as_str(), &json!(id))
        );
    }
    std::fs::write(&file, b"{}\n").unwrap();
    assert!(Faults::read(&dir).is_err(), "unreadable");
}

/// §FS-replica.9 item 6: a state that would pass the cap it is read back
/// with is not stored, and the one stored before it still reads, so the
/// erasures an intent list piles up never make a scope's state unreadable.
#[test]
fn a_state_past_its_read_cap_is_never_stored() {
    let t = TempDir::new("sender-state-cap");
    let dir = StateDir::open(&t.0.join("state"), &Process::current()).unwrap();
    let id = ScopeId::from_hex(&"c".repeat(32)).unwrap();
    let small = ScopeState::default();
    dir.store(&id, &small).unwrap();
    let entry = |i: usize| {
        json!({"epoch": "1", "intent": format!("record:{i:064x}"), "ack": null,
               "targets_digest": format!("sha256:{i:064x}"),
               "sent_at": "2026-12-08T00:00:00.000000Z"})
    };
    let each = canonical::to_bytes(&entry(0)).unwrap().len();
    let big = ScopeState {
        intents: (0..(state::CAP as usize / each + 1)).map(entry).collect(),
        ..ScopeState::default()
    };
    assert!(dir.store(&id, &big).is_err());
    assert_eq!(dir.scope(&id), Ok(small));
}
