//! How `histor replica receive` holds a sender to its own unit: answers
//! within the open page and once each, cuts between any two frames of a
//! unit, an id staged in the unit not asked again, a record checked against
//! the offer, and the hello's `max_record_bytes` as a cap. Only a
//! `failpoints` build reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::replica_chain::{enroll, objects, oid, rid, scope, Chain, Objects, LIMITS, POLICY};
use crate::replica_peer::{frame, hello, offered, Home, HELLO, REFUSED};
use crate::replica_wire::{
    armed, buffers, bye, ledger, receipt, refused, unchanged, Peer, ABORT, DATA, NEED, OBJECT,
    RECORD,
};

const KINDS: [&str; 2] = ["capture", "erase-intent"];

fn start(h: &Home) -> Peer {
    Peer::start(&mut h.command(&[]))
}

/// Sends `record` and takes home's first need page, checking that no
/// buffer is left of what came before: its ids.
fn asked(p: &mut Peer, h: &Home, record: &[u8]) -> Vec<String> {
    p.raw(&frame(RECORD, record));
    let (t, v) = p.recv().unwrap();
    assert_eq!(t, NEED, "{v}");
    assert_eq!(buffers(h), Vec::<PathBuf>::new(), "no buffer of a cut unit");
    let ids = v["ids"].as_array().unwrap().iter();
    ids.map(|i| i.as_str().unwrap().to_string()).collect()
}

/// Answers `ids` from `have`, then takes home's empty page and commits.
fn fill(p: &mut Peer, ids: &[String], have: &Objects) -> (u8, Value) {
    for id in ids {
        p.object(id, &have[id], 1 << 20);
    }
    assert_eq!(p.answer(have), Ok(vec![]));
    p.commit()
}

/// An object header of `bytes` and its first `n` bytes in one data frame.
fn begin(p: &mut Peer, bytes: &[u8], n: usize) {
    p.send(
        OBJECT,
        &json!({"id": oid(bytes), "size": bytes.len().to_string()}),
    );
    p.raw(&frame(DATA, &bytes[..n]));
}

/// §FS-replica.4 item 4 §FS-replica.5 item 5 §FS-replica.14 item 5: an
/// `abort` between two data frames discards the unit and its buffer while
/// the scope goes on, and the unit then commits; a `next` between two data
/// frames, or between two objects of a page, cuts its unit and scope alone,
/// leaving no buffer and no vault, and the scope after it admits.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_unit_is_cut_between_any_two_of_its_frames() {
    let h = Home::new("rx-cut");
    let (a, b, d, e) = (scope('a'), scope('b'), scope('d'), scope('e'));
    enroll(&h, &[&a, &b, &d, &e], LIMITS);
    let x: &[u8] = &[b'x'; 3000];
    let have = objects(&[x, b"y", POLICY]);
    let mut chains: Vec<Chain> = [&a, &b, &d, &e].iter().map(|s| Chain::new(s)).collect();
    let r: Vec<Vec<u8>> = chains
        .iter_mut()
        .map(|c| c.capture(&[&oid(x), &oid(b"y")]))
        .collect();
    let mut p = start(&h);
    p.hello(
        chains
            .iter()
            .map(|c| offered(&c.scope, c.offer(), &KINDS))
            .collect(),
    );
    let ids = asked(&mut p, &h, &r[0]);
    begin(&mut p, x, 1000);
    p.send(ABORT, &json!({"scope": a}));
    assert_eq!(asked(&mut p, &h, &r[0]), ids, "the same unit, asked again");
    assert_eq!(receipt(&fill(&mut p, &ids, &have)).1, rid(&r[0]));
    p.next();
    asked(&mut p, &h, &r[1]);
    begin(&mut p, x, 1000);
    p.next();
    let ids = asked(&mut p, &h, &r[2]);
    let first = ids.iter().position(|i| *i == oid(x)).unwrap();
    p.object(&ids[first], &have[&ids[first]], 1 << 20);
    p.next();
    let ids = asked(&mut p, &h, &r[3]);
    assert_eq!(receipt(&fill(&mut p, &ids, &have)).1, rid(&r[3]));
    p.next();
    bye(p);
    unchanged(&h, &b, &[]);
    unchanged(&h, &d, &[]);
}

/// What a session that home ends for a violation leaves: exit 1, one
/// scope-less `protocol_violation`, and no buffer or vault of `scope`.
fn violated(p: Peer, h: &Home, scope: &str) {
    let (code, rest, err) = p.finish();
    assert_eq!(code, 1, "{rest:?} {err}");
    let last = rest.last().expect("a refusal");
    assert_eq!(
        (last.0, &last.1["code"]),
        (REFUSED, &json!("protocol_violation"))
    );
    assert!(last.1["scope"].is_null(), "{last:?}");
    unchanged(h, scope, &[]);
}

/// §FS-replica.6 item 4 §FS-replica.4 item 4: an object header outside the
/// open page and an `abort` naming another scope each end the session
/// before a byte of them is buffered, for an armed `receive.after_buffer`
/// would abort instead; so does an id answered twice. A header for an id
/// the unit withholds is refused `erased`, its scope alone.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn answers_are_held_to_their_page() {
    let h = Home::new("rx-page");
    let (a, b) = (scope('a'), scope('b'));
    enroll(&h, &[&a, &b], LIMITS);
    let (x, y): (&[u8], &[u8]) = (b"x bytes", b"y bytes");
    let have = objects(&[x, y, POLICY]);
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x)]);
    let mut plain = h.command(&[]);
    for case in 0..3 {
        // Armed, a buffer filled would abort the process rather than exit 1.
        let (mut cmd, _) = armed(&h, "receive.after_buffer");
        let mut p = Peer::start(if case == 1 { &mut plain } else { &mut cmd });
        p.hello(vec![offered(&a, c.offer(), &KINDS)]);
        asked(&mut p, &h, &r1);
        match case {
            0 => p.object(&oid(y), y, 1 << 20),
            1 => (0..2).for_each(|_| p.object(&oid(x), x, 1 << 20)),
            _ => p.send(ABORT, &json!({"scope": b})),
        }
        violated(p, &h, &a);
    }
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x)]);
    let r2 = c.erasure(&[&oid(x)], None);
    let r3 = c.capture(&[&oid(y)]);
    let mut p = start(&h);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.record(&r1, &have).unwrap();
    assert_eq!(p.record(&r2, &have), Ok(vec![]));
    p.raw(&frame(RECORD, &r3));
    assert_eq!(p.recv().unwrap(), (NEED, json!({"ids": [oid(y)]})));
    p.send(OBJECT, &json!({"id": oid(x), "size": x.len().to_string()}));
    let f = p.recv().unwrap();
    assert_eq!(
        (refused(&f), &f.1["detail"]),
        ("erased", &json!({"object": oid(x)}))
    );
    p.next();
    bye(p);
    unchanged(&h, &a, &[]);
}

/// §FS-replica.6 item 3 §FS-replica.7 item 2: an object staged for an
/// earlier record of the unit is not asked again: a second record naming it
/// has an empty page, and the unit's line counts it once.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_object_staged_in_the_unit_is_asked_once() {
    let h = Home::new("rx-once");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let x: &[u8] = b"named twice";
    let mut c = Chain::new(&a);
    let (r1, r2) = (c.capture(&[&oid(x)]), c.capture(&[&oid(x)]));
    let have = objects(&[x, POLICY]);
    let mut p = start(&h);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(p.record(&r1, &have).unwrap().concat().len(), 2);
    assert_eq!(p.record(&r2, &have), Ok(vec![]), "nothing asked again");
    assert_eq!(receipt(&p.commit()).1, rid(&r2));
    p.next();
    bye(p);
    let units: Vec<Value> = ledger(&h)
        .into_iter()
        .filter(|l| l["event"] == "unit")
        .collect();
    assert_eq!(
        (&units[0]["objects"], &units[0]["records"]),
        (&json!("2"), &json!("2"))
    );
}

/// §FS-replica.6 item 1: a record at the offer's `seq` whose id is not the
/// offer's head is `record_hash_mismatch` naming it, before any need page
/// and before its bytes are judged canonical, with a `refused` line.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_record_that_is_not_the_offers_head_is_refused() {
    let h = Home::new("rx-hash");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[]);
    let v: Value = serde_json::from_slice(&r1).unwrap();
    let loose = serde_json::to_vec_pretty(&v).unwrap();
    let other = format!("record:{}", "7".repeat(64));
    for bytes in [r1, loose] {
        let mut p = start(&h);
        p.hello(vec![offered(&a, Some((1, &other)), &KINDS)]);
        p.raw(&frame(RECORD, &bytes));
        let f = p.recv().unwrap();
        let want = ("record_hash_mismatch", &json!({"record": rid(&bytes)}));
        assert_eq!((refused(&f), &f.1["detail"]), want);
        p.next();
        bye(p);
        unchanged(&h, &a, &[]);
    }
    let codes: Vec<Value> = ledger(&h)
        .into_iter()
        .filter(|l| l["event"] == "refused")
        .map(|l| l["code"].clone())
        .collect();
    assert_eq!(codes, ["record_hash_mismatch", "record_hash_mismatch"]);
}

/// §FS-replica.4 item 1 §FS-replica.7 item 2: a hello's `max_record_bytes`
/// below the enrolled one is the session's cap: `half` is judged against
/// it, and a record one byte over it is refused from its header, exit 1.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_hellos_record_cap_below_the_entrys_is_the_cap() {
    let h = Home::new("rx-hello-cap");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[]);
    let len = r1.len() as u64;
    let session = |c: &Chain, cap: u64| {
        let mut p = start(&h);
        let mut v = hello(vec![offered(&a, c.offer(), &KINDS)]);
        v["max_record_bytes"] = json!(cap.to_string());
        p.send(HELLO, &v);
        assert_eq!(p.recv().unwrap().1["verdict"], "send");
        p
    };
    let mut p = session(&c, 2 * len);
    assert_eq!(receipt(&p.unit(&[&r1], &objects(&[POLICY]))).0, 1);
    p.next();
    bye(p);
    let units: Vec<Value> = ledger(&h)
        .into_iter()
        .filter(|l| l["event"] == "unit")
        .collect();
    assert_eq!(units[0]["half"], json!(true), "half of the hello's cap");
    let r2 = c.capture(&[]);
    let mut p = session(&c, r2.len() as u64 - 1);
    p.raw(&frame(RECORD, &r2)[..5]);
    let f = p.recv().unwrap();
    let want = ("unit_too_large", &json!({"limit": "record"}));
    assert_eq!((refused(&f), &f.1["detail"]), want);
    let (code, _, err) = p.finish();
    assert_eq!(code, 1, "{err}");
}
