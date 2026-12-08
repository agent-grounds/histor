//! The sender's acknowledgements (§FS-replica.10 item 6), against a
//! scripted home: each relayed statement is verified with the pinned
//! `ack_verifier` and held to its exact shape and its bindings; only one
//! bound to an intent a receipt covered is stored and echoed, every other
//! counts in `acks_rejected`, a bad signature is an organization fault
//! (§FS-replica.13 item 6), and a verifier that never ran is none.

use std::fs;

use serde_json::{json, Value};

use crate::common::{append, append_record, canonical, sha256, WORK_A};
use crate::replica_peer::{base64, script};
use crate::replica_sender::*;

/// The sender's synthetic verifier: a `.sig` holding the statement's
/// SHA-256 is a good signature. It runs in the owner's environment.
pub fn verifier() -> String {
    script("#!/bin/sh\n[ \"$(sha256sum < \"$1\" | cut -d ' ' -f 1)\" = \"$(cat \"$1.sig\")\" ]\n")
}

/// Points the configuration's `ack_verifier` at `pin`.
pub fn verify_with(o: &Origin, pin: &str) {
    let text = fs::read_to_string(&o.config).unwrap();
    let lines: Vec<String> = text
        .lines()
        .map(|l| match l.starts_with("ack_verifier = ") {
            true => format!("ack_verifier = \"{pin}\""),
            false => l.to_string(),
        })
        .collect();
    fs::write(&o.config, lines.join("\n") + "\n").unwrap();
}

/// A relayed statement with `sig` as its signature.
pub fn relayed(statement: &[u8], sig: &[u8]) -> Value {
    json!({"statement": base64(statement), "sig": base64(sig)})
}

/// A relayed statement the synthetic verifier accepts.
pub fn signed(statement: &[u8]) -> Value {
    relayed(statement, sha256(statement).as_bytes())
}

/// A verifier that, like the synthetic one, accepts a statement whose
/// `.sig` holds its SHA-256, and only in an environment that carries the
/// owner's variable [`owners`] sets: the sender's verifiers run in the
/// owner's environment, never home's fixed one. §FS-replica.2 item 4
fn owner_verifier() -> String {
    script(
        "#!/bin/sh\n[ \"$HISTOR_TEST_OWNER\" = yes ] \
         && [ \"$(sha256sum < \"$1\" | cut -d ' ' -f 1)\" = \"$(cat \"$1.sig\")\" ]\n",
    )
}

/// `send --stdio` in an environment that carries the owner's variable.
fn owners(o: &Origin) -> Peer {
    let mut cmd = o.command(&["--stdio"]);
    cmd.env("HISTOR_TEST_OWNER", "yes");
    Peer::spawn(cmd)
}

/// An intent's `targets_digest`. §FS-replica.10 item 3
pub fn digest(targets: &[&str]) -> String {
    let mut sorted = targets.to_vec();
    sorted.sort();
    format!("sha256:{}", sha256(&canonical(&json!(sorted))))
}

/// A `histor.ack.v1` of the exact shape. §FS-replica.10 item 4
pub fn ack(scope: &str, epoch: &str, intent: &str, digest: &str, milestone: &str) -> Value {
    json!({"schema": "histor.ack.v1", "scope": scope, "epoch": epoch, "intent": intent,
           "targets_digest": digest, "milestone": milestone, "snapshot": "tank/replica@daily-1"})
}

/// An intent erasing `targets`, its bytes still on disk.
pub fn intent(o: &Origin, targets: &[&str]) -> String {
    intent_in(&o.vault, targets)
}

/// [`intent`] in the vault at `vault`.
pub fn intent_in(vault: &std::path::Path, targets: &[&str]) -> String {
    let header = json!({"targets": targets, "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    append_record(vault, "erase-intent", &[WORK_A], None, None, &[], header)
}

/// A captured object's id.
pub fn captured(o: &Origin, bytes: &[u8]) -> String {
    captured_in(&o.vault, bytes)
}

/// [`captured`] in the vault at `vault`.
pub fn captured_in(vault: &std::path::Path, bytes: &[u8]) -> String {
    append(vault, &[WORK_A], Some(bytes));
    format!("object:{}", sha256(bytes))
}

/// A state frame relaying `acks`.
pub fn relaying(scope: &str, verdict: &str, head: Value, acks: Vec<Value>) -> Value {
    let mut v = state(scope, verdict, head);
    v["acks"] = json!(acks);
    v
}

/// The end of a one-scope session: `next`, `bye`, the exit and the result.
pub fn closed(mut p: Peer, o: &Origin, exit: i32) -> Value {
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, exit);
    o.logged().remove(0)
}

pub fn keyed(intent: &str, why: &str) -> Value {
    json!({"epoch": "1", "intent": intent, "why": why})
}

/// Only an acknowledgement bound to an intent a receipt covered, with its
/// digest and `live_removed`, is stored, and echoed by the next hello
/// alone; one whose intent no receipt covers yet passes once one does.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn only_an_acknowledgement_bound_to_a_covered_intent_passes() {
    let o = Origin::new("acks-binding");
    verify_with(&o, &owner_verifier());
    let x = captured(&o, b"TOKEN=SYNTHETIC-ACK-X\n");
    let y = captured(&o, b"TOKEN=SYNTHETIC-ACK-Y\n");
    let (a, b) = (intent(&o, &[&x]), intent(&o, &[&y]));
    let s = o.scope.clone();
    let good = canonical(&ack(&s, "1", &a, &digest(&[&x]), "live_removed"));
    let pretty = serde_json::to_vec_pretty(&ack(&s, "1", &a, &digest(&[&x]), "live_removed"));
    let never = format!("record:{}", "7".repeat(64));
    let other = "f".repeat(32);
    let acks = vec![
        signed(&good),
        signed(&canonical(&ack(
            &s,
            "1",
            &b,
            &digest(&[&y]),
            "live_removed",
        ))),
        signed(&canonical(&ack(
            &other,
            "1",
            &a,
            &digest(&[&x]),
            "live_removed",
        ))),
        signed(&canonical(&ack(
            &s,
            "2",
            &a,
            &digest(&[&x]),
            "live_removed",
        ))),
        signed(&canonical(&ack(
            &s,
            "1",
            &never,
            &digest(&[&x]),
            "live_removed",
        ))),
        signed(&canonical(&ack(
            &s,
            "1",
            &a,
            &digest(&[&y]),
            "live_removed",
        ))),
        signed(&canonical(&ack(&s, "1", &a, &digest(&[&x]), "confirmed"))),
        signed(&pretty.unwrap()),
        signed(b"not a statement\n"),
    ];
    let mut p = owners(&o);
    assert_eq!(p.expect(HELLO)["acked"], json!([]));
    p.send(STATE, &relaying(&s, "send", head_of(3, &a), acks));
    p.unit(&o, &[(4, &b)], &mut Default::default());
    let r = closed(p, &o, 0);
    assert_eq!(
        (&r["status"], &r["acks_rejected"]),
        (&json!("sent"), &json!(8))
    );
    let st = o.stored();
    let intents = st["intents"].as_array().unwrap();
    assert_eq!(
        intents.len(),
        2,
        "each covered intent, the later one by the unit"
    );
    assert_eq!(
        (&intents[0]["intent"], &intents[0]["targets_digest"]),
        (&json!(a), &json!(digest(&[&x])))
    );
    assert_eq!(intents[0]["ack"]["snapshot"], "tank/replica@daily-1");
    assert_eq!(
        (&intents[1]["intent"], &intents[1]["ack"]),
        (&json!(b), &Value::Null)
    );
    assert_eq!(st["echo"], json!([{"epoch": "1", "intent": a}]));
    let mut rejected = [&b, &a, &a, &never, &a, &a, &a].map(|i| keyed(i, "binding"));
    rejected[2]["epoch"] = json!("2");
    assert_eq!(
        st["rejected"],
        json!(rejected),
        "a garbled one has no key to list"
    );
    let verified = intents[0]["ack"]["verified_at"].clone();

    let mut p = owners(&o);
    let acked = p.expect(HELLO)["acked"].clone();
    assert_eq!(acked, json!([{"scope": s, "epoch": "1", "intent": a}]));
    let b_good = canonical(&ack(&s, "1", &b, &digest(&[&y]), "live_removed"));
    // A later statement for an intent already acknowledged, of another snapshot.
    let mut again = ack(&s, "1", &a, &digest(&[&x]), "live_removed");
    again["snapshot"] = json!("tank/replica@daily-2");
    let acks = vec![signed(&b_good), signed(&canonical(&again))];
    p.send(STATE, &relaying(&s, "noop", head_of(4, &b), acks));
    let r = closed(p, &o, 0);
    assert_eq!(
        (&r["status"], &r["acks_rejected"]),
        (&json!("noop"), &json!(0))
    );
    let st = o.stored();
    assert_eq!(
        st["echo"],
        json!([{"epoch": "1", "intent": b}, {"epoch": "1", "intent": a}]),
        "the echoed one left, and one stored before is echoed again"
    );
    assert_eq!(st["rejected"], json!([]));
    assert_eq!(
        (
            &st["intents"][0]["ack"]["snapshot"],
            &st["intents"][0]["ack"]["verified_at"]
        ),
        (&json!("tank/replica@daily-1"), &verified),
        "the first is kept"
    );
    assert!(
        st["intents"][1]["ack"].is_object(),
        "passes once a receipt covers it"
    );

    let mut p = owners(&o);
    let acked = p.expect(HELLO)["acked"].clone();
    let echoed = |i: &str| json!({"scope": s, "epoch": "1", "intent": i});
    assert_eq!(acked, json!([echoed(&b), echoed(&a)]));
    p.send(STATE, &relaying(&s, "noop", head_of(4, &b), vec![]));
    closed(p, &o, 0);
    assert_eq!(o.stored()["echo"], json!([]));
    assert!(!o.state.join("faults.json").exists());
}

/// A verifier that never ran rejects as `not_run` and is no fault; a bad
/// signature, or none, is an organization fault recorded once, which ends
/// every scope of the run `refused`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_bad_signature_is_an_organization_fault_and_an_unrun_verifier_none() {
    let o = Origin::new("acks-fault");
    let x = captured(&o, b"TOKEN=SYNTHETIC-ACK-FAULT\n");
    let a = intent(&o, &[&x]);
    let s = o.scope.clone();
    let good = canonical(&ack(&s, "1", &a, &digest(&[&x]), "live_removed"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(
        STATE,
        &relaying(&s, "noop", head_of(2, &a), vec![signed(&good)]),
    );
    let r = closed(p, &o, 0);
    assert_eq!(
        (&r["status"], &r["acks_rejected"]),
        (&json!("noop"), &json!(1))
    );
    assert_eq!(o.stored()["rejected"], json!([keyed(&a, "not_run")]));
    assert_eq!(o.stored()["echo"], json!([]));
    assert!(
        !o.state.join("faults.json").exists(),
        "a verifier never run is no fault"
    );
    assert!(
        !o.state.join("verify").exists(),
        "its pin is checked before any statement is written"
    );

    let other = o.env.init("other");
    let t = read_scope(&other);
    o.configure(&[("work", &s, &o.vault), ("other", &t, &other)], "");
    verify_with(&o, &verifier());
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    let forged = relayed(&good, "0".repeat(64).as_bytes());
    p.send(
        STATE,
        &relaying(&s, "noop", head_of(2, &a), vec![forged.clone()]),
    );
    p.send(STATE, &state(&t, "noop", Value::Null));
    p.expect(NEXT);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    for r in o.logged() {
        let ended = (&r["status"], &r["code"], &r["detail"]);
        assert_eq!(
            ended,
            (&json!("refused"), &json!("replica_refused"), &Value::Null)
        );
    }
    assert_eq!(o.stored()["rejected"], json!([keyed(&a, "signature")]));
    assert!(o.stored()["intents"][0]["ack"].is_null());
    let faults = || -> Value {
        serde_json::from_slice(&fs::read(o.state.join("faults.json")).unwrap()).unwrap()
    };
    let entry = faults()[0].clone();
    assert_eq!(faults().as_array().unwrap().len(), 1);
    let fields = (
        &entry["organization"],
        &entry["cause"],
        &entry["scope"],
        &entry["epoch"],
        &entry["prior"],
    );
    assert_eq!(
        fields,
        (
            &json!("demo"),
            &json!("ack"),
            &json!(s),
            &json!("1"),
            &Value::Null
        )
    );

    // The rotation offers the other scope first now.
    let mut p = o.stdio(&[]);
    let unsigned = relayed(&good, b"");
    for offered in p.expect(HELLO)["scopes"].as_array().unwrap() {
        match offered["scope"] == json!(s) {
            true => {
                let acks = vec![unsigned.clone(), forged.clone()];
                p.send(STATE, &relaying(&s, "noop", head_of(2, &a), acks))
            }
            false => p.send(STATE, &state(&t, "noop", Value::Null)),
        }
    }
    p.expect(NEXT);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    let ours = o.logged().into_iter().find(|r| r["scope"] == json!(s));
    assert_eq!(ours.unwrap()["acks_rejected"], json!(2));
    assert_eq!(
        faults(),
        json!([entry]),
        "a fault already recorded adds none"
    );
}

/// The scope id of the vault at `vault`.
pub fn read_scope(vault: &std::path::Path) -> String {
    let genesis = crate::common::read_record(vault, &crate::common::head(vault));
    genesis["scope"].as_str().unwrap().to_string()
}
