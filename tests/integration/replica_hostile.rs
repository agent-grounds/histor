//! A home that misbehaves (§FS-replica.9 items 5 and 8): a need outside the
//! unit, a repair of an erased object, an oversized frame or a frame with a
//! field the protocol does not have each end the session with nothing more
//! sent, and nothing home wrote reaches the sender's output. An erasure
//! that lands between an object and `commit` aborts the unit
//! (§FS-replica.5 item 2).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::common::{append, sha256, WORK_A};
use crate::replica_sender::*;

/// Ends a session home broke with a frame outside the protocol: the sender
/// sends nothing more and exits 1 with `replica_refused`, the scope's
/// result names the violation, `marker` appears in nothing the sender
/// wrote, and no fault is recorded.
pub fn violated(o: &Origin, p: Peer, marker: &str) {
    broken(o, p, marker);
    assert_eq!(faults(o), Vec::<Value>::new(), "a frame alone is no fault");
}

/// Ends a session in which home asked for what §FS-replica.9 item 5
/// forbids: a violation that also records one fault of the organization,
/// a request in this scope at epoch 1. §FS-replica.13 item 6
pub fn forbidden(o: &Origin, p: Peer, marker: &str) {
    broken(o, p, marker);
    let f = faults(o);
    assert_eq!(f.len(), 1, "{f:?}");
    let entry = (
        &f[0]["cause"],
        &f[0]["scope"],
        &f[0]["epoch"],
        &f[0]["prior"],
    );
    let want = (json!("request"), json!(o.scope), json!("1"), Value::Null);
    assert_eq!(entry, (&want.0, &want.1, &want.2, &want.3));
}

/// The organization's fault entries; none while it is not sticky.
pub fn faults(o: &Origin) -> Vec<Value> {
    fs::read(o.state.join("faults.json"))
        .map_or(Vec::new(), |b| serde_json::from_slice(&b).unwrap())
}

fn broken(o: &Origin, mut p: Peer, marker: &str) {
    assert!(p.next().is_none(), "nothing is sent after a violation");
    let (code, err) = p.finish();
    assert_eq!(code, 1);
    let e: Value = serde_json::from_slice(&err).unwrap();
    assert_eq!(e["code"], "replica_refused");
    assert!(!String::from_utf8_lossy(&err).contains(marker));
    let r = &o.logged()[0];
    assert_eq!(
        (&r["code"], &r["detail"]),
        (&json!("replica_refused"), &json!("protocol_violation"))
    );
    assert!(
        !contains(&o.state, marker.as_bytes()),
        "the state directory holds no byte of home's"
    );
}

fn contains(dir: &Path, needle: &[u8]) -> bool {
    fs::read_dir(dir).unwrap().flatten().any(|e| {
        let p = e.path();
        match p.is_dir() {
            true => contains(&p, needle),
            false => fs::read(&p)
                .unwrap()
                .windows(needle.len())
                .any(|w| w == needle),
        }
    })
}

fn started(o: &Origin) -> Peer {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p
}

/// A need for an object the unit does not name, an oversized frame and a
/// state frame with a `message` field each end the session. The need is a
/// request the sender forbids, so it also makes the organization sticky
/// (§FS-replica.13 item 6); the other two are frames outside the protocol
/// and make it nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_misbehaving_home_ends_the_session_with_nothing_sent() {
    let o = Origin::new("hostile-need");
    append(&o.vault, &[WORK_A], Some(b"in the unit\n"));
    let mut p = started(&o);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    let marker = "HOME-MESSAGE-MARKER-41c9";
    let outside = format!("object:{}", sha256(marker.as_bytes()));
    p.send(NEED, &json!({ "ids": [outside] }));
    forbidden(&o, p, marker);

    let o = Origin::new("hostile-frames");
    append(&o.vault, &[WORK_A], Some(b"in the unit\n"));
    let mut p = started(&o);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    let mut big = ((1u32 << 20) + 1).to_be_bytes().to_vec();
    big.push(NEED);
    big.extend_from_slice(marker.as_bytes());
    p.raw(&big);
    violated(&o, p, marker);

    let mut p = started(&o);
    let mut v = state(&o.scope, "send", Value::Null);
    v["message"] = json!(marker);
    p.send(STATE, &v);
    violated(&o, p, marker);
}

/// An erasure between an object and `commit` aborts the unit: no receipt,
/// `erased_in_flight` 1, and the scope is held, since the intent lies past
/// the offer. The next run's one unit carries the intent and its
/// completion and answers the erased object `gone`; a later repair of it
/// is a violation.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_erasure_in_flight_aborts_the_unit_and_the_next_carries_it() {
    let o = Origin::new("hostile-erase");
    let secret = b"TOKEN=SYNTHETIC-IN-FLIGHT\n";
    let x = format!("object:{}", sha256(secret));
    let r1 = append(&o.vault, &[WORK_A], Some(secret));
    assert_eq!(o.env.histor(&["reindex"]).code, 0);
    let mut p = started(&o);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    assert_eq!(p.record(), o.record_bytes(&r1));
    p.send(NEED, &json!({ "ids": [x] }));
    assert!(matches!(p.answer(), Sent::Object(..)));
    let e = o
        .env
        .histor(&["--json", "erase", &x, "--reason", "synthetic"]);
    assert_eq!(e.code, 0, "{}", String::from_utf8_lossy(&e.stderr));
    let complete = e.json()["record"].as_str().unwrap().to_string();
    p.send(NEED, &json!({"ids": []}));
    p.expect(ABORT);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let r = &o.logged()[0];
    assert_eq!(
        (&r["status"], &r["erased_in_flight"]),
        (&json!("held"), &json!(1))
    );
    assert_eq!((&r["receipt"], &r["units"]), (&Value::Null, &json!(0)));
    assert!(
        !o.state
            .join("scopes")
            .join(&o.scope)
            .join("state.json")
            .exists(),
        "no receipt was stored"
    );

    let chain = crate::common::read_record(&o.vault, &complete);
    let intent = chain["erasure"]["intent"].as_str().unwrap().to_string();
    let mut p = started(&o);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    let unit = [(1, r1.as_str()), (2, &intent), (3, &complete)];
    let answers = p.unit(&o, &unit, &mut BTreeSet::new());
    assert!(answers.contains(&Sent::Gone(x.clone())), "{answers:?}");
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(o.stored()["receipt"], head_of(3, &complete));

    let mut p = started(&o);
    let mut v = state(&o.scope, "noop", head_of(3, &complete));
    v["repair"] = json!(true);
    p.send(STATE, &v);
    p.send(NEED, &json!({ "ids": [x] }));
    forbidden(&o, p, "TOKEN=SYNTHETIC");
}

/// §FS-replica.9 item 6 §FS-replica.14 item 5: a sender killed at any step
/// of a unit's end leaves no torn state, and the next run, told home's
/// head, sends no record twice: a unit home committed is taken up as a
/// lost receipt, one it never saw is sent again.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_sender_killed_at_any_step_resumes_with_no_duplicate() {
    for point in [
        "send.between_object_and_commit",
        "send.after_commit_before_receipt_read",
        "send.after_receipt_read_before_state",
        "send.mid_state_rename",
    ] {
        let o = Origin::new("hostile-crash");
        let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
        let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
        let mut cmd = o.command(&["--stdio"]);
        cmd.env("HISTOR_FAILPOINT", point);
        let mut p = Peer::spawn(cmd);
        p.expect(HELLO);
        p.send(STATE, &state(&o.scope, "send", Value::Null));
        let committed = point != "send.between_object_and_commit";
        let mut have = BTreeSet::new();
        match committed {
            true => drop(p.unit(&o, &[(1, &r1)], &mut have)),
            false => {
                assert_eq!(p.record(), o.record_bytes(&r1));
                p.send(NEED, &json!({"ids": []}));
            }
        }
        p.aborted();
        let state_file = o.state.join("scopes").join(&o.scope).join("state.json");
        assert!(!state_file.exists(), "{point}: no state was stored");

        let mut p = started(&o);
        let home = if committed {
            head_of(1, &r1)
        } else {
            Value::Null
        };
        p.send(STATE, &state(&o.scope, "send", home));
        if !committed {
            p.unit(&o, &[(1, &r1)], &mut have);
        }
        p.unit(&o, &[(2, &r2)], &mut have);
        p.expect(NEXT);
        p.expect(BYE);
        assert_eq!(p.finish().0, 0, "{point}");
        assert_eq!(o.stored()["receipt"], head_of(2, &r2), "{point}");
    }
}

/// §FS-replica.5 item 6 §FS-replica.14 item 5: with unit 1's receipt
/// stored, a sender killed at any step of unit 2 leaves that receipt
/// decodable, and the next run resumes from it, or from home's head when
/// home committed unit 2, with no record sent twice.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_crash_in_the_second_unit_keeps_the_first_receipt() {
    for point in [
        "send.between_object_and_commit",
        "send.after_commit_before_receipt_read",
        "send.after_receipt_read_before_state",
        "send.mid_state_rename",
    ] {
        let o = Origin::new("hostile-crash-two");
        let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
        let mut have = BTreeSet::new();
        let mut p = started(&o);
        p.send(STATE, &state(&o.scope, "send", Value::Null));
        p.unit(&o, &[(1, &r1)], &mut have);
        p.expect(NEXT);
        p.expect(BYE);
        assert_eq!(p.finish().0, 0);
        let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
        let mut cmd = o.command(&["--stdio"]);
        cmd.env("HISTOR_FAILPOINT", point);
        let mut p = Peer::spawn(cmd);
        p.expect(HELLO);
        p.send(STATE, &state(&o.scope, "send", head_of(1, &r1)));
        let committed = point != "send.between_object_and_commit";
        match committed {
            true => drop(p.unit(&o, &[(2, &r2)], &mut have.clone())),
            false => {
                assert_eq!(p.record(), o.record_bytes(&r2));
                p.send(NEED, &json!({"ids": []}));
            }
        }
        p.aborted();
        assert_eq!(o.stored()["receipt"], head_of(1, &r1), "{point}");

        let mut p = started(&o);
        let home = if committed {
            head_of(2, &r2)
        } else {
            head_of(1, &r1)
        };
        p.send(
            STATE,
            &state(&o.scope, if committed { "noop" } else { "send" }, home),
        );
        if !committed {
            p.unit(&o, &[(2, &r2)], &mut have);
        }
        p.expect(NEXT);
        p.expect(BYE);
        assert_eq!(p.finish().0, 0, "{point}");
        assert_eq!(o.stored()["receipt"], head_of(2, &r2), "{point}");
    }
}
