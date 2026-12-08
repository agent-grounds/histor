//! What home's relay passes over and what bounds it (§FS-replica.10 item 5):
//! a frozen epoch's acknowledgements, none beside a control, an `.acked` at
//! its cap, the session's 1024 reads shared in the hello's order, and a
//! statement or signature the file guard refuses. Only a `failpoints` build
//! reads the self-owned enrollment and control files a test can write.
#![cfg(feature = "failpoints")]

use std::fs;

use serde_json::{json, Value};

use crate::common::sha256;
use crate::replica_peer::verifier;
use crate::replica_peer::{accepted, epoch_control, hello, json as frame, offered, read_only};
use crate::replica_peer::{Home, Received, BYE, HELLO, NEXT};
use crate::replica_relay::{acked, id, place, relayed, session, A};

/// A session offering each `(scope, epoch)` with no offer, its hello
/// echoing `acked`.
fn session_at(h: &Home, scopes: &[(&str, &str)], acked: Value) -> Received {
    let entries = scopes.iter().map(|(s, n)| {
        let mut o = offered(s, None, &[]);
        (o["epoch"], o["control"]) = (json!(n), accepted(h, s, n));
        o
    });
    let mut hello = hello(entries.collect());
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

/// A frozen epoch's acknowledgement is relayed in its scope's state frame
/// and its echo appended to that epoch's `.acked` (D-6); a state frame that
/// carries a control carries none beside it, and the acknowledgement waits.
/// §FS-replica.4 item 3
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_frozen_epochs_acknowledgement_is_relayed_but_never_beside_a_control() {
    let h = Home::new("rx-acks-frozen");
    let text = h.enrollment_text(&[A], &verifier());
    let text = text.replace("epoch = 1\nfrozen = []", "epoch = 2\nfrozen = [1]");
    read_only(&h.enrollment, text.as_bytes());
    // Epoch 1's control too: the live one's carried set is held to it
    // while epoch 2 holds no record. §FS-replica.11 item 2
    for n in [1, 2] {
        let control = h.control.join("epochs").join(format!("{A}.e{n}.json"));
        read_only(&control, &epoch_control(A, n));
        let sig = sha256(&epoch_control(A, n));
        read_only(&control.with_extension("json.sig"), sig.as_bytes());
    }
    place(&h, A, 1, &id('1'), b"frozen\n", b"sig");

    let s = session_at(&h, &[(A, "1")], json!([]));
    let st = s.states()[0].clone();
    assert_eq!(st["code"], "epoch_unaccepted");
    assert!(st["control"].is_object());
    assert_eq!(st["acks"], json!([]), "none beside a control");

    let s = session_at(&h, &[(A, "2")], json!([]));
    assert_eq!(s.states()[0]["acks"], json!([relayed(b"frozen\n", b"sig")]));
    let s = session_at(&h, &[(A, "2")], json!([acked(A, "1", &id('1'))]));
    assert_eq!(s.states()[0]["acks"], json!([]));
    let file = h.tree.join(format!("{A}.e1.acked"));
    assert_eq!(fs::read_to_string(file).unwrap(), format!("{}\n", id('1')));
}

/// An echoed id whose line would take its `.acked` past a ledger file's
/// cap is not written, as many as fit going in one at a time, and the
/// acknowledgement of the one left out is relayed again.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_acked_line_past_its_cap_is_not_written_and_its_acknowledgement_is_relayed() {
    let h = Home::new("rx-acks-cap");
    h.enroll(&[A]);
    let file = h.tree.join(format!("{A}.e1.acked"));
    // 16130 lines of 65 bytes leave 126 of the 1 MiB cap: one more line fits.
    let lines: String = (0..16130).map(|i| format!("{i:064x}\n")).collect();
    fs::write(&file, &lines).unwrap();
    place(&h, A, 1, &id('a'), b"first\n", b"sig");
    place(&h, A, 1, &id('b'), b"second\n", b"sig");
    let echo = json!([acked(A, "1", &id('a')), acked(A, "1", &id('b'))]);
    let s = session(&h, &[A], echo);
    assert_eq!(s.states()[0]["acks"], json!([relayed(b"second\n", b"sig")]));
    let after = fs::read_to_string(&file).unwrap();
    assert_eq!(after, format!("{lines}{}\n", id('a')), "as many as fit");
}

/// A session reads at most 1024 acknowledgements, filling the state frames
/// in the hello's order, each scope's in the order of their names: the
/// scope offered last gets none this session, whatever its id.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_session_reads_1024_acknowledgements_in_the_hellos_order() {
    let h = Home::new("rx-acks-session");
    let scopes: Vec<String> = (1..=5).map(|i| format!("{i:032x}")).collect();
    let ids: Vec<&str> = scopes.iter().map(String::as_str).collect();
    h.enroll(&ids);
    for s in &ids {
        for i in 1..=256 {
            place(
                &h,
                s,
                1,
                &format!("{i:064x}"),
                format!("{i}\n").as_bytes(),
                b"s",
            );
        }
    }
    let offered: Vec<(&str, &str)> = ids.iter().rev().map(|s| (*s, "1")).collect();
    let s = session_at(&h, &offered, json!([]));
    let counts: Vec<usize> = s
        .states()
        .iter()
        .map(|f| f["acks"].as_array().unwrap().len())
        .collect();
    assert_eq!(counts, [256, 256, 256, 256, 0]);
    assert_eq!(s.states()[0]["scope"], json!(ids[4]));
    assert_eq!(s.states()[0]["acks"][0], relayed(b"1\n", b"s"));
}

/// A statement or a signature the file guard refuses, a symlink or a file
/// its owner may write, is passed over: home relays only what it may read
/// as the control mount's. §FS-replica.3 item 6
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_acknowledgement_the_guard_refuses_is_not_relayed() {
    let h = Home::new("rx-acks-guard");
    h.enroll(&[A]);
    let elsewhere = h.env.dir.join("elsewhere.json");
    read_only(&elsewhere, b"bytes of another file\n");
    let acks = h.control.join("acks");
    fs::create_dir_all(&acks).unwrap();
    let linked = acks.join(format!("{A}.e1.{}.json", id('c')));
    std::os::unix::fs::symlink(&elsewhere, &linked).unwrap();
    read_only(&linked.with_extension("json.sig"), b"sig");
    place(&h, A, 1, &id('d'), b"writable sig\n", b"sig");
    let sig = acks.join(format!("{A}.e1.{}.json.sig", id('d')));
    fs::remove_file(&sig).unwrap();
    fs::write(&sig, b"sig").unwrap();
    place(&h, A, 1, &id('e'), b"kept\n", b"sig");
    let s = session(&h, &[A], json!([]));
    assert_eq!(s.states()[0]["acks"], json!([relayed(b"kept\n", b"sig")]));
}
