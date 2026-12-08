//! The sender's bindings of a relayed control and what an accepted epoch
//! does next, past the cases of `replica_epoch_accept` (§FS-replica.11
//! items 3-4, §FS-replica.9 items 5-6): each binding that fails is a fault
//! that changes nothing, a sticky code included; a rewritten origin is held
//! only to the erasures home received; the off-chain observations go to
//! evidence; a carried id is never sized, served or repaired; a scope with
//! no readable chain judges no control; and a crash before the new state
//! leaves the old epoch in force until the record is relayed again.

use std::fs;

use serde_json::{json, Value};

use crate::common::{append, append_record, canonical, head, object_path, set_head};
use crate::common::{write_record, WORK_A, WORK_B};
use crate::replica_epoch_accept::{causes, control, kept, oid, receipted, relayed, X, Z};
use crate::replica_resume::control_verifier;
use crate::replica_sender::*;

const W: &[u8] = b"TOKEN=SYNTHETIC-BINDING-W\n";

/// An erase-intent's header erasing `bytes`' object.
fn erasing(bytes: &[u8]) -> Value {
    json!({"targets": [oid(bytes)], "reason_code": "owner_request",
           "authority_ref": null, "intent": null})
}

/// `statement` with `key` set to `value`.
fn edited(statement: &[u8], key: &str, value: Value) -> Vec<u8> {
    let mut v: Value = serde_json::from_slice(statement).unwrap();
    v[key] = value;
    canonical(&v)
}

/// One session that answers the scope `verdict` at home's `head` on epoch
/// `epoch`, with no unit sent: the exit.
fn quiet(o: &Origin, verdict: &str, head: Value, epoch: &str) -> i32 {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    let mut st = state(&o.scope, verdict, head);
    st["epoch"] = json!(epoch);
    p.send(STATE, &st);
    p.expect(NEXT);
    p.expect(BYE);
    p.finish().0
}

/// Plays home for one unit of epoch 2 sent from `records`, needing
/// nothing, and receipts its last record at `seq`.
fn unit(p: &mut Peer, o: &Origin, records: &[&String], seq: u64) {
    for r in records {
        assert_eq!(p.record(), o.record_bytes(r));
        p.send(NEED, &json!({"ids": []}));
    }
    p.expect(COMMIT);
    let head = head_of(seq, records.last().unwrap());
    p.send(
        RECEIPT,
        &json!({"scope": o.scope, "epoch": "2", "head": head}),
    );
}

/// §FS-replica.11 item 3 §FS-replica.13 item 6: a rejected id on the chain
/// at or below `corrected`, an epoch past the next, another scope or a
/// null `corrected` changes nothing, moves no `HEAD` and is a fault; and a
/// forged control leaves a sticky code where it was.
#[test]
fn every_binding_that_fails_is_a_fault_and_changes_nothing() {
    let (o, r) = receipted("bindings-fail", true);
    let base = control(&o, 2, head_of(2, &r[1]), head_of(3, &r[2]), &[X]);
    let cases = [
        ("rejected", edited(&base, "rejected", json!([r[0]]))),
        ("epoch 3", edited(&base, "epoch", json!("3"))),
        ("scope", edited(&base, "scope", json!("f".repeat(32)))),
        ("corrected", edited(&base, "corrected", Value::Null)),
    ];
    let tip = head(&o.vault);
    for (case, statement) in cases {
        let before = kept(&o, "state.json");
        let (code, result) = relayed(&o, &statement, "histor-control");
        let got = (code, &result["code"]);
        assert_eq!(got, (1, &json!("epoch_control_invalid")), "{case}");
        assert_eq!(kept(&o, "state.json"), before, "{case}: nothing changed");
        assert_eq!(kept(&o, "epoch.json"), None, "{case}");
        assert_eq!(causes(&o), vec![json!("control")], "{case}");
        fs::remove_file(o.state.join("faults.json")).unwrap();
    }
    assert_eq!(head(&o.vault), tip, "no HEAD moves");
    // Home behind the receipt: the scope's own code, which a fault keeps.
    assert_eq!(quiet(&o, "send", head_of(1, &r[0]), "1"), 1);
    let sticky = json!({"code": "replica_home_regressed"});
    assert_eq!(o.stored()["sticky"], sticky);
    let before = kept(&o, "state.json");
    let (_, result) = relayed(&o, &base, "histor-ack");
    assert_eq!(result["code"], "replica_home_regressed");
    assert_eq!(kept(&o, "state.json"), before, "the sticky code stays");
    assert_eq!(causes(&o), vec![json!("control")]);
}

/// §FS-replica.11 item 3: an origin rewound under its receipt to the
/// corrected head, which names and erases W past it, is held only to the
/// erasures through that head: W, which home never received, is not asked
/// of the carried set, and the control is accepted.
#[test]
fn a_rewritten_origin_is_held_only_to_the_erasures_home_received() {
    let o = Origin::new("bindings-rewound");
    control_verifier(&o);
    let r1 = append(&o.vault, &[WORK_A], Some(X));
    append_record(
        &o.vault,
        "erase-intent",
        &[WORK_A],
        None,
        None,
        &[],
        erasing(X),
    );
    let r3 = append(&o.vault, &[WORK_A], Some(Z));
    assert_eq!(quiet(&o, "noop", head_of(3, &r3), "1"), 0);
    assert_eq!(o.stored()["receipt"], head_of(3, &r3));
    set_head(&o.vault, &r1);
    append(&o.vault, &[WORK_B], Some(W));
    append_record(
        &o.vault,
        "erase-intent",
        &[WORK_B],
        None,
        None,
        &[],
        erasing(W),
    );
    let c = control(&o, 2, head_of(3, &r3), head_of(1, &r1), &[X]);
    let (code, result) = relayed(&o, &c, "histor-control");
    assert_eq!((code, &result["code"]), (1, &json!("epoch_unaccepted")));
    assert_eq!(o.stored()["epoch"], "2");
    assert!(causes(&o).is_empty());
}

/// §FS-replica.11 item 3 §FS-replica.9 item 4: an accepted epoch moves the
/// observation the rewritten chain left to evidence and keeps the rest, so
/// the next run is not `origin_rewritten` again and sends the corrected
/// chain from genesis.
#[test]
fn the_rewritten_observations_go_to_evidence_and_the_next_run_sends() {
    let (o, r) = receipted("bindings-observations", true);
    // A run sees r3, past the receipt, and keeps that observation.
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &refused_state(&o.scope, "home_suspended"));
    p.expect(NEXT);
    p.expect(BYE);
    p.finish();
    let fork = write_record(&o.vault, &r[0], &[WORK_B], None);
    set_head(&o.vault, &fork);
    let c = control(&o, 2, head_of(2, &r[1]), head_of(2, &fork), &[X]);
    assert_eq!(
        relayed(&o, &c, "histor-control").1["code"],
        "epoch_unaccepted"
    );
    let heads = |name: &str| -> Vec<(Value, Value)> {
        let v: Value = serde_json::from_slice(&kept(&o, name).unwrap()).unwrap();
        let items = v.as_array().unwrap().iter();
        items
            .map(|o| (o["seq"].clone(), o["head"].clone()))
            .collect()
    };
    let off = (json!("3"), json!(r[2]));
    assert_eq!(heads("evidence/e1.observations.json"), vec![off.clone()]);
    assert!(!heads("observations.json").contains(&off));
    let mut p = o.stdio(&[]);
    let hello = p.expect(HELLO);
    assert_eq!(hello["scopes"][0]["sticky"], Value::Null);
    let mut st = state(&o.scope, "send", Value::Null);
    st["epoch"] = json!("2");
    p.send(STATE, &st);
    unit(&mut p, &o, &[&r[0]], 1);
    unit(&mut p, &o, &[&fork], 2);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let stored = o.stored();
    assert_eq!(
        (&stored["sticky"], &stored["receipt"]),
        (&Value::Null, &head_of(2, &fork))
    );
}

/// §FS-replica.5 item 4 §FS-replica.9 item 5 §FS-replica.8 item 2: a carried
/// id whose bytes the origin lost is never sized, so its unit commits; a
/// repair page naming it ends the session as a request outside the
/// protocol, on a rewritten scope too, where any other id is `gone`.
#[test]
fn a_carried_id_is_never_sized_served_or_repaired() {
    let (o, r) = receipted("bindings-carried", true);
    let c = control(&o, 2, head_of(2, &r[1]), head_of(3, &r[2]), &[X, Z]);
    relayed(&o, &c, "histor-control");
    fs::remove_file(object_path(&o.vault, &oid(Z))).unwrap();
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    let mut st = state(&o.scope, "send", Value::Null);
    st["epoch"] = json!("2");
    p.send(STATE, &st);
    unit(&mut p, &o, &[&r[0], &r[1]], 2);
    unit(&mut p, &o, &[&r[2]], 3);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0, "Z was never sized");
    for rewritten in [false, true] {
        if rewritten {
            fs::remove_file(o.state.join("faults.json")).unwrap();
            set_head(&o.vault, &write_record(&o.vault, &r[0], &[WORK_B], None));
        }
        let mut p = o.stdio(&[]);
        p.expect(HELLO);
        let mut st = state(&o.scope, "noop", head_of(3, &r[2]));
        st["epoch"] = json!("2");
        st["repair"] = json!(true);
        p.send(STATE, &st);
        p.send(NEED, &json!({"ids": [oid(Z)]}));
        while let Some((kind, _)) = p.next() {
            assert!(kind != OBJECT && kind != DATA, "no byte of Z");
        }
        assert_eq!(p.finish().0, 1);
        assert_eq!(causes(&o), vec![json!("request")], "{rewritten}");
    }
}

/// §FS-replica.11 item 3 §FS-replica.9 item 6: a scope whose chain at the
/// cut cannot be read judges no control, changes nothing and makes no
/// fault; a stored record that does not decode ends the scope `io_failed`
/// and sends nothing.
#[test]
fn a_scope_without_its_chain_or_its_record_judges_nothing() {
    let (o, r) = receipted("bindings-unread", true);
    let tip = head(&o.vault);
    set_head(&o.vault, &format!("record:{}", "e".repeat(64)));
    let before = kept(&o, "state.json");
    let c = control(&o, 2, head_of(2, &r[1]), head_of(3, &r[2]), &[X]);
    relayed(&o, &c, "histor-control");
    assert_eq!(kept(&o, "state.json"), before);
    assert!(causes(&o).is_empty(), "no fault");
    set_head(&o.vault, &tip);
    relayed(&o, &c, "histor-control");
    assert_eq!(o.stored()["epoch"], "2");
    let record = o.state.join("scopes").join(&o.scope).join("epoch.json");
    fs::write(record, b"{}\n").unwrap();
    assert_eq!(quiet(&o, "send", Value::Null, "2"), 1, "no record frame");
    assert_eq!(o.logged()[0]["code"], "io_failed");
}

/// §FS-replica.11 item 3: the new state file is the commit point. A crash
/// before it leaves epoch 1 in force, and the record, relayed again, is
/// accepted, each piece of evidence written once; a crash after epoch 3's
/// record is stored leaves epoch 2's carried set, kept as its evidence, the
/// one a later record is held to.
#[cfg(feature = "failpoints")]
#[test]
fn a_crash_before_the_new_state_keeps_the_old_epoch() {
    const Q: &[u8] = b"TOKEN=SYNTHETIC-BINDING-Q\n";
    let (o, r) = receipted("bindings-crash", true);
    let crash = |statement: &[u8]| {
        let mut cmd = o.unaged(&["--stdio"]);
        cmd.env("HISTOR_FAILPOINT", "send.before_epoch_state");
        let mut p = Peer::spawn(cmd);
        p.expect(HELLO);
        let mut st = refused_state(&o.scope, "epoch_unaccepted");
        st["epoch"] = json!("2");
        st["control"] = crate::replica_resume::relay(statement, "histor-control");
        p.send(STATE, &st);
        p.aborted();
    };
    let (tip, before) = (head(&o.vault), kept(&o, "state.json"));
    let two = control(&o, 2, head_of(2, &r[1]), head_of(3, &r[2]), &[X, Z]);
    crash(&two);
    assert_eq!(kept(&o, "state.json"), before, "epoch 1 stays in force");
    assert_eq!(kept(&o, "epoch.json"), Some(two.clone()));
    let evidence = || ["state", "observations"].map(|f| kept(&o, &format!("evidence/e1.{f}.json")));
    let first = evidence();
    assert_eq!(first[0], before);
    let (_, result) = relayed(&o, &two, "histor-control");
    assert_eq!(
        (&result["code"], &o.stored()["epoch"]),
        (&json!("epoch_unaccepted"), &json!("2"))
    );
    assert_eq!(evidence(), first, "each written once");
    let three = |carried: &[&[u8]]| control(&o, 3, Value::Null, head_of(3, &r[2]), carried);
    crash(&three(&[X, Z, Q]));
    assert_eq!(o.stored()["epoch"], "2");
    assert_eq!(kept(&o, "evidence/e2.epoch.json"), Some(two));
    let (_, result) = relayed(&o, &three(&[X, Z]), "histor-control");
    assert_eq!(
        (&result["code"], &o.stored()["epoch"]),
        (&json!("epoch_unaccepted"), &json!("3"))
    );
    assert!(
        causes(&o).is_empty(),
        "held to epoch 2's set, not the crashed record's"
    );
    assert_eq!(head(&o.vault), tip, "no HEAD moves");
}
