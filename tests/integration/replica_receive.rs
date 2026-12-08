//! Admission by `histor replica receive`: units fast-forward into a new
//! epoch's vault through the need pages, each record checked before any
//! page, and a refusal ending its scope only. Only a `failpoints` build
//! reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::os::unix::fs::MetadataExt;

use serde_json::{json, Value};

use crate::common::canonical;
use crate::replica_chain::{enroll, objects, oid, rid, scope, Chain, Objects, LIMITS, POLICY};
use crate::replica_peer::{frame, offered, read_only, session, Home, REFUSED};
use crate::replica_wire::{
    bye, ledger, object_file, receipt, refused, sessions_left, unchanged, vault, Peer, ABORT, DATA,
    NEED, OBJECT, RECORD,
};

const KINDS: [&str; 4] = ["capture", "declare", "erase-complete", "erase-intent"];

fn start(h: &Home) -> Peer {
    Peer::start(&mut h.command(&[]))
}

/// §FS-replica.5 item 5 §FS-replica.6 items 2-6: a new epoch's vault is
/// created from the pinned id, each record's need page asks for its own
/// objects, the receipt names the new head, and a second session is noop.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_unit_fast_forwards_a_new_epoch_and_then_is_noop() {
    let h = Home::new("rx-ff");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let mut c = Chain::new(&a);
    let x: &[u8] = b"the bytes of x";
    let r1 = c.capture(&[&oid(x)]);
    let mut p = start(&h);
    let s = p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(s[0]["verdict"], "send", "{s:?}");
    let mut want = vec![oid(x), oid(POLICY)];
    want.sort();
    assert_eq!(p.record(&r1, &objects(&[x, POLICY])), Ok(vec![want]));
    assert_eq!(receipt(&p.commit()), (1, rid(&r1)));
    p.next();
    bye(p);
    let v = vault(&h, &a);
    assert_eq!(
        fs::read_to_string(v.join("HEAD")).unwrap(),
        format!("{}\n", rid(&r1))
    );
    assert!(object_file(&v, &oid(x)).is_file());
    assert_eq!(sessions_left(&h), 0);

    let mut p = start(&h);
    let s = p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(
        (s[0]["verdict"].as_str(), &s[0]["head"]["seq"]),
        (Some("noop"), &json!("1"))
    );
    p.next();
    bye(p);
    let lines = ledger(&h);
    let units = lines.iter().filter(|l| l["event"] == "unit").count();
    let offered = lines.iter().filter(|l| l["event"] == "offered").count();
    assert_eq!((units, offered), (1, 2), "{lines:?}");
}

/// §FS-replica.14 item 5: two units commit, the third is cut by the end of
/// input inside an object: `HEAD` is the second's, the receipts match, and
/// the third's buffers are gone.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_unit_cut_by_the_end_of_input_leaves_the_committed_ones() {
    let h = Home::new("rx-eof");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let mut c = Chain::new(&a);
    let xs: Vec<Vec<u8>> = (0..3)
        .map(|i| format!("x{i}").repeat(1000).into_bytes())
        .collect();
    let rs: Vec<Vec<u8>> = xs.iter().map(|x| c.capture(&[&oid(x)])).collect();
    let mut p = start(&h);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    for i in 0..2 {
        let have = objects(&[&xs[i], POLICY]);
        assert_eq!(
            receipt(&p.unit(&[&rs[i]], &have)),
            (i as u64 + 1, rid(&rs[i]))
        );
    }
    p.raw(&frame(RECORD, &rs[2]));
    let (t, page) = p.recv().unwrap();
    assert_eq!((t, &page["ids"]), (NEED, &json!([oid(&xs[2])])));
    p.send(
        OBJECT,
        &json!({"id": oid(&xs[2]), "size": xs[2].len().to_string()}),
    );
    p.raw(&frame(DATA, &xs[2][..10]));
    let (code, rest, _) = p.finish();
    assert_eq!((code, rest.len()), (0, 0));
    let v = vault(&h, &a);
    assert_eq!(
        fs::read_to_string(v.join("HEAD")).unwrap(),
        format!("{}\n", rid(&rs[1]))
    );
    assert!(!object_file(&v, &oid(&xs[2])).exists());
    assert_eq!(sessions_left(&h), 0);
}

/// §FS-replica.4 item 4: a refusal ends its scope only; the sender's frames
/// of the open page are discarded to its `next`, and the next scope admits.
/// An `abort` discards its unit and the scope goes on.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_refused_scope_does_not_stop_the_next() {
    let h = Home::new("rx-next");
    let (a, b) = (scope('a'), scope('b'));
    enroll(&h, &[&a, &b], LIMITS);
    let (mut ca, mut cb) = (Chain::new(&a), Chain::new(&b));
    let (x, y): (&[u8], &[u8]) = (b"x", b"y");
    let ra = ca.capture(&[&oid(x)]);
    let rb = cb.capture(&[&oid(y)]);
    let mut p = start(&h);
    p.hello(vec![
        offered(&a, ca.offer(), &KINDS),
        offered(&b, cb.offer(), &KINDS),
    ]);
    p.raw(&frame(RECORD, &ra));
    assert_eq!(p.recv().unwrap().0, NEED);
    p.send(ABORT, &json!({"scope": a}));
    let mut bad = objects(&[POLICY]);
    bad.insert(oid(x), y.to_vec());
    assert_eq!(refused(&p.unit(&[&ra], &bad)), "object_mismatch");
    p.next();
    assert_eq!(receipt(&p.unit(&[&rb], &objects(&[y, POLICY]))).1, rid(&rb));
    p.next();
    bye(p);
    unchanged(&h, &a, &[]);
    assert_eq!(sessions_left(&h), 0);
}

/// §FS-replica.6 items 4 and 6: an object `gone` while an intent of the
/// unit withholds it is admitted through the intent; committed before the
/// intent it is `bytes_missing`; streamed while the unit's intent targets
/// it, `erased`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_gone_object_needs_an_erasure_of_the_unit() {
    let h = Home::new("rx-gone");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let x: &[u8] = b"to be erased";
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x)]);
    let r2 = c.erasure(&[&oid(x)], None);
    let mut p = start(&h);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    let policy = objects(&[POLICY]);
    assert_eq!(refused(&p.unit(&[&r1], &policy)), "bytes_missing");
    p.next();
    bye(p);
    let mut p = start(&h);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(
        refused(&p.unit(&[&r1, &r2], &objects(&[x, POLICY]))),
        "erased"
    );
    p.next();
    bye(p);
    let mut p = start(&h);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(receipt(&p.unit(&[&r1, &r2], &policy)), (2, rid(&r2)));
    p.next();
    bye(p);
    let v = vault(&h, &a);
    assert!(!object_file(&v, &oid(x)).exists());
    let r = h
        .env
        .histor(&["--store", v.to_str().unwrap(), "show", &oid(x)]);
    let err: Value = serde_json::from_slice(&r.stderr).unwrap();
    assert_eq!((r.code, &err["code"]), (1, &json!("erased")));
    assert_eq!(sessions_left(&h), 0);
}

/// Sends `bytes` as a scope's first record and returns the frame it gets.
fn first_record(h: &Home, c: &Chain, bytes: &[u8]) -> (u8, Value) {
    let mut p = start(h);
    p.hello(vec![offered(&c.scope, Some((1, &rid(bytes))), &KINDS)]);
    p.raw(&frame(RECORD, bytes));
    let f = p.recv().unwrap();
    p.next();
    bye(p);
    f
}

/// §FS-replica.6 items 1-2: each record is checked before any page: an
/// unknown kind, non-canonical bytes, a null-policy capture, a declare with
/// a policy, a genesis on the wire, a bad erase-complete link and an
/// unpinned policy are each refused with no need frame, the last with its
/// policy id in the refusal and the ledger.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn each_record_is_checked_before_any_need() {
    let h = Home::new("rx-checks");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let c = Chain::new(&a);
    let other = oid(b"another policy");
    let mut unknown = c.draft("capture", Some(&oid(POLICY)), &[], Value::Null);
    unknown["kind"] = json!("frobnicate");
    let genesis = json!({
        "schema": "histor.record.v1", "scope": a, "seq": "0", "parent": null,
        "kind": "genesis", "work": [], "policy": null, "tree": null, "body": null,
        "objects": [], "erasure": null,
    });
    let link = json!({"targets": [oid(b"t")], "reason_code": "owner_request",
                      "authority_ref": null, "intent": format!("record:{}", "7".repeat(64))});
    let mut noncanonical = canonical(&c.draft("capture", Some(&oid(POLICY)), &[], Value::Null));
    noncanonical.insert(1, b' ');
    let cases = [
        (canonical(&unknown), "protocol_unsupported"),
        (noncanonical, "record_noncanonical"),
        (
            canonical(&c.draft("capture", None, &[], Value::Null)),
            "record_invalid",
        ),
        (
            canonical(&c.draft("declare", Some(&oid(POLICY)), &[], Value::Null)),
            "record_invalid",
        ),
        (canonical(&genesis), "sequence_invalid"),
        (
            canonical(&c.draft("erase-complete", None, &[], link)),
            "record_invalid",
        ),
        (
            canonical(&c.draft("capture", Some(&other), &[], Value::Null)),
            "policy_unpinned",
        ),
    ];
    for (bytes, want) in cases {
        let f = first_record(&h, &c, &bytes);
        assert_eq!(f.0, REFUSED, "{want}: {f:?}");
        assert_eq!(f.1["code"], want, "{f:?}");
        if want == "policy_unpinned" {
            assert_eq!(f.1["detail"], json!({"policy": other}));
        }
    }
    let refusals: Vec<Value> = ledger(&h)
        .into_iter()
        .filter(|l| l["event"] == "refused")
        .collect();
    assert_eq!(refusals.len(), 7, "{refusals:?}");
    assert_eq!(refusals[6]["detail"], json!({"policy": other}));
    unchanged(&h, &a, &[]);
}

/// §FS-replica.4 items 1 and 4: a record naming 10,000 objects has them
/// asked in pages of at most 4096 ids, each page sorted; the unit `abort`
/// ends discards every buffer and admits nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn ten_thousand_objects_arrive_in_three_pages() {
    let h = Home::new("rx-pages");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let bytes: Vec<Vec<u8>> = (0..10_000).map(|i| format!("o{i}").into_bytes()).collect();
    let mut have: Objects = bytes.iter().map(|b| (oid(b), b.clone())).collect();
    have.insert(oid(POLICY), POLICY.to_vec());
    let ids: Vec<String> = bytes.iter().map(|b| oid(b)).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut c = Chain::new(&a);
    let r1 = c.capture(&refs);
    let mut p = start(&h);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    let pages = p.record(&r1, &have).unwrap();
    let sizes: Vec<usize> = pages.iter().map(Vec::len).collect();
    assert_eq!(sizes, [4096, 4096, 1809]);
    assert!(pages.iter().all(|pg| pg.windows(2).all(|w| w[0] < w[1])));
    p.send(ABORT, &json!({"scope": a}));
    // While the session lives the aborted unit's buffers are gone: the
    // record is asked again from its first page, nothing of it sent yet.
    p.raw(&frame(RECORD, &r1));
    let (t, v) = p.recv().unwrap();
    assert_eq!((t, v["ids"].as_array().unwrap().len()), (NEED, 4096));
    unchanged(&h, &a, &[]);
    p.send(ABORT, &json!({"scope": a}));
    p.next();
    bye(p);
    unchanged(&h, &a, &[]);
    assert_eq!(sessions_left(&h), 0);
}

/// §FS-replica.6 item 3: a need page is judged against the destination
/// vault alone, so scope B naming an object held only in A gets its own
/// copy, of another inode.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_scope_gets_its_own_copy_of_an_object_another_holds() {
    let h = Home::new("rx-copy");
    let (a, b) = (scope('a'), scope('b'));
    enroll(&h, &[&a, &b], LIMITS);
    let x: &[u8] = b"shared bytes";
    let (mut ca, mut cb) = (Chain::new(&a), Chain::new(&b));
    let (ra, rb) = (ca.capture(&[&oid(x)]), cb.capture(&[&oid(x)]));
    let mut p = start(&h);
    p.hello(vec![
        offered(&a, ca.offer(), &KINDS),
        offered(&b, cb.offer(), &KINDS),
    ]);
    let have = objects(&[x, POLICY]);
    assert_eq!(receipt(&p.unit(&[&ra], &have)).0, 1);
    p.next();
    assert_eq!(
        p.record(&rb, &have).unwrap().concat().len(),
        2,
        "B asks for X itself"
    );
    assert_eq!(receipt(&p.commit()).0, 1);
    p.next();
    bye(p);
    let ino = |s: &str| {
        fs::metadata(object_file(&vault(&h, s), &oid(x)))
            .unwrap()
            .ino()
    };
    assert_ne!(ino(&a), ino(&b));
}

/// §FS-replica.6 item 4: bytes that do not hash to their header's id are
/// `object_mismatch` naming it, and leave nothing in `incoming` or the vault.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_object_mismatch_leaves_no_trace() {
    let h = Home::new("rx-mismatch");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let x: &[u8] = b"the real x";
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x)]);
    let mut p = start(&h);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    let mut have = objects(&[POLICY]);
    have.insert(oid(x), b"not the real x".to_vec());
    let f = p.record(&r1, &have).unwrap_err();
    assert_eq!(
        (refused(&f), &f.1["detail"]),
        ("object_mismatch", &json!({"object": oid(x)}))
    );
    unchanged(&h, &a, &[]);
    p.next();
    bye(p);
    unchanged(&h, &a, &[]);
    assert_eq!(sessions_left(&h), 0);
}

/// §FS-replica.3 item 3: `incoming` and the tree on one device refuse the
/// start, `usage` and exit 2, before any frame, unless the entry allows it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_shared_device_refuses_to_start() {
    let h = Home::new("rx-device");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let text = fs::read_to_string(&h.enrollment).unwrap();
    let text = text.replace("allow_same_device = true\n", "");
    read_only(&h.enrollment, text.as_bytes());
    let r = h.receive(&mut h.command(&[]), session(vec![]));
    assert_eq!((r.code, r.frames.len()), (2, 0), "{}", r.error_text());
    assert_eq!(r.error()["code"], "usage");
}
