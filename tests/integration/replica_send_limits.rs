//! The limits a unit is sized against (§FS-replica.5 item 4): home's state
//! frame lowers each, and a unit past one is `unit_too_large` before any
//! record frame, on every run; only the bytes the unit brings count. Then
//! what the sender finds in its own records before it offers: a rewritten
//! origin (§FS-replica.9 item 4) and a state file it cannot read (item 6).

use std::collections::BTreeSet;
use std::fs;

use serde_json::{json, Value};

use crate::common::{
    append, append_record, canonical, head, set_head, sha256, write_record, WORK_A, WORK_B,
};
use crate::replica_sender::*;

/// One session whose state frame sets `key` to `value`, in which the scope
/// must end before its first record frame: its result.
fn limited(o: &Origin, key: &str, value: &str) -> Value {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    let mut v = state(&o.scope, "send", Value::Null);
    v[key] = json!(value);
    p.send(STATE, &v);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    o.logged().remove(0)
}

/// A state frame's record, object or session limit below the sender's own
/// ends the scope with that limit, before any record frame, on each run.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn home_s_lower_limits_are_checked_before_any_record() {
    let o = Origin::new("limits-home");
    append(&o.vault, &[WORK_A], Some(&vec![7u8; 4000]));
    for (key, value, limit) in [
        ("max_record_bytes", "100", "record"),
        ("max_object_bytes", "1000", "object"),
        ("session_bytes", "3000", "unit"),
    ] {
        for _ in 0..2 {
            let r = limited(&o, key, value);
            assert_eq!(
                (&r["status"], &r["code"], &r["detail"]),
                (
                    &json!("refused"),
                    &json!("unit_too_large"),
                    &json!({ "limit": limit })
                ),
                "{key}"
            );
            assert_eq!(r["units"], json!(0));
        }
    }
}

/// A unit whose records leave less of the session than its object's first
/// compressed block is `unit_too_large` for the unit, on each run: the
/// decode stops at what is left, and a frame cut there is not a mismatch.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_object_past_a_session_s_small_remainder_is_too_large_for_the_unit() {
    let o = Origin::new("limits-left");
    // Sixteen letters, one block that compresses to some 32 KiB.
    let mut x = 7u64;
    let body: Vec<u8> = (0..64 << 10)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            b'a' + (x & 15) as u8
        })
        .collect();
    let r1 = append(&o.vault, &[WORK_A], Some(&body));
    let session = (o.record_bytes(&r1).len() + 2000).to_string();
    for _ in 0..2 {
        let r = limited(&o, "session_bytes", &session);
        assert_eq!(
            (&r["status"], &r["code"], &r["detail"]),
            (
                &json!("refused"),
                &json!("unit_too_large"),
                &json!({"limit": "unit"})
            )
        );
    }
}

/// A capture that names an object an earlier unit brought home sizes only
/// what is new: it fits a session smaller than all it names. Home that
/// has lost the old object asks for it, and it is sized then, against
/// what is left of the session: past it, the unit is aborted.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn only_the_bytes_a_unit_brings_count_against_the_session() {
    let o = Origin::new("limits-held");
    let old = vec![3u8; 20_000];
    let r1 = append(&o.vault, &[WORK_A], Some(&old));
    let mut have = BTreeSet::new();
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut have);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let x = format!("object:{}", sha256(&old));
    let y = crate::common::put_object(&o.vault, b"a small new body\n");
    let r2 = append_record(
        &o.vault,
        "capture",
        &[WORK_A],
        None,
        Some(&y),
        &[&x],
        Value::Null,
    );
    let small = |p: &mut Peer| {
        p.expect(HELLO);
        let mut v = state(&o.scope, "send", head_of(1, &r1));
        v["session_bytes"] = json!("10000");
        p.send(STATE, &v);
    };

    let mut p = o.stdio(&[]);
    small(&mut p);
    let mut headers = Vec::new();
    assert_eq!(p.record(), o.record_bytes(&r2));
    let asked: BTreeSet<&String> = [&x, &y].into_iter().collect();
    p.send(NEED, &json!({ "ids": asked }));
    loop {
        match p.next().expect("the sender ended inside the unit") {
            (OBJECT, h) => headers.push(serde_json::from_slice::<Value>(&h).unwrap()["id"].clone()),
            (DATA, _) => {}
            (k, _) => break assert_eq!(k, ABORT),
        }
    }
    assert!(
        !headers.contains(&json!(x)),
        "the lost object sent no header"
    );
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["code"], &r["detail"]),
        (&json!("unit_too_large"), &json!({"limit": "unit"}))
    );

    let mut p = o.stdio(&[]);
    small(&mut p);
    let answers = p.unit(&o, &[(2, &r2)], &mut have);
    assert_eq!(answers.len(), 1, "home asks for the new body alone");
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(o.logged()[0]["status"], "sent");
}

/// The scope's result of a session in which home answers `verdict` at
/// `home` and the sender sends no record.
fn nothing_sent(o: &Origin, verdict: &str, home: Value) -> Value {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, verdict, home));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    o.logged().remove(0)
}

/// A receipt the origin's chain no longer holds is `origin_rewritten`,
/// `truncated` for a shorter chain and null for a fork, with no record
/// sent; a `HEAD` moved to a fork inside a unit aborts it the same way, and
/// that code sticks too.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_rewritten_origin_is_origin_rewritten() {
    let o = Origin::new("limits-truncated");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    let genesis = crate::common::read_record(&o.vault, &r1)["parent"].clone();
    // Inside unit 2, `HEAD` moves to a sibling of r2: the unit is aborted.
    assert_eq!(p.record(), o.record_bytes(&r2));
    let fork = write_record(&o.vault, &r1, &[WORK_A], None);
    set_head(&o.vault, &fork);
    p.send(NEED, &json!({"ids": []}));
    p.expect(ABORT);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["detail"]),
        (&json!("rewritten"), &Value::Null)
    );
    assert_eq!(o.stored()["receipt"], head_of(1, &r1));
    // It sticks like one found before the transport (§FS-replica.9 item 4):
    // with `HEAD` back on the observed chain, the scope is still rewritten.
    assert_eq!(o.stored()["sticky"], json!({"code": "origin_rewritten"}));
    set_head(&o.vault, &r2);
    let (code, hello, r) = crate::replica_hold::quiet(&o, "noop", head_of(1, &r1));
    let sticky = json!({"code": "origin_rewritten", "fault": null});
    assert_eq!(
        (code, &r["code"], &hello["sticky"]),
        (1, &sticky["code"], &sticky)
    );

    set_head(&o.vault, genesis.as_str().unwrap());
    let r = nothing_sent(&o, "noop", head_of(1, &r1));
    assert_eq!(
        (&r["status"], &r["code"], &r["detail"]),
        (
            &json!("rewritten"),
            &json!("origin_rewritten"),
            &json!("truncated")
        )
    );
    let sibling = write_record(&o.vault, genesis.as_str().unwrap(), &[WORK_B], None);
    set_head(&o.vault, &sibling);
    assert_ne!(head(&o.vault), r1);
    let r = nothing_sent(&o, "noop", head_of(1, &r1));
    assert_eq!(
        (&r["status"], &r["code"], &r["detail"]),
        (
            &json!("rewritten"),
            &json!("origin_rewritten"),
            &Value::Null
        )
    );
}

/// A scope state file that does not decode, or that has a second link, is
/// `io_failed`: the scope is not offered, and the run exits 1.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_unreadable_state_file_is_io_failed_and_not_offered() {
    for case in ["garbage", "hardlink"] {
        let o = Origin::new(&format!("limits-state-{case}"));
        append(&o.vault, &[WORK_A], Some(b"body\n"));
        let dir = o.state.join("scopes").join(&o.scope);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("state.json");
        match case {
            "garbage" => fs::write(&file, b"{\"schema\":").unwrap(),
            _ => {
                let state = json!({"schema": "histor.sender-state.v1", "epoch": "1",
                                   "receipt": null, "sticky": null, "intents": [], "echo": [],
                                   "rejected": [],
                                   "capacity": {"record_bytes": "0", "policy": null}});
                fs::write(&file, canonical(&state)).unwrap();
                fs::hard_link(&file, o.env.dir.join("state-link")).unwrap();
            }
        }
        let mut p = o.stdio(&[]);
        assert_eq!(p.expect(HELLO)["scopes"], json!([]), "{case}");
        p.expect(BYE);
        assert_eq!(p.finish().0, 1, "{case}");
        let r = o.logged().remove(0);
        assert_eq!(
            (&r["status"], &r["code"]),
            (&json!("failed"), &json!("io_failed")),
            "{case}"
        );
    }
}
