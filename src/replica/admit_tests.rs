//! A unit admitted through a whole in-process session, where a test can
//! fail what no failpoint reaches: the fsync of `HEAD` once it is renamed.
//! Only a `failpoints` build accepts the self-owned control a test writes.
//! §FS-replica.6 item 6 §FS-replica.7 item 2 §FS-replica.14 item 5

use std::fs;

use serde_json::{json, Value};

use super::frame::{self, Type};
use super::proto::{empty, Code, Head};
use super::receive::{self, Ended};
use super::receive_tests::{entry, hello, id, offered, row, serve, wire};
use super::state_frame::Verdict;
use super::verdict_tests::place;
use crate::replica::guard::Process;
use crate::store::records::{self, Kind};
use crate::store::testing::TempDir;
use crate::store::vault::{self, Modes, Vault};
use crate::store::{canonical, chain, objects, FAIL_FSYNC_AFTER};

const POLICY: &[u8] = b"{\"schema\":\"histor.test.policy.v1\"}\n";

/// Every frame home sent, decoded.
fn sent(mut out: &[u8]) -> Vec<(Type, Value)> {
    let mut all = Vec::new();
    while let Ok(h) = frame::read_header(&mut out) {
        let v = canonical::parse(&frame::read_payload(&mut out, &h).unwrap()).unwrap();
        all.push((h.kind, v));
    }
    all
}

/// §FS-replica.6 item 6 §FS-replica.7 item 2: a unit whose `HEAD` was
/// renamed but not fsynced gets no receipt: its scope is refused
/// `io_failed`, its ledger line naming the unit's first `seq`, while `HEAD`
/// names it and its `unit` line is written, so the next session's state
/// frame names it once it has fsynced it, and refuses the scope `io_failed`
/// while that fsync fails. §FS-replica.4 item 3
#[test]
fn a_head_whose_fsync_fails_gets_no_receipt() {
    let t = TempDir::new("admit-unsynced");
    let policy = objects::hash(POLICY);
    let mut a = row('a');
    a.policies = [policy.clone()].into();
    let e = entry(&t.0, vec![a]);
    place(&e, 'a', 1);
    let root = vault::replica_root(&e.tree, &id('a'), 1);
    let v = Vault::create_replica(&root, Modes::REPLICA).unwrap();
    let genesis = chain::genesis(&v, &id('a')).unwrap();
    let r1 = canonical::to_bytes(&json!({
        "schema": "histor.record.v1", "scope": id('a').hex(), "seq": "1",
        "parent": genesis.to_string(), "kind": "capture", "work": [],
        "policy": policy.to_string(), "tree": null, "body": null,
        "objects": [policy.to_string()], "erasure": null,
    }))
    .unwrap();
    let head = Head {
        seq: 1,
        head: records::id_of(&r1),
    };
    let h = hello(vec![offered(id('a'), Some(head.clone()), &[Kind::Capture])]);
    let mut input = wire(&[(Type::Hello, h)]);
    frame::write(&mut input, Type::Record, &r1).unwrap();
    let size = POLICY.len().to_string();
    let header = json!({"id": policy.to_string(), "size": size});
    frame::write_json(&mut input, Type::Object, &header).unwrap();
    frame::write(&mut input, Type::Data, POLICY).unwrap();
    for t in [Type::Commit, Type::Next, Type::Bye] {
        frame::write_json(&mut input, t, &empty()).unwrap();
    }
    // The state frame's fsync of HEAD passes, the commit's fails.
    FAIL_FSYNC_AFTER.with(|f| f.replace(Some((root.join("HEAD"), 1))));
    let mut out = Vec::new();
    let got = receive::serve(&e, &Process::current(), &mut &input[..], &mut out);
    FAIL_FSYNC_AFTER.with(|f| f.replace(None));
    assert_eq!(got.map(|s| s.ended), Ok(Ended::Bye));
    let frames = sent(&out);
    let kinds: Vec<Type> = frames.iter().map(|(k, _)| *k).collect();
    let want = [Type::State, Type::Need, Type::Need, Type::Refused];
    assert_eq!(kinds, want, "no receipt: {frames:?}");
    let refusal = &frames[3].1;
    assert_eq!(
        (&refusal["code"], &refusal["scope"]),
        (&json!("io_failed"), &json!(id('a').hex()))
    );
    assert_eq!(chain::read_head(&v).unwrap(), head.head, "HEAD moved");
    let units: Vec<Value> = fs::read_dir(&e.tree)
        .unwrap()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().contains(".e1.ledger."))
        .flat_map(|f| {
            fs::read_to_string(f.path())
                .unwrap()
                .lines()
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .map(|l| serde_json::from_str::<Value>(&l).unwrap())
        .filter(|l| l["event"] != "offered")
        .collect();
    let events: Vec<&Value> = units.iter().map(|l| &l["event"]).collect();
    assert_eq!(events, ["unit", "refused"], "{units:?}");
    assert_eq!(
        units[0]["head"],
        head.to_value(),
        "the unit's line, HEAD having moved"
    );
    assert_eq!(
        (&units[1]["code"], &units[1]["seq"]),
        (&json!("io_failed"), &json!("1"))
    );
    let again = hello(vec![offered(id('a'), Some(head.clone()), &[Kind::Capture])]);
    let input = wire(&[
        (Type::Hello, again),
        (Type::Next, empty()),
        (Type::Bye, empty()),
    ]);
    // A state frame reports no head it could not make durable. §FS-replica.4 item 3
    FAIL_FSYNC_AFTER.with(|f| f.replace(Some((root.join("HEAD"), 0))));
    let (got, states, _) = serve(&e, &input);
    FAIL_FSYNC_AFTER.with(|f| f.replace(None));
    assert_eq!(got.map(|s| s.ended), Ok(Ended::Bye));
    let refused = (states[0].verdict, states[0].code, &states[0].head);
    assert_eq!(
        refused,
        (Verdict::Refused, Some(Code::of("io_failed")), &None)
    );
    let (got, states, _) = serve(&e, &input);
    assert_eq!(got.map(|s| s.ended), Ok(Ended::Bye));
    assert_eq!(
        (states[0].verdict, &states[0].head),
        (Verdict::Noop, &Some(head))
    );
}
