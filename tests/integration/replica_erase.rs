//! Erasures that land while a session runs (§FS-replica.5 item 2): `HEAD`
//! is read again before each object, before a unit's pre-pass and before
//! `commit`, so a new intent aborts or defers the unit it reaches and is
//! counted in `erased_in_flight`, never reported as `bytes_missing`; and an
//! object answered `gone` may be asked again by a later record of its unit,
//! never by the same record (§FS-replica.9 item 5).

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::common::{append, append_record, sha256, WORK_A};
use crate::replica_hostile::forbidden;
use crate::replica_sender::*;

/// An intent alone, its bytes still on disk, erasing `target`.
fn intent(o: &Origin, target: &str) -> String {
    let header = json!({"targets": [target], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header)
}

/// `histor erase`: the intent, the bytes deleted, then the completion.
fn erase(o: &Origin, target: &str) {
    assert_eq!(o.env.histor(&["reindex"]).code, 0);
    let e = o
        .env
        .histor(&["--json", "erase", target, "--reason", "synthetic"]);
    assert_eq!(e.code, 0, "{}", String::from_utf8_lossy(&e.stderr));
}

/// The one result of a session that ended with `next` and `bye`.
fn ended(p: Peer, o: &Origin, exit: i32) -> Value {
    let mut p = p;
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, exit);
    o.logged().remove(0)
}

/// An intent that lands after a record frame, its bytes still present,
/// aborts the unit before a byte of the object is sent: the `HEAD` read
/// before the object finds it. The scope is held, with no receipt.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_new_intent_before_an_object_aborts_with_no_byte_sent() {
    let o = Origin::new("erase-before-object");
    let secret = b"TOKEN=SYNTHETIC-BEFORE-OBJECT\n";
    let x = format!("object:{}", sha256(secret));
    append(&o.vault, &[WORK_A], Some(secret));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    intent(&o, &x);
    p.send(NEED, &json!({ "ids": [x] }));
    p.expect(ABORT);
    let r = ended(p, &o, 0);
    assert_eq!(
        (&r["status"], &r["erased_in_flight"], &r["receipt"]),
        (&json!("held"), &json!(1), &Value::Null)
    );
}

/// An erasure that lands while home admits a unit, or before the first,
/// deletes bytes a later unit names: `HEAD` is read again before that
/// unit's pre-pass, so the unit waits, counted in `erased_in_flight`, and
/// the scope is never `bytes_missing`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_erasure_between_units_defers_the_next_unit() {
    let o = Origin::new("erase-between");
    let r1 = append(&o.vault, &[WORK_A], Some(b"kept body\n"));
    let secret = b"TOKEN=SYNTHETIC-BETWEEN\n";
    let x = format!("object:{}", sha256(secret));
    append(&o.vault, &[WORK_A], Some(secret));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    assert_eq!(p.record(), o.record_bytes(&r1));
    let named = crate::common::read_record(&o.vault, &r1)["objects"].clone();
    p.send(NEED, &json!({ "ids": named }));
    for _ in named.as_array().unwrap() {
        assert!(matches!(p.answer(), Sent::Object(..)));
    }
    p.send(NEED, &json!({"ids": []}));
    p.expect(COMMIT);
    erase(&o, &x);
    let receipt = json!({"scope": o.scope, "epoch": "1", "head": head_of(1, &r1)});
    p.send(RECEIPT, &receipt);
    let r = ended(p, &o, 0);
    assert_eq!(
        (
            &r["status"],
            &r["code"],
            &r["units"],
            &r["erased_in_flight"]
        ),
        (&json!("sent"), &Value::Null, &json!(1), &json!(1))
    );

    let o = Origin::new("erase-before-first");
    let secret = b"TOKEN=SYNTHETIC-BEFORE-FIRST\n";
    let x = format!("object:{}", sha256(secret));
    append(&o.vault, &[WORK_A], Some(secret));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    erase(&o, &x);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    let r = ended(p, &o, 0);
    assert_eq!(
        (&r["status"], &r["code"], &r["erased_in_flight"]),
        (&json!("held"), &Value::Null, &json!(1))
    );
}

/// Two captures name one object, which an intent after them erases: the
/// unit runs through the intent, and home, which stages nothing for a
/// `gone`, asks for the object after each record. Both are answered `gone`
/// and the unit commits.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_later_record_asks_again_for_an_object_answered_gone() {
    let o = Origin::new("erase-asked-twice");
    let secret = b"TOKEN=SYNTHETIC-TWICE\n";
    let x = format!("object:{}", sha256(secret));
    let r1 = append(&o.vault, &[WORK_A], Some(secret));
    let r2 = append(&o.vault, &[WORK_A], Some(secret));
    let i3 = intent(&o, &x);
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    let unit = [(1, r1.as_str()), (2, &r2), (3, &i3)];
    let answers = p.unit(&o, &unit, &mut BTreeSet::new());
    let gone = answers.iter().filter(|a| **a == Sent::Gone(x.clone()));
    assert_eq!(gone.count(), 2, "{answers:?}");
    let r = ended(p, &o, 0);
    assert_eq!((&r["status"], &r["units"]), (&json!("sent"), &json!(1)));
    assert_eq!(o.stored()["receipt"], head_of(3, &i3));
}

/// One record's pages name an id once: the first record asking again for
/// the object its unit's intent erases, answered `gone`, is a request the
/// sender forbids and a fault of the organization, and no receipt is
/// stored. §FS-replica.9 item 5 §FS-replica.13 item 6
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_same_record_asking_again_for_an_object_answered_gone_is_forbidden() {
    let o = Origin::new("erase-asked-again");
    let secret = b"TOKEN=SYNTHETIC-ASKED-AGAIN\n";
    let x = format!("object:{}", sha256(secret));
    append(&o.vault, &[WORK_A], Some(secret));
    append(&o.vault, &[WORK_A], Some(secret));
    intent(&o, &x);
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    p.send(NEED, &json!({ "ids": [x] }));
    assert_eq!(p.answer(), Sent::Gone(x.clone()));
    p.send(NEED, &json!({ "ids": [x] }));
    forbidden(&o, p, "TOKEN=SYNTHETIC-ASKED-AGAIN");
    let state = o.state.join("scopes").join(&o.scope).join("state.json");
    assert!(!state.exists(), "no receipt was stored");
}
