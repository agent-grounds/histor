//! What a cut lets finish first: a commit under way, with its `unit` line
//! and no receipt after it, and a repair batch's `repaired` line. Only a
//! `failpoints` build reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::time::Duration;

use serde_json::{json, Value};

use crate::replica_chain::{enroll, objects, oid, rid, scope, Chain, LIMITS, POLICY};
use crate::replica_peer::{offered, Home};
use crate::replica_repair::{admit, corrupt, found, repair_list, repaired};
use crate::replica_wire::{
    armed, buffers, ledger, paused, resume, vault, Peer, COMMIT, NEED, RECEIPT,
};

const KINDS: [&str; 1] = ["capture"];

/// A home with scope `a` enrolled, and its chain.
fn home(tag: &str) -> (Home, String, Chain) {
    let h = Home::new(tag);
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let c = Chain::new(&a);
    (h, a, c)
}

/// The `code` of a cut session's error envelope.
fn code(err: &str) -> Value {
    let env: Value = serde_json::from_str(err).unwrap();
    env["code"].clone()
}

/// §FS-replica.13 item 1 §FS-replica.7 item 2: a stall that passes while a
/// commit runs cuts the session only once the commit has finished: `HEAD`
/// is the unit's, its one `unit` line is written beside the cut's
/// `transport_failed` line, the session exits 1 with that envelope and
/// sends no receipt, and no buffer is left.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_cut_lets_a_commit_under_way_finish_and_sends_no_receipt() {
    let (h, a, mut c) = home("rx-cut-commit");
    let x = vec![b'x'; 1000];
    let r1 = c.capture(&[&oid(&x)]);
    let (mut cmd, pause) = armed(&h, "admit.after_restage=pause,timers=100");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.record(&r1, &objects(&[&x, POLICY])).unwrap();
    p.send(COMMIT, &json!({}));
    paused(&pause, "admit.after_restage");
    // Well past the 1.2 s stall the scaled timers set: the cut has begun.
    std::thread::sleep(Duration::from_secs(3));
    resume(&pause, "admit.after_restage");
    let (exit, rest, err) = p.finish();
    assert_eq!((exit, code(&err)), (1, json!("transport_failed")), "{err}");
    assert!(rest.iter().all(|f| f.0 != RECEIPT), "{rest:?}");
    let head = fs::read_to_string(vault(&h, &a).join("HEAD")).unwrap();
    assert_eq!(head, format!("{}\n", rid(&r1)));
    let lines = ledger(&h);
    let units = lines.iter().filter(|l| l["event"] == "unit").count();
    let cuts = lines.iter().filter(|l| l["code"] == "transport_failed");
    assert_eq!((units, cuts.count()), (1, 1));
    assert!(buffers(&h).is_empty());
}

/// §FS-replica.8 item 3 §FS-replica.13 item 1: a repair batch the session's
/// limits cut after it replaced one object writes its one `repaired` line:
/// of x and z listed, x is replaced, then the peer stalls; the session
/// exits 1 with `transport_failed`, and verify finds z alone.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_cut_repair_batch_writes_its_line() {
    let (h, a, mut c) = home("rx-cut-repair");
    let (x, z): (&[u8], &[u8]) = (b"x bytes", b"z bytes");
    let r1 = c.capture(&[&oid(x), &oid(z)]);
    admit(&h, &c, &[&r1], &objects(&[x, z, POLICY]));
    let v = vault(&h, &a);
    corrupt(&v, &oid(x));
    corrupt(&v, &oid(z));
    repair_list(&h, &a, vec![oid(x), oid(z)]);
    let (mut cmd, _) = armed(&h, "repair.after_replace=pause,timers=100");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(p.recv().unwrap().0, NEED);
    p.object(&oid(x), x, 1 << 20);
    let (exit, err) = p.exit_within(Duration::from_secs(20));
    assert_eq!((exit, code(&err)), (Some(1), json!("transport_failed")));
    let lines = repaired(&h);
    assert_eq!((lines.len(), &lines[0]["objects"]), (1, &json!("1")));
    assert_eq!(found(&h, &v, "object"), vec![oid(z)]);
    assert!(buffers(&h).is_empty());
}
