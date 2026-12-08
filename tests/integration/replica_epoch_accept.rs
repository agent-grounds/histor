//! The sender's in-band acceptance of a recovery epoch (§FS-replica.11
//! items 3-4): a relayed control is verified with `control_verifier` and
//! held to every binding; one that fails changes nothing and is an
//! organization fault, one whose verifier never ran checks nothing, and a
//! valid one moves the scope to the new epoch in one durable transition,
//! clearing its sticky code, so the next run sends from genesis and never
//! sends a carried id (§FS-replica.9 items 5-6).

use std::fs;

use serde_json::{json, Value};

use crate::common::{append, append_record, canonical, set_head, sha256, write_record};
use crate::common::{WORK_A, WORK_B};
use crate::replica_resume::{control_verifier, relay};
use crate::replica_sender::*;

pub const X: &[u8] = b"TOKEN=SYNTHETIC-ACCEPT-X\n";
pub const Z: &[u8] = b"TOKEN=SYNTHETIC-ACCEPT-Z\n";

pub fn oid(bytes: &[u8]) -> String {
    format!("object:{}", sha256(bytes))
}

/// An origin holding X at 1, an intent erasing X at 2, receipted there by
/// a scripted home's lost receipt, and Z at 3: its records.
pub fn receipted(tag: &str, verified: bool) -> (Origin, Vec<String>) {
    let o = Origin::new(tag);
    if verified {
        control_verifier(&o);
    }
    let r1 = append(&o.vault, &[WORK_A], Some(X));
    let header = json!({"targets": [oid(X)], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    let r2 = append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header);
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "noop", head_of(2, &r2)));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(o.stored()["receipt"], head_of(2, &r2));
    let r3 = append(&o.vault, &[WORK_A], Some(Z));
    (o, vec![r1, r2, r3])
}

/// Epoch `n`'s control of `o`, receipted at `receipted`, corrected to
/// `corrected` and carrying `carried`.
pub fn control(
    o: &Origin,
    n: u64,
    receipted: Value,
    corrected: Value,
    carried: &[&[u8]],
) -> Vec<u8> {
    let mut carried: Vec<String> = carried.iter().map(|b| oid(b)).collect();
    carried.sort();
    canonical(&json!({
        "schema": "histor.epoch.v1", "scope": o.scope, "old_epoch": (n - 1).to_string(),
        "old_head": receipted, "receipted": receipted, "corrected": corrected,
        "epoch": n.to_string(), "endpoint": format!("demo-m1.e{n}"), "rejected": [],
        "carried": carried,
    }))
}

/// One session whose state frame refuses the scope `epoch_unaccepted`,
/// relaying `statement` signed under `namespace`: the exit and the result.
pub fn relayed(o: &Origin, statement: &[u8], namespace: &str) -> (i32, Value) {
    let mut p = Peer::spawn(o.unaged(&["--stdio"]));
    p.expect(HELLO);
    let mut st = refused_state(&o.scope, "epoch_unaccepted");
    st["epoch"] = json!("2");
    st["control"] = relay(statement, namespace);
    p.send(STATE, &st);
    p.expect(NEXT);
    p.expect(BYE);
    let code = p.finish().0;
    (code, o.logged().remove(0))
}

/// The bytes of a file of the scope's state directory, if any.
pub fn kept(o: &Origin, name: &str) -> Option<Vec<u8>> {
    fs::read(o.state.join("scopes").join(&o.scope).join(name)).ok()
}

/// The causes `faults.json` holds.
pub fn causes(o: &Origin) -> Vec<Value> {
    let Ok(bytes) = fs::read(o.state.join("faults.json")) else {
        return Vec::new();
    };
    let entries: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    entries.iter().map(|e| e["cause"].clone()).collect()
}

/// §FS-replica.11 item 3 §FS-replica.13 item 6: a forged signature, another
/// receipted head, a carried set missing X, which the sender's receipted
/// range erased, a corrected head off its chain, or an epoch that is not
/// the next changes nothing and is a fault of the organization.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_control_that_fails_a_check_changes_nothing_and_is_a_fault() {
    let (o, r) = receipted("accept-fails", true);
    let at = |s: u64| head_of(s, &r[s as usize - 1]);
    let elsewhere = head_of(3, &format!("record:{}", "e".repeat(64)));
    let cases = [
        ("forged", control(&o, 2, at(2), at(3), &[X]), "histor-ack"),
        (
            "receipt",
            control(&o, 2, at(1), at(3), &[X]),
            "histor-control",
        ),
        (
            "missing X",
            control(&o, 2, at(2), at(3), &[Z]),
            "histor-control",
        ),
        (
            "off the chain",
            control(&o, 2, at(2), elsewhere, &[X]),
            "histor-control",
        ),
        (
            "not the next",
            control(&o, 3, at(2), at(3), &[X]),
            "histor-control",
        ),
    ];
    for (case, statement, namespace) in cases {
        let before = kept(&o, "state.json");
        let (code, result) = relayed(&o, &statement, namespace);
        assert_eq!(code, 1, "{case}");
        assert_eq!(result["code"], "epoch_control_invalid", "{case}");
        assert_eq!(kept(&o, "state.json"), before, "{case}: nothing changed");
        assert_eq!(kept(&o, "epoch.json"), None, "{case}");
        assert_eq!(causes(&o), vec![json!("control")], "{case}");
        fs::remove_file(o.state.join("faults.json")).unwrap();
    }
}

/// §FS-replica.11 item 3: a `control_verifier` that never runs checks
/// nothing: the record is not accepted, nothing changes, and no fault is
/// recorded.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_control_whose_verifier_never_runs_is_not_accepted() {
    let (o, r) = receipted("accept-not-run", false);
    let before = kept(&o, "state.json");
    let statement = control(&o, 2, head_of(2, &r[1]), head_of(3, &r[2]), &[X]);
    let (code, result) = relayed(&o, &statement, "histor-control");
    assert_eq!((code, &result["code"]), (1, &json!("epoch_unaccepted")));
    assert_eq!(kept(&o, "state.json"), before);
    assert!(causes(&o).is_empty());
}

/// §FS-replica.11 items 3-4 §FS-replica.9 items 5-6: a valid control
/// clears `replica_home_regressed`, keeps epoch 1's state and the record
/// as evidence, and ends the scope `epoch_unaccepted` on epoch 2 with no
/// receipt; the next run offers epoch 2 and sends from genesis, and a home
/// that asks for Z, which the control carries, is refused.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_valid_control_clears_the_sticky_code_and_the_next_run_sends_from_genesis() {
    let (o, r) = receipted("accept-valid", true);
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", head_of(1, &r[0])));
    p.expect(NEXT);
    p.expect(BYE);
    p.finish();
    assert_eq!(
        o.stored()["sticky"],
        json!({"code": "replica_home_regressed"})
    );
    let before = kept(&o, "state.json").unwrap();
    let statement = control(&o, 2, head_of(2, &r[1]), head_of(3, &r[2]), &[X, Z]);
    let (code, result) = relayed(&o, &statement, "histor-control");
    assert_eq!(code, 1);
    let got = (&result["code"], &result["epoch"], &result["receipt"]);
    assert_eq!(got, (&json!("epoch_unaccepted"), &json!("2"), &Value::Null));
    let stored = o.stored();
    assert_eq!(
        (&stored["epoch"], &stored["receipt"]),
        (&json!("2"), &Value::Null)
    );
    assert_eq!(stored["sticky"], Value::Null);
    assert_eq!(kept(&o, "epoch.json"), Some(statement));
    assert_eq!(kept(&o, "evidence/e1.state.json"), Some(before));
    assert!(kept(&o, "evidence/e1.observations.json").is_some());
    assert!(causes(&o).is_empty());

    let mut p = o.stdio(&[]);
    let hello = p.expect(HELLO);
    assert_eq!(hello["scopes"][0]["epoch"], "2");
    assert_eq!(hello["scopes"][0]["sticky"], Value::Null);
    let mut st = state(&o.scope, "send", Value::Null);
    st["epoch"] = json!("2");
    p.send(STATE, &st);
    assert_eq!(p.record(), o.record_bytes(&r[0]), "from genesis");
    p.send(NEED, &json!({"ids": []}));
    assert_eq!(p.record(), o.record_bytes(&r[1]));
    p.send(NEED, &json!({"ids": []}));
    // The intent erasing X joins the unit of the record naming it. §FS-replica.5 item 1
    p.expect(COMMIT);
    let receipt = json!({"scope": o.scope, "epoch": "2", "head": head_of(2, &r[1])});
    p.send(RECEIPT, &receipt);
    assert_eq!(p.record(), o.record_bytes(&r[2]));
    p.send(NEED, &json!({"ids": [oid(Z)]}));
    assert!(p.next().is_none(), "no byte of Z");
    assert_eq!(p.finish().0, 1);
    let result = o.logged().remove(0);
    assert_eq!(
        (&result["code"], &result["detail"]),
        (&json!("replica_refused"), &json!("protocol_violation"))
    );
    assert_eq!(causes(&o), vec![json!("request")]);
}

/// §FS-replica.11 items 3-4: a valid control also clears
/// `origin_rewritten`, its corrected head on the rewritten chain.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_valid_control_clears_origin_rewritten() {
    let (o, r) = receipted("accept-rewritten", true);
    let fork = write_record(&o.vault, &r[0], &[WORK_B], None);
    set_head(&o.vault, &fork);
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "noop", head_of(2, &r[1])));
    p.expect(NEXT);
    p.expect(BYE);
    p.finish();
    assert_eq!(o.stored()["sticky"], json!({"code": "origin_rewritten"}));
    let statement = control(&o, 2, head_of(2, &r[1]), head_of(2, &fork), &[X]);
    let (_, result) = relayed(&o, &statement, "histor-control");
    assert_eq!(result["code"], "epoch_unaccepted");
    assert_eq!(
        (&o.stored()["epoch"], &o.stored()["sticky"]),
        (&json!("2"), &Value::Null)
    );
}

/// §FS-replica.11 item 3 §FS-replica.9 item 6: a later control whose
/// carried set drops an id the accepted one carries is a fault and changes
/// nothing; one that keeps it is accepted, and the record epoch 2 was
/// accepted with is kept as its evidence.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_shrinking_carried_set_is_refused() {
    let (o, r) = receipted("accept-shrink", true);
    let two = control(&o, 2, head_of(2, &r[1]), head_of(3, &r[2]), &[X, Z]);
    relayed(&o, &two, "histor-control");
    assert_eq!(o.stored()["epoch"], "2");
    let three = |carried: &[&[u8]]| control(&o, 3, Value::Null, head_of(3, &r[2]), carried);
    let (_, result) = relayed(&o, &three(&[X]), "histor-control");
    assert_eq!(result["code"], "epoch_control_invalid");
    assert_eq!(
        (o.stored()["epoch"].clone(), causes(&o)),
        (json!("2"), vec![json!("control")])
    );
    fs::remove_file(o.state.join("faults.json")).unwrap();
    let (_, result) = relayed(&o, &three(&[X, Z]), "histor-control");
    assert_eq!(
        (&result["code"], &o.stored()["epoch"]),
        (&json!("epoch_unaccepted"), &json!("3"))
    );
    assert_eq!(kept(&o, "evidence/e2.epoch.json"), Some(two));
}

/// §FS-replica.11 item 3: a refused record leaves nothing but its fault, so
/// the corrected record of the same epoch that takes its place is judged
/// afresh and accepted once the fault is cleared; and a record the sender
/// accepted is never replaced, since another record of that epoch, relayed
/// once the sender is on it, fails `old_epoch`, a fault that changes
/// nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_corrected_record_is_judged_afresh_and_an_accepted_one_never_replaced() {
    let (o, r) = receipted("accept-replaced", true);
    let (at, tip) = (head_of(2, &r[1]), head_of(3, &r[2]));
    let refused = control(&o, 2, head_of(1, &r[0]), tip.clone(), &[X]);
    let (_, result) = relayed(&o, &refused, "histor-control");
    assert_eq!(result["code"], "epoch_control_invalid");
    fs::remove_file(o.state.join("faults.json")).unwrap();
    let two = control(&o, 2, at.clone(), tip.clone(), &[X]);
    let (_, result) = relayed(&o, &two, "histor-control");
    assert_eq!(result["code"], "epoch_unaccepted");
    let before = kept(&o, "state.json");
    let (code, result) = relayed(&o, &control(&o, 2, at, tip, &[X, Z]), "histor-control");
    assert_eq!(
        (code, &result["code"]),
        (1, &json!("epoch_control_invalid"))
    );
    assert_eq!(kept(&o, "state.json"), before);
    assert_eq!(kept(&o, "epoch.json"), Some(two));
    assert_eq!(causes(&o), vec![json!("control")]);
}
