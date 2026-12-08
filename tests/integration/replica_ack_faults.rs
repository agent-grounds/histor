//! How a forged acknowledgement holds the run that finds it
//! (§FS-replica.13 item 6, §FS-replica.10 item 6), against a scripted
//! home: the fault is recorded before any scope's unit, every scope then
//! ends `refused` with its code but one whose own code is sticky, and a
//! fault that cannot be recorded ends the scopes `io_failed`, the one it was
//! found on whatever ended it.

use std::fs;

use serde_json::{json, Value};

use crate::common::{append, canonical};
use crate::replica_acks::{ack, captured, digest, intent, read_scope, relayed, relaying, verifier};
use crate::replica_acks::{keyed, verify_with};
use crate::replica_sender::*;

/// An origin of two scopes, `work` with an erase-intent and `other` with
/// one capture, both verified with the synthetic verifier: the origin, the
/// two scope ids, the intent, `other`'s head and a forged acknowledgement.
fn two(tag: &str) -> (Origin, String, String, String, String, Value) {
    let o = Origin::new(tag);
    let x = captured(&o, b"TOKEN=SYNTHETIC-FAULT-X\n");
    let a = intent(&o, &[&x]);
    let other = o.env.init("other");
    let t1 = append(&other, &[crate::common::WORK_A], Some(b"other's\n"));
    let (s, t) = (o.scope.clone(), read_scope(&other));
    o.configure(&[("work", &s, &o.vault), ("other", &t, &other)], "");
    verify_with(&o, &verifier());
    let good = canonical(&ack(&s, "1", &a, &digest(&[&x]), "live_removed"));
    let forged = relayed(&good, "0".repeat(64).as_bytes());
    (o, s, t, a, t1, forged)
}

/// Answers each scope of the hello with `frame` of its id, then reads one
/// `next` per scope and `bye`: no unit frame comes between them. The
/// exit, the results and the scopes in the order the hello offered them.
fn answer(o: &Origin, frame: impl Fn(&str) -> Value) -> (i32, Vec<Value>, Vec<String>) {
    let mut p = o.stdio(&[]);
    let hello = p.expect(HELLO);
    let offered: Vec<String> = hello["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["scope"].as_str().unwrap().to_string())
        .collect();
    for id in &offered {
        p.send(STATE, &frame(id));
    }
    for _ in &offered {
        p.expect(NEXT);
    }
    p.expect(BYE);
    (p.finish().0, o.logged(), offered)
}

fn ended(results: &[Value], scope: &str) -> (Value, Value, Value) {
    let r = results.iter().find(|r| r["scope"] == json!(scope)).unwrap();
    (r["status"].clone(), r["code"].clone(), r["detail"].clone())
}

fn refused() -> (Value, Value, Value) {
    (json!("refused"), json!("replica_refused"), Value::Null)
}

/// The fault is recorded, and the run held, before any scope's unit,
/// whichever scope the hello offers first: a scope whose verdict is `send`
/// gets `next` with no unit, and its receipt does not move, offered after
/// the scope the fault is found on or before it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_forged_acknowledgement_holds_every_unit_of_its_run() {
    for sending_first in [false, true] {
        let (o, s, t, a, _, forged) = two(&format!("acks-before-units-{sending_first}"));
        if sending_first {
            // The rotation offers `other` first. §FS-replica.9 item 6
            fs::create_dir_all(&o.state).unwrap();
            fs::write(o.state.join("rotation"), format!("{t}\n")).unwrap();
        }
        let (exit, results, offered) = answer(&o, |id| match id == s {
            true => relaying(&s, "noop", head_of(2, &a), vec![forged.clone()]),
            false => state(&t, "send", Value::Null),
        });
        let order = match sending_first {
            true => [t.clone(), s.clone()],
            false => [s.clone(), t.clone()],
        };
        assert_eq!(offered, order, "the order the hello offers");
        assert_eq!(exit, 1);
        assert_eq!(ended(&results, &t), refused(), "held by the organization");
        assert_eq!(ended(&results, &s), refused());
        let t_state = o.state.join("scopes").join(&t).join("state.json");
        assert!(!t_state.exists(), "no receipt was stored for it");
        assert!(o.state.join("faults.json").exists());
    }
}

/// The scope the fault was found on ends `refused` with the fault's code
/// whatever its judgement; only a scope whose own code is sticky,
/// `regressed` here, keeps it, in this run and the runs after it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_fault_ends_every_scope_refused_but_one_whose_own_code_sticks() {
    let (o, s, t, a, t1, forged) = two("acks-own-code");
    let (exit, _, _) = answer(&o, |id| match id == s {
        true => state(&s, "noop", head_of(2, &a)),
        false => state(&t, "noop", head_of(1, &t1)),
    });
    assert_eq!(exit, 0, "both receipts are taken up");

    let (exit, results, _) = answer(&o, |id| match id == s {
        true => {
            let mut v = relaying(&s, "diverged", head_of(2, &a), vec![forged.clone()]);
            v["fork_seq"] = json!("2");
            v
        }
        false => state(&t, "noop", Value::Null),
    });
    assert_eq!(exit, 1);
    assert_eq!(ended(&results, &s), refused(), "not replica_diverged");
    let regressed = (
        json!("regressed"),
        json!("replica_home_regressed"),
        Value::Null,
    );
    assert_eq!(ended(&results, &t), regressed);

    let (_, results, _) = answer(&o, |id| match id == s {
        true => relaying(&s, "noop", head_of(2, &a), vec![forged.clone()]),
        false => refused_state(&t, "home_suspended"),
    });
    assert_eq!(ended(&results, &t), regressed, "its own code sticks");
}

/// A scope home refused ends `refused` with the fault's code, not home's.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_fault_ends_a_scope_home_refused_with_its_code() {
    let (o, s, t, a, t1, forged) = two("acks-home-refused");
    let (exit, _, _) = answer(&o, |id| match id == s {
        true => state(&s, "noop", head_of(2, &a)),
        false => state(&t, "noop", head_of(1, &t1)),
    });
    assert_eq!(exit, 0, "both receipts are taken up");

    let (_, results, _) = answer(&o, |id| match id == s {
        true => relaying(&s, "noop", head_of(2, &a), vec![forged.clone()]),
        false => refused_state(&t, "home_suspended"),
    });
    assert_eq!(ended(&results, &t), refused(), "not home_suspended");
}

/// A fault the sender cannot record ends `io_failed` every scope the run
/// has not ended otherwise, and nothing is recorded.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_fault_that_cannot_be_recorded_ends_the_run_io_failed() {
    let (o, s, t, a, t1, forged) = two("acks-unrecorded");
    // A directory where the fault's temporary file goes: no fault is read,
    // and none can be written.
    fs::create_dir_all(o.state.join("faults.json.tmp")).unwrap();
    let (exit, results, _) = answer(&o, |id| match id == s {
        true => relaying(&s, "noop", head_of(2, &a), vec![forged.clone()]),
        false => state(&t, "noop", head_of(1, &t1)),
    });
    assert_eq!(exit, 1);
    let failed = (json!("failed"), json!("io_failed"), Value::Null);
    assert_eq!(
        (ended(&results, &s), ended(&results, &t)),
        (failed.clone(), failed)
    );
    assert!(
        !o.state.join("faults.json").exists(),
        "nothing was recorded"
    );
    assert_eq!(o.stored()["rejected"], json!([keyed(&a, "signature")]));
}

/// §FS-replica.13 item 6: a fault that cannot be recorded ends the scope it
/// was found on `io_failed` whatever ended it, so the run says the fault
/// went unrecorded: a forged control on a scope home refused
/// `epoch_unaccepted`, beside a scope home refused with no fault found on
/// it, which keeps home's code; and a forged acknowledgement on a scope
/// whose own code is `replica_home_regressed`, that code stored first.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_unrecorded_fault_ends_the_scope_it_was_found_on_io_failed() {
    let (o, s, t, a, t1, forged) = two("unrecorded-on-its-scope");
    crate::replica_resume::control_verifier(&o);
    let (exit, _, _) = answer(&o, |id| match id == s {
        true => state(&s, "noop", head_of(2, &a)),
        false => state(&t, "noop", head_of(1, &t1)),
    });
    assert_eq!(exit, 0, "both receipts are taken up");
    fs::create_dir_all(o.state.join("faults.json.tmp")).unwrap();
    let at = head_of(1, &t1);
    let record = canonical(&json!({
        "schema": "histor.epoch.v1", "scope": t, "old_epoch": "1", "old_head": at,
        "receipted": at, "corrected": at, "epoch": "2", "endpoint": "demo-m1.e2",
        "rejected": [], "carried": [],
    }));
    let (exit, results, _) = answer(&o, |id| match id == s {
        true => refused_state(&s, "home_suspended"),
        false => {
            let mut v = refused_state(&t, "epoch_unaccepted");
            v["epoch"] = json!("2");
            v["control"] = crate::replica_resume::relay(&record, "histor-ack");
            v
        }
    });
    assert_eq!(exit, 1);
    let failed = (json!("failed"), json!("io_failed"), Value::Null);
    assert_eq!(ended(&results, &t), failed, "not epoch_unaccepted");
    let home = (json!("refused"), json!("home_suspended"), Value::Null);
    assert_eq!(ended(&results, &s), home, "no fault was found on it");

    let (exit, results, _) = answer(&o, |id| match id == s {
        true => relaying(&s, "noop", Value::Null, vec![forged.clone()]),
        false => state(&t, "noop", head_of(1, &t1)),
    });
    assert_eq!(exit, 1);
    assert_eq!(ended(&results, &s), failed, "not regressed");
    assert_eq!(ended(&results, &t), failed);
    let sticky = json!({"code": "replica_home_regressed"});
    assert_eq!(o.stored()["sticky"], sticky, "its own code stored first");
    assert!(
        !o.state.join("faults.json").exists(),
        "nothing was recorded"
    );
}

/// §FS-replica.13 item 6: a scope a fault is found on ends with that
/// fault's code, a control's `epoch_control_invalid` beside an
/// acknowledgement's `replica_refused`, whichever is the organization's
/// last; a control relayed again, which adds no entry, still ends its scope
/// with its own code, and a scope held only by the organization takes the
/// organization's.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn each_scope_a_fault_is_found_on_ends_with_that_faults_code() {
    let (o, s, t, a, t1, forged) = two("acks-and-control");
    crate::replica_resume::control_verifier(&o);
    let (exit, _, _) = answer(&o, |id| match id == s {
        true => state(&s, "noop", head_of(2, &a)),
        false => state(&t, "noop", head_of(1, &t1)),
    });
    assert_eq!(exit, 0, "both receipts are taken up");
    let at = head_of(1, &t1);
    let record = canonical(&json!({
        "schema": "histor.epoch.v1", "scope": t, "old_epoch": "1", "old_head": at,
        "receipted": at, "corrected": at, "epoch": "2", "endpoint": "demo-m1.e2",
        "rejected": [], "carried": [],
    }));
    let unaccepted = |id: &str| {
        let mut v = refused_state(id, "epoch_unaccepted");
        v["epoch"] = json!("2");
        v["control"] = crate::replica_resume::relay(&record, "histor-ack");
        v
    };
    let control = (
        json!("refused"),
        json!("epoch_control_invalid"),
        Value::Null,
    );
    let (_, results, _) = answer(&o, |id| match id == s {
        true => state(&s, "noop", head_of(2, &a)),
        false => unaccepted(&t),
    });
    assert_eq!(ended(&results, &t), control);
    assert_eq!(
        ended(&results, &s),
        control,
        "held only by the organization"
    );
    let (_, results, _) = answer(&o, |id| match id == s {
        true => relaying(&s, "noop", head_of(2, &a), vec![forged.clone()]),
        false => unaccepted(&t),
    });
    assert_eq!(ended(&results, &s), refused(), "the acknowledgement's code");
    assert_eq!(
        ended(&results, &t),
        control,
        "its own, not the organization's"
    );
    let causes = crate::replica_epoch_accept::causes(&o);
    assert_eq!(causes, vec![json!("control"), json!("ack")]);

    let (o, s, t, a, _, forged) = two("acks-and-control-new");
    crate::replica_resume::control_verifier(&o);
    let (_, results, _) = answer(&o, |id| match id == s {
        true => relaying(&s, "noop", head_of(2, &a), vec![forged.clone()]),
        false => {
            let mut v = refused_state(id, "epoch_unaccepted");
            v["epoch"] = json!("2");
            v["control"] = crate::replica_resume::relay(&record, "histor-ack");
            v
        }
    });
    assert_eq!(ended(&results, &s), refused(), "not the control's code");
    assert_eq!(ended(&results, &t), control);
}
