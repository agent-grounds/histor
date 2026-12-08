//! Home's refusal of a scope the sender left by `abort` before home's empty
//! page (§FS-replica.4 item 4): home sent it at an earlier answer of that
//! page, which the sender had not read, so it is the first frame the sender
//! reads after the scope's `next`, in the next scope or after `bye`. It is
//! no frame outside the protocol (§FS-replica.9 item 5), it ends that scope
//! with home's code in place of `held` but never in place of the sender's
//! own, and a unit left so is not restarted in the session
//! (§FS-replica.5 item 2).

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::{
    append, append_record, object_path, policy_for, read_record, record_path, sha256, WORK_A,
};
use crate::replica_sender::*;
use crate::replica_wire::isolated;

fn oid(bytes: &[u8]) -> String {
    format!("object:{}", sha256(bytes))
}

/// An intent alone, its bytes still on disk, erasing `target`.
fn intent(o: &Origin, target: &str) -> String {
    let header = json!({"targets": [target], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header)
}

/// A second scope `second` beside `o`'s, configured after it, with one
/// capture: its vault, its id and that record.
fn second(o: &Origin) -> (PathBuf, String, String) {
    let vault = o.env.init("second");
    let y1 = append(&vault, &[WORK_A], Some(b"second scope body\n"));
    let id = read_record(&vault, &y1)["scope"]
        .as_str()
        .unwrap()
        .to_string();
    let rows = [
        ("work", o.scope.as_str(), &o.vault),
        ("second", &id, &vault),
    ];
    o.configure(&rows.map(|(n, i, v)| (n, i, v.as_path())), "");
    (vault, id, y1)
}

/// Plays home for the second scope's one unit, from its record frame on.
fn second_unit(p: &mut Peer, (vault, id, y1): &(PathBuf, String, String)) {
    assert_eq!(p.record(), fs::read(record_path(vault, y1)).unwrap());
    let named = read_record(vault, y1)["objects"].clone();
    p.send(NEED, &json!({ "ids": named }));
    for _ in named.as_array().unwrap() {
        assert!(matches!(p.answer(), Sent::Object(..)));
    }
    p.send(NEED, &json!({"ids": []}));
    p.expect(COMMIT);
    let receipt = json!({"scope": id, "epoch": "1", "head": head_of(1, y1)});
    p.send(RECEIPT, &receipt);
}

/// Home's refusal of `scope` at an object header, as a spent day budget
/// refuses it.
fn budget(scope: &str) -> Value {
    json!({"scope": scope, "code": "budget_exceeded", "detail": null})
}

/// The `(status, code)` of a logged result.
fn ended(r: &Value) -> (&Value, &Value) {
    (&r["status"], &r["code"])
}

/// The unit's second object fails to read after home refused the scope at
/// the first one's header: the sender aborts, ends the scope with its own
/// `bytes_missing` and sends `next` unread. The next scope's first read,
/// past its record or in its repair pages, is home's refusal: it is kept,
/// the scope goes on, and the first keeps its own code.
#[test]
fn a_late_refusal_is_read_in_the_next_scope_and_keeps_the_sender_s_code() {
    for repair in [false, true] {
        let o = Origin::new("late-next-scope");
        let policy = policy_for(&o.vault, "capture").unwrap();
        let r1 = append(&o.vault, &[WORK_A], Some(b"first body\n"));
        // A body served before the policy, which home asks for as lost.
        let body = (0..)
            .map(|i| format!("late body {i}\n"))
            .find(|b| oid(b.as_bytes()) < policy)
            .unwrap();
        let r2 = append(&o.vault, &[WORK_A], Some(body.as_bytes()));
        fs::remove_file(object_path(&o.vault, &policy)).unwrap();
        let y = second(&o);
        let mut p = o.stdio(&[]);
        p.expect(HELLO);
        p.send(STATE, &state(&o.scope, "send", head_of(1, &r1)));
        let mut v = state(&y.1, "send", Value::Null);
        if repair {
            v = state(&y.1, "noop", head_of(1, &y.2));
            v["repair"] = json!(true);
        }
        p.send(STATE, &v);
        assert_eq!(p.record(), o.record_bytes(&r2));
        let b2 = oid(body.as_bytes());
        p.send(NEED, &json!({ "ids": [b2, policy] }));
        assert!(matches!(p.answer(), Sent::Object(id, _) if id == b2));
        p.send(REFUSED, &budget(&o.scope));
        p.expect(ABORT);
        p.expect(NEXT);
        match repair {
            true => p.send(NEED, &json!({"ids": []})),
            false => second_unit(&mut p, &y),
        }
        p.expect(NEXT);
        p.expect(BYE);
        assert_eq!(p.finish().0, 1, "repair: {repair}");
        let logged = o.logged();
        assert_eq!(
            ended(&logged[0]),
            (&json!("refused"), &json!("bytes_missing"))
        );
        let status = if repair { "noop" } else { "sent" };
        assert_eq!(ended(&logged[1]), (&json!(status), &Value::Null));
    }
}

/// A new erasure of the unit's second object lands while the sender is
/// still inside the first one's data, after home refused the scope at that
/// object's header: the unit is aborted and its scope `held`, which home's
/// late refusal then ends with home's code, whether the next scope reads it
/// or the sender does after `bye`. With no refusal the scope stays `held`.
/// It runs in a child of its own, so the megabyte it streams through the
/// test process does not count in the peak the bounded-memory tests read.
#[test]
fn a_late_refusal_ends_a_held_scope_with_home_s_code() {
    if !isolated("replica_late::a_late_refusal_ends_a_held_scope_with_home_s_code") {
        return;
    }
    for (refuse, next_scope) in [(true, true), (true, false), (false, true)] {
        let o = Origin::new("late-held");
        let policy = policy_for(&o.vault, "capture").unwrap();
        // A body past the pipe's buffer, served before the policy.
        let body = (0u32..)
            .map(|i| [vec![b'x'; (1 << 20) - 16], i.to_string().into_bytes()].concat())
            .find(|b| oid(b) < policy)
            .unwrap();
        let r1 = append(&o.vault, &[WORK_A], Some(&body));
        let y = next_scope.then(|| second(&o));
        let mut p = Peer::gated(o.command(&["--stdio"]));
        p.expect(HELLO);
        p.send(STATE, &state(&o.scope, "send", Value::Null));
        if let Some(y) = &y {
            p.send(STATE, &state(&y.1, "send", Value::Null));
        }
        assert_eq!(p.record(), o.record_bytes(&r1));
        p.send(NEED, &json!({ "ids": [oid(&body), policy] }));
        let size: usize = p.expect(OBJECT)["size"].as_str().unwrap().parse().unwrap();
        if refuse {
            p.send(REFUSED, &budget(&o.scope));
        }
        intent(&o, &policy);
        let mut got = 0;
        while got < size {
            let (kind, data) = p.next().unwrap();
            assert_eq!(kind, DATA);
            got += data.len();
        }
        p.expect(ABORT);
        p.expect(NEXT);
        if let Some(y) = &y {
            second_unit(&mut p, y);
            p.expect(NEXT);
        }
        p.expect(BYE);
        let case = format!("refuse: {refuse}, next scope: {next_scope}");
        assert_eq!(p.finish().0, i32::from(refuse), "{case}");
        let logged = o.logged();
        let x = match refuse {
            true => (&json!("refused"), &json!("budget_exceeded")),
            false => (&json!("held"), &Value::Null),
        };
        assert_eq!(ended(&logged[0]), x, "{case}");
        assert_eq!(logged[0]["erased_in_flight"], json!(1), "{case}");
        if y.is_some() {
            assert_eq!(ended(&logged[1]), (&json!("sent"), &Value::Null), "{case}");
        }
    }
}

/// An intent that lands before an object and names an object the unit
/// already erases leaves the unit as it was, inside the offer; aborted
/// before home's empty page, it is still not restarted in the session, and
/// the scope's next frame is its `next`.
#[test]
fn a_unit_aborted_before_home_s_empty_page_is_not_restarted() {
    let o = Origin::new("late-no-restart");
    let policy = policy_for(&o.vault, "capture").unwrap();
    let secret = b"TOKEN=SYNTHETIC-ERASED-TWICE\n";
    let x = oid(secret);
    let r1 = append(&o.vault, &[WORK_A], Some(secret));
    intent(&o, &x);
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    assert_eq!(p.record(), o.record_bytes(&r1));
    intent(&o, &x);
    let mut ids = [x.clone(), policy];
    ids.sort();
    p.send(NEED, &json!({ "ids": ids }));
    let mut frame = p.next().unwrap().0;
    if frame == GONE {
        frame = p.next().unwrap().0;
    }
    assert_eq!(frame, ABORT);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let r = o.logged().remove(0);
    assert_eq!(ended(&r), (&json!("held"), &Value::Null));
    assert_eq!(
        (&r["erased_in_flight"], &r["receipt"]),
        (&json!(1), &Value::Null)
    );
}
