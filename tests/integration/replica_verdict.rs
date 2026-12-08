//! Each offered scope's state frame from `histor replica receive`: its
//! kinds, its epoch control and home's chain against its offer. Only a
//! `failpoints` build reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common::{append, head, sha256, WORK_A};
use crate::replica_peer::{
    epoch_control, offered, read_only, script, session, tree_hash, verifier, Home, Received,
};

const A: &str = "0123456789abcdef0123456789abcdef";
const B: &str = "fedcba9876543210fedcba9876543210";

/// §FS-replica.4 items 3 and 6: a kind home does not know refuses its
/// scope early; the next scope goes on, and the session ends at `bye`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_unknown_kind_refuses_one_scope_while_a_second_proceeds() {
    let h = Home::new("rx-kind");
    h.enroll(&[A, B]);
    // `--offline` is the one global option receive takes.
    let r = h.receive(
        &mut h.command(&["--offline"]),
        session(vec![
            offered(A, None, &["capture", "zz-later"]),
            offered(B, None, &["capture"]),
        ]),
    );
    assert_eq!(r.code, 0, "{}", r.error_text());
    let s = r.states();
    assert_eq!(
        (s[0]["verdict"].as_str(), s[0]["code"].as_str()),
        (Some("refused"), Some("protocol_unsupported"))
    );
    assert_eq!(
        (s[1]["verdict"].as_str(), &s[1]["code"]),
        (Some("noop"), &Value::Null)
    );
    assert!(r.stderr.is_empty());
}

/// §FS-replica.4 item 3 §FS-replica.7 item 2: behind, diverged at an
/// equal `seq` and diverged by home's longer fork, each judged from the
/// live epoch's vault opened read-only, so the vault is byte for byte as
/// it was; only the ledger beside it gains one `offered` line a session.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn behind_and_diverged_leave_the_tree_unchanged() {
    let h = Home::new("rx-verdict");
    let (scope, vault) = h.epoch("work");
    let (r1, r2) = (
        append(&vault, &[WORK_A], None),
        append(&vault, &[WORK_A], None),
    );
    assert_eq!(head(&vault), r2);
    h.enroll(&[&scope]);
    let before = tree_hash(&vault);
    let other = format!("record:{}", "9".repeat(64));
    for (offer, verdict, fork) in [
        (None, "behind", Value::Null),
        (Some((1, r1.as_str())), "behind", Value::Null),
        (Some((2, other.as_str())), "diverged", json!("2")),
        (Some((1, other.as_str())), "diverged", json!("1")),
        (Some((2, r2.as_str())), "noop", Value::Null),
        (Some((3, other.as_str())), "send", Value::Null),
    ] {
        let r = h.receive(
            &mut h.command(&[]),
            session(vec![offered(&scope, offer, &["capture"])]),
        );
        let s = r.states()[0].clone();
        assert_eq!(
            (r.code, s["verdict"].as_str(), &s["fork_seq"]),
            (0, Some(verdict), &fork),
            "{offer:?}"
        );
        assert_eq!(s["head"], json!({"seq": "2", "head": r2}));
    }
    assert_eq!(tree_hash(&vault), before);
    let ledgers: Vec<_> = fs::read_dir(&h.tree)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".ledger."))
        .collect();
    assert_eq!(ledgers.len(), 1, "{ledgers:?}");
    let lines = fs::read_to_string(h.tree.join(&ledgers[0])).unwrap();
    assert_eq!(
        lines.lines().filter(|l| l.contains("\"offered\"")).count(),
        6
    );
}

/// §FS-replica.11 item 2: a missing control, a tampered one, one that
/// names another epoch or scope, and a verifier whose bytes are not its
/// pin each refuse the scope `epoch_control_invalid`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_epoch_control_that_does_not_verify_is_invalid() {
    let h = Home::new("rx-control");
    let (c, d, e, f) = (
        "c".repeat(32),
        "d".repeat(32),
        "e".repeat(32),
        "f".repeat(32),
    );
    h.enroll(&[A, B, &c, &d, &e]);
    fs::remove_file(h.control.join(format!("epochs/{A}.e1.json"))).unwrap();
    let tampered = h.control.join(format!("epochs/{B}.e1.json"));
    let sig = fs::read(tampered.with_extension("json.sig")).unwrap();
    let other = String::from_utf8(epoch_control(B, 1))
        .unwrap()
        .replace("demo-m1", "demo-m2");
    h.control(B, other.as_bytes());
    read_only(&tampered.with_extension("json.sig"), &sig);
    h.control(&c, &epoch_control(&c, 2));
    h.control(&d, &epoch_control(&f, 1));
    let scopes = [A, B, &c, &d, &e];
    let offers = || session(scopes.iter().map(|s| offered(s, None, &[])).collect());
    let codes =
        |r: &Received| -> Vec<Value> { r.states().iter().map(|s| s["code"].clone()).collect() };
    let r = h.receive(&mut h.command(&[]), offers());
    let invalid = json!("epoch_control_invalid");
    assert_eq!(
        codes(&r),
        vec![
            invalid.clone(),
            invalid.clone(),
            invalid.clone(),
            invalid.clone(),
            Value::Null
        ]
    );
    let (program, _) = verifier()
        .rsplit_once("@sha256:")
        .map(|(p, d)| (p.to_string(), d.to_string()))
        .unwrap();
    let wrong = format!("{program}@sha256:{}", "0".repeat(64));
    read_only(&h.enrollment, h.enrollment_text(&scopes, &wrong).as_bytes());
    let r = h.receive(&mut h.command(&[]), offers());
    assert_eq!(codes(&r), vec![invalid; 5]);
}

/// §FS-replica.11 item 2: a control whose record, signature or both change
/// while its verifier runs is invalid and relayed to no one, whichever
/// epoch the hello offers: home judges only bytes it read the same before
/// and after the verifier. What is moved in is itself a valid control, so a
/// home that read it once, after the verifier, would take it: `noop` on
/// epoch 1, and on epoch 2 `epoch_unaccepted` relaying it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_control_that_changes_while_it_is_verified_is_invalid() {
    let h = Home::new("rx-swap");
    let record = h.control.join(format!("epochs/{A}.e1.json"));
    let sig = record.with_extension("json.sig");
    let staged = |p: &Path| PathBuf::from(format!("{}.next", p.display()));
    let swapped = String::from_utf8(epoch_control(A, 1))
        .unwrap()
        .replace("demo-m1", "demo-m2");
    let swapped_sig = sha256(swapped.as_bytes());
    let to_record = "mv -f \"$1.next\" \"$1\"";
    let to_sig = "mv -f \"$1.sig.next\" \"$1.sig\"";
    for (moves, changed) in [
        (to_record.to_string(), (true, false)),
        (to_sig.to_string(), (false, true)),
        (format!("{to_record} && {to_sig}"), (true, true)),
    ] {
        let swap = script(&format!("#!/bin/sh\n{moves}\n"));
        read_only(&h.enrollment, h.enrollment_text(&[A], &swap).as_bytes());
        for epoch in ["1", "2"] {
            h.control(A, &epoch_control(A, 1));
            let before = (fs::read(&record).unwrap(), fs::read(&sig).unwrap());
            read_only(&staged(&record), swapped.as_bytes());
            read_only(&staged(&sig), swapped_sig.as_bytes());
            let mut o = offered(A, None, &[]);
            o["epoch"] = json!(epoch);
            let r = h.receive(&mut h.command(&[]), session(vec![o]));
            let after = (
                match changed.0 {
                    true => swapped.clone().into_bytes(),
                    false => before.0,
                },
                match changed.1 {
                    true => swapped_sig.clone().into_bytes(),
                    false => before.1,
                },
            );
            let now = (fs::read(&record).unwrap(), fs::read(&sig).unwrap());
            assert_eq!(now, after, "the verifier ran: {moves}");
            let s = r.states()[0].clone();
            assert_eq!(
                (s["verdict"].as_str(), s["code"].as_str(), &s["control"]),
                (Some("refused"), Some("epoch_control_invalid"), &Value::Null),
                "epoch {epoch}: {moves}"
            );
            let _ = fs::remove_file(staged(&record));
            let _ = fs::remove_file(staged(&sig));
        }
    }
}

/// §FS-replica.3 item 1: two scope ids sharing their first 8 hex digits
/// name distinct epoch vaults and controls.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn ids_sharing_an_8_hex_prefix_get_distinct_paths() {
    let h = Home::new("rx-prefix");
    let (scope, vault) = h.epoch("work");
    let rest = if scope[8..] == "0".repeat(24) {
        "1"
    } else {
        "0"
    };
    let twin = format!("{}{}", &scope[..8], rest.repeat(24));
    append(&vault, &[WORK_A], None);
    h.enroll(&[&scope, &twin]);
    let r = h.receive(
        &mut h.command(&[]),
        session(vec![offered(&scope, None, &[]), offered(&twin, None, &[])]),
    );
    let s = r.states();
    assert_eq!(
        (s[0]["verdict"].as_str(), s[1]["verdict"].as_str()),
        (Some("behind"), Some("noop"))
    );
    assert_eq!(
        (&s[0]["head"]["seq"], &s[1]["head"]),
        (&json!("1"), &Value::Null)
    );
}
