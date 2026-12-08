//! The host's acknowledgements and resume record, relayed verbatim by
//! `histor replica receive` until a hello echoes them, within the state
//! frame's bounds (§FS-replica.10 item 5, §FS-replica.4 item 3). Only a
//! `failpoints` build reads the self-owned enrollment and control files a
//! test can write.
#![cfg(feature = "failpoints")]

use std::fs;

use serde_json::{json, Value};

use crate::common::canonical;
use crate::replica_peer::{base64, hello, json as frame, offered, read_only, Home, Received};
use crate::replica_peer::{BYE, HELLO, NEXT};

pub const A: &str = "0123456789abcdef0123456789abcdef";
pub const B: &str = "fedcba9876543210fedcba9876543210";

/// A session offering `scopes` with no offer, its hello echoing `acked`.
pub fn session(h: &Home, scopes: &[&str], acked: Value) -> Received {
    let mut hello = hello(scopes.iter().map(|s| offered(s, None, &[])).collect());
    hello["acked"] = acked;
    let mut input = frame(HELLO, &hello);
    for _ in scopes {
        input.extend(frame(NEXT, &json!({})));
    }
    input.extend(frame(BYE, &json!({})));
    let r = h.receive(&mut h.command(&[]), input);
    assert_eq!(r.code, 0, "{}", r.error_text());
    r
}

/// An intent id's 64 hex digits: `digit` repeated.
pub fn id(digit: char) -> String {
    digit.to_string().repeat(64)
}

/// Places an acknowledgement of `scope`'s epoch `n` and the intent whose
/// hex digits are `intent`, and its signature.
pub fn place(h: &Home, scope: &str, n: u64, intent: &str, statement: &[u8], sig: &[u8]) {
    let name = format!("{scope}.e{n}.{intent}.json");
    let path = h.control.join("acks").join(name);
    read_only(&path, statement);
    read_only(&path.with_extension("json.sig"), sig);
}

pub fn relayed(statement: &[u8], sig: &[u8]) -> Value {
    json!({"statement": base64(statement), "sig": base64(sig)})
}

pub fn acked(scope: &str, n: &str, intent: &str) -> Value {
    json!({"scope": scope, "epoch": n, "intent": format!("record:{intent}")})
}

/// An acknowledgement is relayed byte for byte, in its own scope's state
/// frame alone, until a hello echoes it; then its id is in its epoch's
/// `.acked` and it is never relayed again. A name of no acknowledgement's
/// form, an epoch not enrolled, a missing or oversized file and a
/// directory in a statement's place are passed over.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_acknowledgement_is_relayed_verbatim_until_echoed_and_never_after() {
    let h = Home::new("rx-acks");
    h.enroll(&[A, B]);
    let (a1, a2) = (
        b"{\"any\": \"bytes home never reads\"}\n",
        b"\x00\xffnot JSON\n",
    );
    place(&h, A, 1, &id('1'), a1, b"sig of 1");
    place(&h, A, 1, &id('2'), a2, b"sig of 2");
    place(&h, B, 1, &id('3'), b"B's\n", b"sig of 3");
    place(&h, A, 2, &id('4'), b"an epoch not enrolled\n", b"sig of 4");
    place(&h, A, 1, &id('5'), &vec![b'x'; 65 << 10], b"sig of 5");
    place(
        &h,
        A,
        1,
        &id('6'),
        b"a signature too large\n",
        &vec![b's'; 9 << 10],
    );
    let acks = h.control.join("acks");
    read_only(&acks.join(format!("{A}.e1.{}.json", id('7'))), b"no sig\n");
    fs::create_dir(acks.join(format!("{A}.e1.{}.json", id('8')))).unwrap();
    read_only(&acks.join(format!("{A}.e1.{}.json.sig", id('8'))), b"s");
    read_only(&acks.join(format!("{A}.e01.{}.json", id('9'))), b"n");
    read_only(&acks.join(format!("{A}.e1.{}.json.sig", id('9'))), b"s");
    read_only(&acks.join("notes.json"), b"n");

    let s = session(&h, &[A], json!([]));
    let frames = s.states();
    assert_eq!(
        frames[0]["acks"],
        json!([relayed(a1, b"sig of 1"), relayed(a2, b"sig of 2")])
    );
    assert_eq!(frames[0]["resume"], Value::Null);
    let file = h.tree.join(format!("{A}.e1.acked"));
    assert!(!file.exists());

    let s = session(&h, &[A, B], json!([acked(A, "1", &id('1'))]));
    let frames = s.states();
    assert_eq!(frames[0]["acks"], json!([relayed(a2, b"sig of 2")]));
    assert_eq!(frames[1]["acks"], json!([relayed(b"B's\n", b"sig of 3")]));
    assert_eq!(fs::read_to_string(&file).unwrap(), format!("{}\n", id('1')));

    let echo = json!([
        acked(A, "1", &id('1')),
        acked(A, "1", &id('2')),
        acked(A, "2", &id('4'))
    ]);
    let s = session(&h, &[A], echo);
    assert_eq!(s.states()[0]["acks"], json!([]));
    let ids = format!("{}\n{}\n", id('1'), id('2'));
    assert_eq!(fs::read_to_string(&file).unwrap(), ids, "each id once");
    assert!(
        !h.tree.join(format!("{A}.e2.acked")).exists(),
        "no epoch not enrolled"
    );
    let s = session(&h, &[A], json!([]));
    assert_eq!(s.states()[0]["acks"], json!([]));
}

/// The organization's resume record goes, verbatim with its signature, in
/// the session's first state frame and no other. §FS-replica.13 item 6
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_resume_record_goes_in_the_first_state_frame_alone() {
    let h = Home::new("rx-resume");
    h.enroll(&[A, B]);
    let path = h.control.join("resume").join("demo.json");
    read_only(&path, b"a resume home never reads\n");
    read_only(&path.with_extension("json.sig"), b"its sig");
    let s = session(&h, &[A, B], json!([]));
    let frames = s.states();
    let resume = relayed(b"a resume home never reads\n", b"its sig");
    assert_eq!(
        (&frames[0]["resume"], &frames[1]["resume"]),
        (&resume, &Value::Null)
    );
}

/// A state frame carries its scope's acknowledgements in the order of
/// their names while it stays within the frame's cap and at most 256 of
/// them; the rest wait for a later session. §FS-replica.4 item 3
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_state_frame_relays_within_its_cap_and_the_rest_wait() {
    let h = Home::new("rx-acks-bounds");
    h.enroll(&[A, B]);
    let big = |i: usize| vec![b'a' + (i % 26) as u8; 60 << 10];
    let hex = |i: usize| format!("{i:064x}");
    for i in 1..=14 {
        place(&h, A, 1, &hex(i), &big(i), b"sig");
    }
    for i in 1..=260 {
        place(&h, B, 1, &hex(i), format!("{i}\n").as_bytes(), b"sig");
    }
    let s = session(&h, &[A, B], json!([]));
    let frames = s.states();
    let first = frames[0]["acks"].as_array().unwrap().clone();
    assert_eq!(first.len(), 12, "twelve of 60 KiB fit in one MiB");
    assert!(canonical(frames[0]).len() <= 1 << 20);
    assert_eq!(
        first[11],
        relayed(&big(12), b"sig"),
        "in the order of their names"
    );
    let b = frames[1]["acks"].as_array().unwrap();
    assert_eq!(b.len(), 256);
    assert_eq!(b[255], relayed(b"256\n", b"sig"));

    let echo: Vec<Value> = (1..=12).map(|i| acked(A, "1", &hex(i))).collect();
    let s = session(&h, &[A], json!(echo));
    let rest = s.states()[0]["acks"].clone();
    assert_eq!(
        rest,
        json!([relayed(&big(13), b"sig"), relayed(&big(14), b"sig")])
    );
}
