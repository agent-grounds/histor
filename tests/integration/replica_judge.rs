//! The sender's judgement of home's state frame (§FS-replica.9 item 5):
//! a regressed, diverged or behind home ends the scope before anything is
//! sent, a lost receipt is taken up with no record sent twice, and a need
//! may come in pages (§FS-replica.4 item 4).

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::common::{append, append_record, put_object, read_record, WORK_A};
use crate::replica_sender::*;

/// One session in which home's state frame says `verdict` at `head`: the
/// sender sends no record, only `next` and `bye`. Its exit and result.
fn judged(o: &Origin, verdict: &str, head: Value) -> (i32, Value) {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, verdict, head));
    p.expect(NEXT);
    p.expect(BYE);
    let (code, _) = p.finish();
    (code, o.logged().remove(0))
}

fn ended(r: &Value) -> (&Value, &Value) {
    (&r["status"], &r["code"])
}

/// A home whose head is another record at a `seq` the origin has is
/// diverged; one past the offer is behind; one below the stored receipt,
/// or none at all, has regressed. Each is decided before anything is sent,
/// and a regression sticks: a home that answers at the receipt again is
/// still `regressed` (§FS-replica.13 item 6).
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_diverged_behind_or_regressed_home_is_sent_nothing() {
    let o = Origin::new("judge-homes");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
    let fork = format!("record:{}", "ab".repeat(32));
    let (code, r) = judged(&o, "send", head_of(1, &fork));
    assert_eq!(
        (code, ended(&r)),
        (1, (&json!("refused"), &json!("replica_diverged")))
    );
    let (code, r) = judged(&o, "send", head_of(5, &fork));
    assert_eq!(
        (code, ended(&r)),
        (1, (&json!("refused"), &json!("replica_behind")))
    );

    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.unit(&o, &[(2, &r2)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);

    let regressed = (&json!("regressed"), &json!("replica_home_regressed"));
    for head in [head_of(1, &r1), Value::Null] {
        let (code, r) = judged(&o, "send", head);
        assert_eq!((code, ended(&r)), (1, regressed));
        assert_eq!(
            r["receipt"],
            head_of(2, &r2),
            "a regressed home moves no receipt"
        );
    }
    let (code, r) = judged(&o, "noop", head_of(2, &r2));
    assert_eq!((code, ended(&r)), (1, regressed));
}

/// A verdict that does not fit home's own head is outside the protocol:
/// `noop` while the offer is past home's head.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_verdict_that_does_not_fit_the_head_is_a_violation() {
    let o = Origin::new("judge-verdict");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "noop", Value::Null));
    assert!(p.next().is_none(), "nothing is sent after a violation");
    let (code, err) = p.finish();
    assert_eq!(code, 1);
    let e: Value = serde_json::from_slice(&err).unwrap();
    assert_eq!(e["code"], "replica_refused");
    let r = &o.logged()[0];
    assert_eq!(
        (&r["code"], &r["detail"]),
        (&json!("replica_refused"), &json!("protocol_violation"))
    );
}

/// A receipt lost after `commit` is taken up from home's head on the next
/// run, stored before anything else, and the next record frame is the one
/// after it: nothing is sent twice.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_lost_receipt_resumes_with_no_duplicate() {
    let o = Origin::new("judge-lost");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    assert_eq!(p.record(), o.record_bytes(&r1));
    p.send(NEED, &json!({"ids": []}));
    p.expect(COMMIT);
    let (code, _) = p.finish();
    assert_eq!(code, 1);
    assert_eq!(o.logged()[0]["code"], "transport_failed");
    assert!(
        !o.state
            .join("scopes")
            .join(&o.scope)
            .join("state.json")
            .exists(),
        "no receipt arrived"
    );

    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", head_of(1, &r1)));
    let mut have: BTreeSet<String> = read_record(&o.vault, &r1)["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect();
    p.unit(&o, &[(2, &r2)], &mut have);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let r = &o.logged()[0];
    assert_eq!((&r["status"], &r["units"]), (&json!("sent"), &json!(1)));
    assert_eq!(o.stored()["receipt"], head_of(2, &r2));
}

/// Home may page a record's need: three pages of one id each, then the
/// empty page, each answered in turn.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_need_in_three_pages_is_answered_page_by_page() {
    let o = Origin::new("judge-pages");
    let tree = put_object(&o.vault, b"synthetic tree\n");
    let body = put_object(&o.vault, b"synthetic body\n");
    let r1 = append_record(
        &o.vault,
        "capture",
        &[WORK_A],
        Some(tree.as_str()),
        Some(body.as_str()),
        &[],
        Value::Null,
    );
    let ids: Vec<String> = read_record(&o.vault, &r1)["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids.len(), 3);
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    assert_eq!(p.record(), o.record_bytes(&r1));
    for id in &ids {
        p.send(NEED, &json!({ "ids": [id] }));
        assert_eq!(p.answer(), Sent::Object(id.clone(), plaintext(&o, id)));
    }
    p.send(NEED, &json!({"ids": []}));
    p.expect(COMMIT);
    p.send(
        RECEIPT,
        &json!({"scope": o.scope, "epoch": "1", "head": head_of(1, &r1)}),
    );
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(o.stored()["receipt"], head_of(1, &r1));
}

/// §FS-replica.4 item 4 §FS-replica.9 item 6: a refusal naming the scope
/// ends it with home's code and typed detail, the session goes on to
/// `next`, and an unpinned policy is kept for status.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_refusal_of_the_scope_ends_it_and_keeps_an_unpinned_policy() {
    let o = Origin::new("judge-refused");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    assert_eq!(p.record(), o.record_bytes(&r1));
    let policy = read_record(&o.vault, &r1)["policy"].clone();
    let detail = json!({ "policy": policy });
    let refusal = json!({"scope": o.scope, "code": "policy_unpinned", "detail": detail});
    p.send(REFUSED, &refusal);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    let r = &o.logged()[0];
    let ended = (&r["status"], &r["code"], &r["detail"]);
    assert_eq!(
        ended,
        (&json!("refused"), &json!("policy_unpinned"), &detail)
    );
    assert_eq!(o.stored()["capacity"]["policy"], policy);
    assert_eq!(o.stored()["receipt"], Value::Null);
}

/// §FS-replica.9 item 8 §FS-replica.2 item 5: home refuses a session
/// before it reads a frame, then exits, so the sender's first write may
/// fail with home's answer already sent. The answer is read past the failed
/// write, and the scope ends with home's code, never `transport_failed`.
/// Here home's input is closed before the sender starts, where a real
/// receive's exit leaves it to scheduling.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_session_refused_before_the_hello_is_read_ends_with_homes_code() {
    use std::process::Stdio;
    let o = Origin::new("judge-closed");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    let answer = o.env.dir.join("answer");
    for (code, status) in [("lock_failed", "failed"), ("scope_forbidden", "refused")] {
        let refusal = json!({"scope": null, "code": code, "detail": null});
        std::fs::write(&answer, crate::replica_peer::json(REFUSED, &refusal)).unwrap();
        let (unread, input) = std::io::pipe().unwrap();
        drop(unread);
        let out = o
            .command(&["--stdio"])
            .stdin(std::fs::File::open(&answer).unwrap())
            .stdout(input)
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{code}");
        let e: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(e["code"], code);
        let r = &o.logged()[0];
        assert_eq!((&r["status"], &r["code"]), (&json!(status), &json!(code)));
    }
}

/// The plaintext of object `id` in the origin vault.
fn plaintext(o: &Origin, id: &str) -> Vec<u8> {
    let file = crate::common::object_path(&o.vault, id);
    zstd::stream::decode_all(&std::fs::read(file).unwrap()[..]).unwrap()
}

/// End to end, against the real receiver: `send --via` running `histor
/// replica receive` over a home whose epoch holds the origin's genesis
/// agrees the scope is level, and both exit 0. The epoch's vault is left as
/// it was, and home's one ledger line is the scope's `offered` with verdict
/// `noop` (§FS-replica.7 item 2).
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn send_over_the_real_receive_agrees_a_level_scope() {
    use crate::replica_peer::{tree_hash, Home};
    use crate::replica_wire::ledger;
    let home = Home::new("judge-e2e");
    let (scope, epoch) = home.epoch("work");
    home.enroll(&[&scope]);
    let env = crate::common::Env::new("judge-e2e-origin");
    let vault = env.dir.join("origin");
    let cp = std::process::Command::new("cp")
        .arg("-a")
        .arg(&epoch)
        .arg(&vault)
        .status();
    assert!(cp.unwrap().success());
    let o = Origin::with(env, vault);
    let before = tree_hash(&epoch);
    let cfg = o.config.to_str().unwrap();
    let r = o.env.histor(&[
        "--json",
        "replica",
        "send",
        "--config",
        cfg,
        "--via",
        env!("CARGO_BIN_EXE_histor"),
        "replica",
        "receive",
        "--enrollment",
        home.enrollment.to_str().unwrap(),
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(ended(&r.json()), (&json!("noop"), &Value::Null));
    assert_eq!(tree_hash(&epoch), before);
    let lines = ledger(&home);
    let events: Vec<_> = lines.iter().map(|l| (&l["event"], &l["verdict"])).collect();
    assert_eq!(events, [(&json!("offered"), &json!("noop"))], "{lines:?}");
}
