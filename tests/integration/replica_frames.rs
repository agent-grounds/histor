//! A home that answers outside the protocol (§FS-replica.4 items 1 and
//! 3-5, §FS-replica.9 item 5): an unknown frame type, a frame home may not
//! send, a frame out of sequence, a served id asked again, by its record or
//! a later one of its unit, a state frame of another scope or epoch, a
//! repair beside a verdict that allows none, and a receipt that is not the
//! unit's each end the session as a violation, with no receipt stored. A
//! refusal of the whole session ends every scope with its code; a code home
//! does not know, or one only the sender judges, is `replica_refused`
//! wherever home sends it, and home's bytes are never echoed.

use serde_json::{json, Value};

use crate::common::{append, append_record, read_record, sha256, WORK_A};
use crate::replica_hostile::{forbidden, violated};
use crate::replica_peer::frame;
use crate::replica_sender::*;

fn started(o: &Origin) -> Peer {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p
}

/// A session at its first record frame, its object ids beside it.
fn at_record(o: &Origin) -> (Peer, Vec<Value>) {
    let mut p = started(o);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    let r = crate::common::head(&o.vault);
    let ids = read_record(&o.vault, &r)["objects"]
        .as_array()
        .unwrap()
        .clone();
    (p, ids)
}

fn no_receipt(o: &Origin) {
    assert!(
        !o.state
            .join("scopes")
            .join(&o.scope)
            .join("state.json")
            .exists(),
        "no receipt was stored"
    );
}

/// What home does at a record frame, given the record's object ids.
type Misbehave = fn(&mut Peer, &[Value], &str);

/// Frames home may not send where it sends them: each ends the session.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_frame_outside_the_protocol_ends_the_session() {
    let o = Origin::new("frames-outside");
    append(&o.vault, &[WORK_A], Some(b"frames body\n"));
    let marker = "HOME-FRAME-MARKER-5d2e";
    // Only a served id asked again is a request the sender forbids, and a
    // fault of the organization (§FS-replica.13 item 6); it comes last.
    let cases: [(&str, Misbehave); 4] = [
        ("unknown type", |p, _, m| p.raw(&frame(0x0e, m.as_bytes()))),
        ("data from home", |p, _, m| {
            p.raw(&frame(DATA, m.as_bytes()))
        }),
        ("receipt in the pages", |p, _, _| {
            p.send(
                RECEIPT,
                &json!({"scope": "0".repeat(32), "epoch": "1",
                                    "head": head_of(0, &format!("record:{}", "0".repeat(64)))}),
            )
        }),
        ("a served id again", |p, ids, _| {
            p.send(NEED, &json!({ "ids": [ids[0]] }));
            assert!(matches!(p.answer(), Sent::Object(..)));
            p.send(NEED, &json!({ "ids": [ids[0]] }));
        }),
    ];
    for (what, case) in cases {
        let (mut p, ids) = at_record(&o);
        case(&mut p, &ids, marker);
        match what {
            "a served id again" => forbidden(&o, p, marker),
            _ => violated(&o, p, marker),
        }
        no_receipt(&o);
    }
}

/// A unit of two captures of one body and the intent that erases it: home,
/// which stages nothing for a `gone`, may ask again for the body, but never
/// for the policy object the first record's pages served.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_later_record_asking_again_for_a_served_id_ends_the_session() {
    let o = Origin::new("frames-served-later");
    let body = b"TOKEN=SYNTHETIC-SERVED\n";
    let x = format!("object:{}", sha256(body));
    let r1 = append(&o.vault, &[WORK_A], Some(body));
    append(&o.vault, &[WORK_A], Some(body));
    let header = json!({"targets": [x], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header);
    let ids = read_record(&o.vault, &r1)["objects"].clone();
    let policy = ids.as_array().unwrap().iter().find(|i| **i != json!(x));
    let policy = policy.unwrap().as_str().unwrap().to_string();
    let mut p = started(&o);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    p.send(NEED, &json!({ "ids": ids }));
    let answers = [p.answer(), p.answer()];
    assert!(answers.contains(&Sent::Gone(x)), "{answers:?}");
    assert!(answers
        .iter()
        .any(|a| matches!(a, Sent::Object(id, _) if *id == policy)));
    p.send(NEED, &json!({"ids": []}));
    p.record();
    p.send(NEED, &json!({ "ids": [policy] }));
    forbidden(&o, p, "no marker");
    no_receipt(&o);
}

/// A state frame of another scope or epoch, and `repair` beside a
/// `diverged` verdict, each end the session before any unit.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_state_frame_that_is_not_the_scope_s_ends_the_session() {
    let o = Origin::new("frames-state");
    append(&o.vault, &[WORK_A], Some(b"state body\n"));
    let other = state(&"f".repeat(32), "send", Value::Null);
    let mut epoch = state(&o.scope, "send", Value::Null);
    epoch["epoch"] = json!("2");
    let fork = format!("record:{}", "e".repeat(64));
    let mut diverged = state(&o.scope, "diverged", head_of(1, &fork));
    diverged["fork_seq"] = json!("1");
    let mut ok = diverged.clone();
    ok["repair"] = json!(false);
    diverged["repair"] = json!(true);
    // The same frame without `repair` is a scope the sender ends diverged.
    let mut p = started(&o);
    p.send(STATE, &ok);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    assert_eq!(o.logged()[0]["code"], "replica_diverged");
    for v in [other, epoch, diverged] {
        let mut p = started(&o);
        p.send(STATE, &v);
        violated(&o, p, "no marker");
    }
}

/// A receipt of another head, another scope or another epoch ends the
/// session, and nothing is stored.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_receipt_that_is_not_the_unit_s_ends_the_session() {
    let o = Origin::new("frames-receipt");
    let r1 = append(&o.vault, &[WORK_A], Some(b"receipt body\n"));
    let genesis = read_record(&o.vault, &r1)["parent"]
        .as_str()
        .unwrap()
        .to_string();
    let wrong = [
        json!({"scope": o.scope, "epoch": "1", "head": head_of(0, &genesis)}),
        json!({"scope": "f".repeat(32), "epoch": "1", "head": head_of(1, &r1)}),
        json!({"scope": o.scope, "epoch": "2", "head": head_of(1, &r1)}),
    ];
    for receipt in wrong {
        let (mut p, ids) = at_record(&o);
        p.send(NEED, &json!({ "ids": ids }));
        for _ in &ids {
            p.answer();
        }
        p.send(NEED, &json!({"ids": []}));
        p.expect(COMMIT);
        p.send(RECEIPT, &receipt);
        violated(&o, p, "no marker");
        no_receipt(&o);
    }
}

/// A scope-less refusal in place of the state frames ends every scope with
/// its code; a refused state with a code home does not know, or with one
/// only the sender judges, is `replica_refused`, and the unknown code's
/// text reaches neither stderr nor the log.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn home_s_refusals_carry_only_codes_home_may_send() {
    let o = Origin::new("frames-codes");
    let second = o.env.init("second");
    let id2 = read_record(&second, &crate::common::head(&second))["scope"]
        .as_str()
        .unwrap()
        .to_string();
    o.configure(
        &[("work", &o.scope, &o.vault), ("second", &id2, &second)],
        "",
    );
    let mut p = started(&o);
    p.send(
        REFUSED,
        &json!({"scope": null, "code": "protocol_unsupported", "detail": null}),
    );
    assert!(p.next().is_none());
    let (code, err) = p.finish();
    assert_eq!(code, 1);
    let e: Value = serde_json::from_slice(&err).unwrap();
    assert_eq!(e["code"], "protocol_unsupported");
    for r in o.logged() {
        assert_eq!(
            (&r["status"], &r["code"]),
            (&json!("refused"), &json!("protocol_unsupported"))
        );
    }

    let o = Origin::new("frames-codes-one");
    for (code, status) in [
        ("zz_marker_code", "refused"),
        ("origin_rewritten", "refused"),
    ] {
        let mut p = started(&o);
        let mut v = state(&o.scope, "refused", Value::Null);
        v["code"] = json!(code);
        p.send(STATE, &v);
        p.expect(NEXT);
        p.expect(BYE);
        let (exit, err) = p.finish();
        assert_eq!(exit, 1);
        assert!(!String::from_utf8_lossy(&err).contains("zz_marker"));
        let log = std::fs::read_to_string(o.state.join("log.jsonl")).unwrap();
        assert!(!log.contains("zz_marker"));
        let r = o.logged().remove(0);
        assert_eq!(
            (&r["status"], &r["code"]),
            (&json!(status), &json!("replica_refused")),
            "{code}"
        );
    }
}

/// A code only the sender judges, in a refusal that names the scope in
/// place of a need page or of the receipt, ends that scope `replica_refused`
/// and never `rewritten`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_sender_only_code_in_a_unit_is_replica_refused() {
    let o = Origin::new("frames-codes-unit");
    append(&o.vault, &[WORK_A], Some(b"codes body\n"));
    let refusal = json!({"scope": o.scope, "code": "origin_rewritten", "detail": null});
    for at_commit in [false, true] {
        let (mut p, ids) = at_record(&o);
        if at_commit {
            p.send(NEED, &json!({ "ids": ids }));
            for _ in &ids {
                p.answer();
            }
            p.send(NEED, &json!({"ids": []}));
            p.expect(COMMIT);
        }
        p.send(REFUSED, &refusal);
        p.expect(NEXT);
        p.expect(BYE);
        assert_eq!(p.finish().0, 1);
        let r = o.logged().remove(0);
        assert_eq!(
            (&r["status"], &r["code"], &r["detail"]),
            (&json!("refused"), &json!("replica_refused"), &Value::Null),
            "at commit: {at_commit}"
        );
        no_receipt(&o);
    }
}

/// A refusal of the whole session inside a unit with a code only the sender
/// judges ends every scope `replica_refused`, the one not yet reached too.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_sender_only_code_refusing_the_session_is_replica_refused() {
    let o = Origin::new("frames-codes-session");
    append(&o.vault, &[WORK_A], Some(b"first scope\n"));
    let second = o.env.init("second");
    append(&second, &[WORK_A], Some(b"second scope\n"));
    let id2 = read_record(&second, &crate::common::head(&second))["scope"].clone();
    o.configure(
        &[
            ("work", &o.scope, &o.vault),
            ("second", id2.as_str().unwrap(), &second),
        ],
        "",
    );
    let mut p = o.stdio(&[]);
    let hello = p.expect(HELLO);
    for offered in hello["scopes"].as_array().unwrap() {
        let scope = offered["scope"].as_str().unwrap();
        p.send(STATE, &state(scope, "send", Value::Null));
    }
    p.record();
    p.send(
        REFUSED,
        &json!({"scope": null, "code": "replica_home_regressed", "detail": null}),
    );
    assert!(p.next().is_none());
    let (code, err) = p.finish();
    assert_eq!(code, 1);
    let e: Value = serde_json::from_slice(&err).unwrap();
    assert_eq!(e["code"], "replica_refused");
    let logged = o.logged();
    assert_eq!(logged.len(), 2);
    for r in logged {
        assert_eq!(
            (&r["status"], &r["code"]),
            (&json!("refused"), &json!("replica_refused"))
        );
    }
}
