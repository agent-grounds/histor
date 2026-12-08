//! The sender's answers to home's repair pages (§FS-replica.8 item 2,
//! §FS-replica.9 item 5): an id of the receipted range is served and hashes
//! to its id; one an erasure past the receipt withholds, an intent alone
//! included, is `gone`, also when the intent lands between two pages; one
//! named only past the receipt is a violation; a scope the sender refuses
//! answers `gone`; an object it cannot read is `gone` and ends the scope
//! with its fault; and a scope's pages name at most 4096 ids.

use std::collections::BTreeSet;
use std::fs;

use serde_json::{json, Value};

use crate::common::{append, append_record, object_path, sha256, WORK_A};
use crate::replica_hostile::violated;
use crate::replica_sender::*;

/// An origin whose captures of `bodies` were all sent and receipted. Their
/// ids and the bodies' object ids.
fn receipted(tag: &str, bodies: &[&[u8]]) -> (Origin, Vec<String>, Vec<String>) {
    let o = Origin::new(tag);
    let records: Vec<String> = bodies
        .iter()
        .map(|b| append(&o.vault, &[WORK_A], Some(b)))
        .collect();
    let objects = bodies
        .iter()
        .map(|b| format!("object:{}", sha256(b)))
        .collect();
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    let mut have = BTreeSet::new();
    for (i, r) in records.iter().enumerate() {
        p.unit(&o, &[(i as u64 + 1, r)], &mut have);
    }
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    (o, records, objects)
}

/// A session whose state frame opens the scope with repair pages.
fn repairing(o: &Origin, verdict: &str, head: Value) -> Peer {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    let mut v = state(&o.scope, verdict, head);
    v["repair"] = json!(true);
    p.send(STATE, &v);
    p
}

/// Ends the repair pages and the session; the scope's result.
fn closed(o: &Origin, mut p: Peer, exit: i32) -> Value {
    p.send(NEED, &json!({"ids": []}));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, exit);
    o.logged().remove(0)
}

/// An id of the receipted range is served, its plaintext hashing to its id;
/// after an intent alone erases another, past the receipt, that one is
/// `gone` in the next page, and never sent.
#[test]
fn a_receipted_id_is_served_and_one_a_new_intent_erases_is_gone() {
    let (o, records, objects) = receipted("repair-serve", &[b"repair one\n", b"repair two\n"]);
    let mut p = repairing(&o, "noop", head_of(2, &records[1]));
    p.send(NEED, &json!({ "ids": [objects[0]] }));
    assert!(matches!(p.answer(), Sent::Object(id, _) if id == objects[0]));
    let header = json!({"targets": [objects[1]], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header);
    p.send(NEED, &json!({ "ids": [objects[1]] }));
    assert_eq!(p.answer(), Sent::Gone(objects[1].clone()));
    let r = closed(&o, p, 0);
    assert_eq!((&r["status"], &r["code"]), (&json!("noop"), &Value::Null));
}

/// An intent alone past the receipt withholds its target from repair before
/// the session starts: `gone`, and the intent then goes home as a unit.
#[test]
fn an_intent_past_the_receipt_withholds_its_target_from_repair() {
    let (o, records, objects) = receipted("repair-intent", &[b"TOKEN=SYNTHETIC-REPAIR\n"]);
    let header = json!({"targets": [objects[0]], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    let i2 = append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header);
    let mut p = repairing(&o, "send", head_of(1, &records[0]));
    p.send(NEED, &json!({ "ids": [objects[0]] }));
    assert_eq!(p.answer(), Sent::Gone(objects[0].clone()));
    p.send(NEED, &json!({"ids": []}));
    p.unit(&o, &[(2, &i2)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(o.logged()[0]["status"], "sent");
}

/// An id that only a record past the receipt names is held bytes: asking
/// for it in a repair page ends the session.
#[test]
fn a_repair_of_an_id_named_past_the_receipt_is_a_violation() {
    let (o, records, _) = receipted("repair-past", &[b"repair kept\n"]);
    let later = b"TOKEN=SYNTHETIC-HELD\n";
    append(&o.vault, &[WORK_A], Some(later));
    let mut p = repairing(&o, "send", head_of(1, &records[0]));
    p.send(
        NEED,
        &json!({ "ids": [format!("object:{}", sha256(later))] }),
    );
    violated(&o, p, "TOKEN=SYNTHETIC-HELD");
}

/// A scope the sender judged regressed serves no byte: an id of its
/// receipted range is answered `gone`.
#[test]
fn a_refused_scope_answers_repair_ids_gone() {
    let (o, _, objects) = receipted("repair-refused", &[b"repair regressed\n"]);
    let mut p = repairing(&o, "send", Value::Null);
    p.send(NEED, &json!({ "ids": [objects[0]] }));
    assert_eq!(p.answer(), Sent::Gone(objects[0].clone()));
    let r = closed(&o, p, 1);
    assert_eq!(r["code"], "replica_home_regressed");
}

/// A receipted object hardlinked elsewhere, or deleted with no erasure, is
/// answered `gone` and ends the scope with its fault: reported, never
/// skipped.
#[test]
fn an_unreadable_repair_object_is_gone_and_ends_the_scope() {
    for (tag, case) in [
        ("link", json!({"case": "hardlink"})),
        ("missing", Value::Null),
    ] {
        let (o, records, objects) = receipted(&format!("repair-{tag}"), &[b"repair me\n"]);
        let file = object_path(&o.vault, &objects[0]);
        match tag {
            "link" => fs::hard_link(&file, o.env.dir.join("second-link")).unwrap(),
            _ => fs::remove_file(&file).unwrap(),
        }
        let mut p = repairing(&o, "noop", head_of(1, &records[0]));
        p.send(NEED, &json!({ "ids": [objects[0]] }));
        assert_eq!(p.answer(), Sent::Gone(objects[0].clone()));
        let r = closed(&o, p, 1);
        let code = if tag == "link" {
            "origin_file_refused"
        } else {
            "bytes_missing"
        };
        assert_eq!(
            (&r["status"], &r["code"], &r["detail"]),
            (&json!("refused"), &json!(code), &case),
            "{tag}"
        );
    }
}

/// A scope's repair pages name at most the repair list's 4096 ids: a home
/// that pages on past them, even for a refused scope that answers each
/// `gone`, ends the session.
#[test]
fn more_repair_ids_than_a_list_holds_is_a_violation() {
    let (o, _, _) = receipted("repair-endless", &[b"repair cap\n"]);
    let mut ids: Vec<String> = (0..4097u32)
        .map(|i| format!("object:{}", sha256(&i.to_be_bytes())))
        .collect();
    ids.sort();
    let last = ids.pop().unwrap();
    let mut p = repairing(&o, "send", Value::Null);
    p.send(NEED, &json!({ "ids": ids }));
    for id in &ids {
        assert_eq!(p.answer(), Sent::Gone(id.clone()));
    }
    p.send(NEED, &json!({ "ids": [last] }));
    violated(&o, p, "no marker");
}
