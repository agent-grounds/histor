//! What bounds an admission: a buffer swapped or changed before its
//! re-stage, a stalled peer, a held lock, the record, object, session and
//! day limits, a full device or quota, and the bounded exposure of a
//! re-staged unit that is then refused. Each refusal leaves the vault's
//! records and objects as they were and `incoming` empty. Only a
//! `failpoints` build reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs::{self, File};
use std::io::Read;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::sha256;
use crate::replica_chain::{enroll, objects, oid, scope, Chain, Limits, LIMITS, POLICY};
use crate::replica_peer::{frame, offered, Home};
use crate::replica_wire::{
    armed, buffer, buffers, bye, held, ledger, paused, receipt, refused, resume, sessions_left,
    unchanged, vault, Peer, COMMIT, NEED, OBJECT, RECORD,
};

const KINDS: [&str; 1] = ["capture"];

/// A home with scope `a` enrolled under `l`, and its chain.
fn home(tag: &str, l: Limits) -> (Home, String, Chain) {
    let h = Home::new(tag);
    let a = scope('a');
    enroll(&h, &[&a], l);
    let c = Chain::new(&a);
    (h, a, c)
}

/// What a refusal of a scope's first unit leaves: no vault, no buffer and
/// no session directory. §FS-replica.14 item 5 §FS-replica.6 item 7
fn untouched(h: &Home, a: &str) {
    unchanged(h, a, &[]);
    assert_eq!(sessions_left(h), 0);
}

/// §FS-replica.3 item 3 §FS-replica.6 item 6: a buffer swapped for a FIFO
/// or a symlink, or changed, after it was hashed is refused at its re-stage
/// `object_mismatch`, at once, and nothing is admitted.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_buffer_swapped_or_changed_before_its_restage_is_refused() {
    for case in ["fifo", "symlink", "changed"] {
        let (h, a, mut c) = home(&format!("rx-swap-{case}"), LIMITS);
        let x = vec![b'x'; 1000];
        let r1 = c.capture(&[&oid(&x)]);
        let (mut cmd, pause) = armed(&h, "receive.after_buffer=pause");
        let mut p = Peer::start(&mut cmd);
        p.hello(vec![offered(&a, c.offer(), &KINDS)]);
        p.raw(&frame(RECORD, &r1));
        assert_eq!(p.recv().unwrap().0, NEED);
        p.object(&oid(&x), &x, 300);
        paused(&pause, "receive.after_buffer");
        let b = buffer(&h, &a, 0);
        match case {
            "fifo" => {
                fs::remove_file(&b).unwrap();
                assert!(std::process::Command::new("mkfifo")
                    .arg(&b)
                    .status()
                    .unwrap()
                    .success());
            }
            "symlink" => {
                let decoy = h.env.dir.join("decoy");
                fs::write(&decoy, &x).unwrap();
                fs::remove_file(&b).unwrap();
                std::os::unix::fs::symlink(&decoy, &b).unwrap();
            }
            _ => fs::write(&b, vec![b'y'; 1000]).unwrap(),
        }
        resume(&pause, "receive.after_buffer");
        p.object(&oid(POLICY), POLICY, 1 << 20);
        assert_eq!(p.recv().unwrap().1["ids"], json!([]));
        let t = Instant::now();
        assert_eq!(refused(&p.commit()), "object_mismatch", "{case}");
        assert!(t.elapsed() < Duration::from_secs(5), "{case}");
        p.next();
        bye(p);
        untouched(&h, &a);
    }
}

/// §FS-replica.13 item 1: a peer that stops inside an object is cut once
/// the stall passes: the sessions ledger says `transport_failed`, the
/// process exits 1 with that envelope, and its buffers are gone.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_stalled_peer_is_cut() {
    let (h, a, mut c) = home("rx-stall", LIMITS);
    let x = vec![b'x'; 1000];
    let r1 = c.capture(&[&oid(&x)]);
    let (mut cmd, _) = armed(&h, "timers=100");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.raw(&frame(RECORD, &r1));
    assert_eq!(p.recv().unwrap().0, NEED);
    p.send(OBJECT, &json!({"id": oid(&x), "size": "1000"}));
    p.raw(&frame(0x0d, &x[..10]));
    let (code, err) = p.exit_within(Duration::from_secs(20));
    assert_eq!(code, Some(1), "{err}");
    let env: Value = serde_json::from_str(&err).unwrap();
    assert_eq!(env["code"], "transport_failed");
    let cut = ledger(&h)
        .into_iter()
        .filter(|l| l["code"] == "transport_failed")
        .count();
    assert_eq!(cut, 1);
    untouched(&h, &a);
}

/// §FS-replica.13 item 1 §FS-replica.6 item 6: a vault lock held past the
/// bounded wait refuses the unit `lock_failed` and the session goes on.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_held_vault_lock_refuses_the_unit() {
    let (h, a, mut c) = home("rx-lock", LIMITS);
    let r1 = c.capture(&[]);
    let r2 = c.capture(&[]);
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(
        &a,
        Some((1, &crate::replica_chain::rid(&r1))),
        &KINDS,
    )]);
    assert_eq!(receipt(&p.unit(&[&r1], &objects(&[POLICY]))).0, 1);
    p.next();
    bye(p);
    let before = held(&vault(&h, &a));
    let lock = File::open(vault(&h, &a).join("lock")).unwrap();
    lock.lock().unwrap();
    let (mut cmd, _) = armed(&h, "timers=100");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(refused(&p.unit(&[&r2], &objects(&[POLICY]))), "lock_failed");
    p.next();
    bye(p);
    drop(lock);
    unchanged(&h, &a, &before);
    assert_eq!(sessions_left(&h), 0);
}

/// §FS-replica.7 item 2 §FS-replica.6 item 1: a unit's largest record at
/// 40% of the session's `max_record_bytes` is `half: false`, at 50% `half:
/// true`; one byte over it is refused from its header, before its payload,
/// with `limit: record`, and the session exits 1.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn half_marks_a_record_of_half_the_cap_and_one_byte_over_is_refused() {
    let len = Chain::new(&scope('a')).capture(&[]).len() as u64;
    for (cap, half) in [((5 * len).div_ceil(2), false), (2 * len, true)] {
        let (h, a, mut c) = home(
            "rx-half",
            Limits {
                record: cap,
                ..LIMITS
            },
        );
        let r1 = c.capture(&[]);
        let mut p = Peer::start(&mut h.command(&[]));
        p.hello(vec![offered(&a, c.offer(), &KINDS)]);
        assert_eq!(receipt(&p.unit(&[&r1], &objects(&[POLICY]))).0, 1);
        p.next();
        bye(p);
        let units: Vec<Value> = ledger(&h)
            .into_iter()
            .filter(|l| l["event"] == "unit")
            .collect();
        assert_eq!(units[0]["record_bytes"], json!(len.to_string()));
        assert_eq!(units[0]["half"], json!(half), "{cap}");
    }
    let (h, a, mut c) = home(
        "rx-over",
        Limits {
            record: len - 1,
            ..LIMITS
        },
    );
    let r1 = c.capture(&[]);
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.raw(&frame(RECORD, &r1)[..5]);
    let f = p.recv().unwrap();
    assert_eq!(
        (refused(&f), &f.1["detail"]),
        ("unit_too_large", &json!({"limit": "record"}))
    );
    let (code, _, err) = p.finish();
    assert_eq!(code, 1, "{err}");
    untouched(&h, &a);
}

/// Sends the unit of one capture of `x` and returns home's answer.
fn send(p: &mut Peer, c: &mut Chain, x: &[u8]) -> (u8, Value) {
    let r = c.capture(&[&oid(x)]);
    p.unit(&[&r], &objects(&[x, POLICY]))
}

/// §FS-replica.6 item 4 §FS-replica.13 item 2: an object over its cap is
/// refused from its header, before any data; the session's and the day's
/// bytes and the day's records are each a budget the next unit exceeds.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn each_object_is_held_to_its_cap_and_each_unit_to_the_budgets() {
    let (h, a, mut c) = home(
        "rx-object",
        Limits {
            object: 100,
            ..LIMITS
        },
    );
    let x = vec![b'x'; 101];
    let r1 = c.capture(&[&oid(&x)]);
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.raw(&frame(RECORD, &r1));
    assert_eq!(p.recv().unwrap().0, NEED);
    p.send(OBJECT, &json!({"id": oid(&x), "size": "101"}));
    let f = p.recv().unwrap();
    assert_eq!(
        (refused(&f), &f.1["detail"]),
        ("unit_too_large", &json!({"limit": "object"}))
    );
    assert!(buffers(&h).is_empty(), "nothing buffered of it");
    p.next();
    bye(p);
    untouched(&h, &a);

    let budgets = [
        Limits {
            session: 1500,
            ..LIMITS
        },
        Limits {
            day_bytes: 1500,
            ..LIMITS
        },
        Limits {
            day_records: 1,
            ..LIMITS
        },
    ];
    for (i, l) in budgets.into_iter().enumerate() {
        let (h, a, mut c) = home(&format!("rx-budget-{i}"), l);
        let mut p = Peer::start(&mut h.command(&[]));
        p.hello(vec![offered(
            &a,
            Some((3, &format!("record:{}", "0".repeat(64)))),
            &KINDS,
        )]);
        assert_eq!(receipt(&send(&mut p, &mut c, &[b'1'; 600])).0, 1);
        let first = held(&vault(&h, &a));
        if i == 0 {
            let f = send(&mut p, &mut c, &[b'2'; 600]);
            assert_eq!(refused(&f), "budget_exceeded");
            unchanged(&h, &a, &first);
            p.next();
            bye(p);
            continue;
        }
        p.next();
        bye(p);
        let mut p = Peer::start(&mut h.command(&[]));
        p.hello(vec![offered(
            &a,
            Some((3, &format!("record:{}", "0".repeat(64)))),
            &KINDS,
        )]);
        let f = send(&mut p, &mut c, &[b'2'; 600]);
        assert_eq!(refused(&f), "budget_exceeded", "{i}");
        unchanged(&h, &a, &first);
        p.next();
        bye(p);
        assert_eq!(first.len(), 4, "the first unit alone");
    }
}

/// §FS-replica.13 item 3: ENOSPC or EDQUOT on a buffer write, or on the
/// re-stage, refuses the unit `disk_full` with nothing admitted, and the
/// next scope goes on.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_full_quota_refuses_the_unit_and_the_next_scope_goes_on() {
    let (h, a, mut ca) = home("rx-quota", LIMITS);
    let b = scope('b');
    enroll(&h, &[&a, &b], LIMITS);
    let mut cb = Chain::new(&b);
    let rb1 = cb.capture(&[]);
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&b, cb.offer(), &KINDS)]);
    assert_eq!(receipt(&p.unit(&[&rb1], &objects(&[POLICY]))).0, 1);
    p.next();
    bye(p);
    let x = vec![b'x'; 100];
    let ra = ca.capture(&[&oid(&x)]);
    let rb2 = cb.capture(&[]);
    let (mut cmd, _) = armed(&h, "receive.after_buffer=edquot");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![
        offered(&a, ca.offer(), &KINDS),
        offered(&b, cb.offer(), &KINDS),
    ]);
    assert_eq!(
        refused(&p.unit(&[&ra], &objects(&[&x, POLICY]))),
        "disk_full"
    );
    p.next();
    assert_eq!(receipt(&p.unit(&[&rb2], &objects(&[POLICY]))).0, 2);
    p.next();
    bye(p);
    untouched(&h, &a);

    let (mut cmd, _) = armed(&h, "admit.after_restage=edquot");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, ca.offer(), &KINDS)]);
    assert_eq!(
        refused(&p.unit(&[&ra], &objects(&[&x, POLICY]))),
        "disk_full"
    );
    p.next();
    bye(p);
    untouched(&h, &a);
}

/// §FS-replica.3 item 7: what a refused unit exposes is bounded: paused
/// after its re-stage, the vault's `tmp/` holds the unit's own objects and
/// nothing else, and once a publish fails it holds nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_refused_unit_exposes_only_its_own_restaged_objects() {
    let (h, a, mut c) = home("rx-exposure", LIMITS);
    let x = vec![b'x'; 5000];
    let r1 = c.capture(&[&oid(&x)]);
    let directives = "admit.after_restage=pause,admit.after_object_publish=edquot";
    let (mut cmd, pause) = armed(&h, directives);
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.record(&r1, &objects(&[&x, POLICY])).unwrap();
    p.send(COMMIT, &json!({}));
    paused(&pause, "admit.after_restage");
    let mut copied: Vec<String> = Vec::new();
    for e in fs::read_dir(vault(&h, &a).join("tmp")).unwrap().flatten() {
        let mut bytes = Vec::new();
        File::open(e.path())
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        let plain = zstd::decode_all(&bytes[..]).unwrap();
        copied.push(format!("object:{}", sha256(&plain)));
    }
    copied.sort();
    let mut want = vec![oid(&x), oid(POLICY)];
    want.sort();
    assert_eq!(copied, want);
    resume(&pause, "admit.after_restage");
    assert_eq!(refused(&p.recv().unwrap()), "disk_full");
    p.next();
    bye(p);
    untouched(&h, &a);
}
