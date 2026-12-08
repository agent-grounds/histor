//! Repair pages offered to a sticky sender (§FS-replica.8 item 2,
//! §FS-replica.9 item 5, §FS-replica.13 item 6, §FS-acceptance.7 item 4):
//! whether the scope holds its own `origin_rewritten` or
//! `replica_home_regressed` from an earlier run, or the organization is
//! sticky, an id of the receipted range is answered `gone` with no object
//! byte. A scope whose origin was rewritten, a regressed one included, is
//! judged by its carried set alone, so nothing a forked chain shows makes
//! home's request a fault; for the others a request item 5 forbids still
//! ends the session and records a fault, chained to the one before, while
//! the scope's own code stays its result, as it does when home refuses it.

use std::collections::BTreeSet;
use std::fs;

use serde_json::{json, Value};

use crate::common::{append, canonical, put_object, set_head, sha256, write_record};
use crate::common::{WORK_A, WORK_B};
use crate::replica_hold::{failed_run, quiet};
use crate::replica_hostile::faults;
use crate::replica_observe::ago;
use crate::replica_sender::*;

const KEPT: &[u8] = b"repair kept\n";
const HELD: &[u8] = b"TOKEN=SYNTHETIC-STICKY-HELD\n";

fn id(body: &[u8]) -> String {
    format!("object:{}", sha256(body))
}

/// An origin whose one capture of [`KEPT`] was sent and receipted: the
/// origin and that record.
fn receipted(tag: &str) -> (Origin, String) {
    let o = Origin::new(tag);
    let r1 = append(&o.vault, &[WORK_A], Some(KEPT));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    (o, r1)
}

/// A session, unaged, whose one state frame opens repair pages at the
/// receipt `r1`; [`KEPT`] is answered `gone` first, with no object byte,
/// and the hello's scope is returned.
fn repairing(o: &Origin, r1: &str) -> (Peer, Value) {
    let mut p = Peer::spawn(o.unaged(&["--stdio"]));
    let hello = p.expect(HELLO);
    let mut v = state(&o.scope, "noop", head_of(1, r1));
    v["repair"] = json!(true);
    p.send(STATE, &v);
    p.send(NEED, &json!({ "ids": [id(KEPT)] }));
    assert_eq!(p.answer(), Sent::Gone(id(KEPT)), "no object byte");
    (p, hello["scopes"][0].clone())
}

/// A scope whose origin was forked above its receipt is judged by its
/// carried set alone: an id the fork names only past the offer, which a
/// faithful chain would make held bytes, is `gone` and no fault, since the
/// fork, not home, put it there. The scope stays `rewritten`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_rewritten_scope_answers_every_repair_id_gone_with_no_fault() {
    let (o, r1) = receipted("sticky-rewritten");
    append(&o.vault, &[WORK_A], Some(b"two\n"));
    failed_run(&o, &[]);
    let fork = write_record(&o.vault, &r1, &[WORK_B], Some(&put_object(&o.vault, HELD)));
    set_head(&o.vault, &fork);
    failed_run(&o, &[]);
    let (mut p, hello) = repairing(&o, &r1);
    assert_eq!(hello["sticky"]["code"], "origin_rewritten");
    p.send(NEED, &json!({ "ids": [id(HELD)] }));
    assert_eq!(p.answer(), Sent::Gone(id(HELD)));
    p.send(NEED, &json!({"ids": []}));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["code"]),
        (&json!("rewritten"), &json!("origin_rewritten"))
    );
    assert_eq!(faults(&o), Vec::<Value>::new(), "no fault");
}

/// A scope regressed in an earlier run whose origin is then forked above
/// its receipt takes `origin_rewritten` in its regression's place, so the
/// rewrite is said, and is judged by its carried set alone: an id the fork
/// names only past the offer is `gone` and no fault. The receipt stays as
/// the regression's evidence. §FS-replica.9 items 4-5 §FS-replica.13 item 6
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_regressed_scope_found_rewritten_says_so_and_makes_no_fault() {
    let (o, r1) = receipted("sticky-regressed-fork");
    assert_eq!(quiet(&o, "send", Value::Null).0, 1);
    append(&o.vault, &[WORK_A], Some(b"two\n"));
    failed_run(&o, &[]);
    let fork = write_record(&o.vault, &r1, &[WORK_B], Some(&put_object(&o.vault, HELD)));
    set_head(&o.vault, &fork);
    let (mut p, hello) = repairing(&o, &r1);
    let sticky = json!({"code": "origin_rewritten", "fault": null});
    assert_eq!(hello["sticky"], sticky);
    p.send(NEED, &json!({ "ids": [id(HELD)] }));
    assert_eq!(p.answer(), Sent::Gone(id(HELD)));
    p.send(NEED, &json!({"ids": []}));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["code"]),
        (&json!("rewritten"), &json!("origin_rewritten"))
    );
    assert_eq!(faults(&o), Vec::<Value>::new(), "no fault");
    let stored = o.stored();
    assert_eq!(stored["sticky"], json!({"code": "origin_rewritten"}));
    assert_eq!(stored["receipt"], head_of(1, &r1), "the evidence stays");
}

/// Home's refusal of a regressed scope in its repair pages leaves the scope
/// its own code, stored, whether this run found the regression or an
/// earlier one stored it; the refusal is no fault. §FS-replica.13 item 6
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_regressed_scope_keeps_its_code_when_home_refuses_it_in_repair() {
    for earlier in [false, true] {
        let (o, _) = receipted(&format!("sticky-refused-{earlier}"));
        if earlier {
            assert_eq!(quiet(&o, "send", Value::Null).0, 1);
        }
        let mut p = Peer::spawn(o.unaged(&["--stdio"]));
        p.expect(HELLO);
        let mut v = state(&o.scope, "send", Value::Null);
        v["repair"] = json!(true);
        p.send(STATE, &v);
        let refusal = json!({"scope": o.scope, "code": "replica_refused", "detail": null});
        p.send(REFUSED, &refusal);
        p.expect(NEXT);
        p.expect(BYE);
        assert_eq!(p.finish().0, 1, "earlier: {earlier}");
        let r = o.logged().remove(0);
        let ended = (&r["status"], &r["code"], &r["detail"]);
        let regressed = (json!("regressed"), json!("replica_home_regressed"));
        let want = (&regressed.0, &regressed.1, &Value::Null);
        assert_eq!(ended, want, "earlier: {earlier}");
        let sticky = json!({"code": "replica_home_regressed"});
        assert_eq!(o.stored()["sticky"], sticky, "earlier: {earlier}");
        assert_eq!(faults(&o), Vec::<Value>::new(), "no fault");
    }
}

/// A scope regressed in an earlier run answers a receipted id `gone`; a
/// held id still ends the session with a fault, and the scope keeps its own
/// code as its result. §FS-replica.13 item 6
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_regressed_scope_keeps_its_code_when_home_asks_for_held_bytes() {
    let (o, r1) = receipted("sticky-regressed");
    let (code, _, _) = quiet(&o, "send", Value::Null);
    assert_eq!(code, 1);
    append(&o.vault, &[WORK_A], Some(HELD));
    let (mut p, hello) = repairing(&o, &r1);
    assert_eq!(hello["sticky"]["code"], "replica_home_regressed");
    p.send(NEED, &json!({ "ids": [id(HELD)] }));
    assert!(p.next().is_none(), "nothing is sent after the request");
    let (code, err) = p.finish();
    let e: Value = serde_json::from_slice(&err).unwrap();
    assert_eq!((code, &e["code"]), (1, &json!("replica_home_regressed")));
    let r = o.logged().remove(0);
    let ended = (&r["status"], &r["code"], &r["detail"]);
    let regressed = (json!("regressed"), json!("replica_home_regressed"));
    assert_eq!(ended, (&regressed.0, &regressed.1, &Value::Null));
    let f = faults(&o);
    assert_eq!(
        (f.len(), &f[0]["cause"], &f[0]["scope"]),
        (1, &json!("request"), &json!(o.scope))
    );
    assert_eq!(
        o.stored()["sticky"],
        json!({"code": "replica_home_regressed"})
    );
}

/// While the organization is sticky, a receipted id is `gone`; a held id
/// is a second fault, whose `prior` is the first's id, and the scope, held
/// by the organization alone, ends `refused` with `protocol_violation`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_organization_fault_answers_gone_and_records_a_second_fault() {
    let (o, r1) = receipted("sticky-org");
    let first = json!({"organization": "demo", "cause": "ack", "scope": o.scope,
                       "epoch": "1", "at": ago(1), "prior": null});
    fs::write(o.state.join("faults.json"), canonical(&json!([first]))).unwrap();
    let first = sha256(&canonical(&first));
    append(&o.vault, &[WORK_A], Some(HELD));
    let (mut p, hello) = repairing(&o, &r1);
    let sticky = json!({"code": "replica_refused", "fault": first});
    assert_eq!(hello["sticky"], sticky);
    p.send(NEED, &json!({ "ids": [id(HELD)] }));
    assert!(p.next().is_none(), "nothing is sent after the request");
    assert_eq!(p.finish().0, 1);
    let r = o.logged().remove(0);
    let ended = (&r["status"], &r["code"], &r["detail"]);
    let refused = (
        json!("refused"),
        json!("replica_refused"),
        json!("protocol_violation"),
    );
    assert_eq!(ended, (&refused.0, &refused.1, &refused.2));
    let f = faults(&o);
    assert_eq!(
        (f.len(), &f[1]["cause"], &f[1]["prior"]),
        (2, &json!("request"), &json!(first))
    );
}
