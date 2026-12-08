//! The vault lock a unit's commit and a repair wait for: 60 s, scaled in a
//! `failpoints` build, after which a lock still held refuses the unit or
//! the object `lock_failed`, and within which a freed lock lets it commit or
//! replace. Only a `failpoints` build reads the self-owned enrollment a test
//! can write. §FS-replica.13 item 1 §FS-acceptance.7 item 4
#![cfg(feature = "failpoints")]

use std::fs::File;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::replica_chain::{enroll, objects, oid, scope, Chain, LIMITS, POLICY};
use crate::replica_peer::{offered, Home};
use crate::replica_repair::{admit, corrupt, findings, repair_list};
use crate::replica_wire::{
    armed, bye, held, receipt, refused, sessions_left, unchanged, vault, Peer, NEED,
};

const KINDS: [&str; 1] = ["capture"];

/// A home whose scope `a` holds its first record, its second waiting, and
/// the vault's lock held.
fn locked(tag: &str) -> (Home, String, Chain, Vec<u8>, File) {
    let h = Home::new(tag);
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let mut c = Chain::new(&a);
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
    let lock = File::open(vault(&h, &a).join("lock")).unwrap();
    lock.lock().unwrap();
    (h, a, c, r2, lock)
}

/// §FS-replica.13 item 1 §FS-replica.6 item 6: a vault lock held past the
/// bounded wait, 60 s scaled to 600 ms, refuses the unit `lock_failed` once
/// that wait is over, and the session goes on.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_held_vault_lock_refuses_the_unit() {
    let (h, a, c, r2, lock) = locked("rx-lock");
    let before = held(&vault(&h, &a));
    let (mut cmd, _) = armed(&h, "timers=100");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    let start = Instant::now();
    assert_eq!(refused(&p.unit(&[&r2], &objects(&[POLICY]))), "lock_failed");
    let waited = start.elapsed();
    assert!(
        waited >= Duration::from_millis(540) && waited < Duration::from_secs(30),
        "refused after {waited:?}, not after the scaled 60 s wait"
    );
    p.next();
    bye(p);
    drop(lock);
    unchanged(&h, &a, &before);
    assert_eq!(sessions_left(&h), 0);
}

/// §FS-replica.13 item 1: the vault lock is waited for, not tried once: a
/// lock freed half a second into the wait, 60 s scaled to 3 s, lets the
/// unit commit.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_vault_lock_freed_within_the_wait_lets_the_unit_commit() {
    let (h, a, c, r2, lock) = locked("rx-lock-freed");
    let (mut cmd, _) = armed(&h, "timers=20");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    let start = Instant::now();
    let freed = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        drop(lock);
    });
    assert_eq!(receipt(&p.unit(&[&r2], &objects(&[POLICY]))).0, 2);
    let waited = start.elapsed();
    freed.join().unwrap();
    assert!(
        waited >= Duration::from_millis(450),
        "committed after {waited:?}, under a held lock"
    );
    p.next();
    bye(p);
    assert_eq!(sessions_left(&h), 0);
}

/// A home whose scope holds one record naming x, x's object corrupt and
/// listed for repair, and the vault's lock held.
fn repair_locked(tag: &str) -> (Home, Chain, File) {
    let h = Home::new(tag);
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(X)]);
    admit(&h, &c, &[&r1], &objects(&[X, POLICY]));
    corrupt(&vault(&h, &a), &oid(X));
    repair_list(&h, &a, vec![oid(X)]);
    let lock = File::open(vault(&h, &a).join("lock")).unwrap();
    lock.lock().unwrap();
    (h, c, lock)
}

const X: &[u8] = b"x bytes";

/// §FS-replica.13 item 1 §FS-replica.8 item 3: a repair waits for the vault
/// lock as a unit does. One held past the wait, 60 s scaled to 600 ms,
/// refuses the object `lock_failed`, no sooner, and replaces nothing; one
/// freed half a second into a wait scaled to 3 s lets it replace.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_repair_waits_for_the_vault_lock_within_its_bound() {
    let (h, c, lock) = repair_locked("rx-lock-repair");
    let v = vault(&h, &c.scope);
    let before = findings(&h, &v);
    assert_eq!(before.len(), 1, "{before:?}");
    let (mut cmd, _) = armed(&h, "timers=100");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&c.scope, c.offer(), &KINDS)]);
    assert_eq!(p.recv().unwrap(), (NEED, json!({"ids": [oid(X)]})));
    let start = Instant::now();
    p.object(&oid(X), X, 1 << 20);
    let f = p.recv().unwrap();
    let waited = start.elapsed();
    assert_eq!(refused(&f), "lock_failed");
    assert!(
        waited >= Duration::from_millis(540) && waited < Duration::from_secs(30),
        "refused after {waited:?}, not after the scaled 60 s wait"
    );
    p.next();
    bye(p);
    assert_eq!(findings(&h, &v), before, "the corrupt object as it was");
    let (mut cmd, _) = armed(&h, "timers=20");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&c.scope, c.offer(), &KINDS)]);
    let start = Instant::now();
    let freed = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        drop(lock);
    });
    assert_eq!(p.answer(&objects(&[X])), Ok(vec![vec![oid(X)]]));
    let waited = start.elapsed();
    freed.join().unwrap();
    assert!(
        waited >= Duration::from_millis(450),
        "replaced after {waited:?}, under a held lock"
    );
    p.next();
    bye(p);
    assert!(findings(&h, &v).is_empty());
    assert_eq!(sessions_left(&h), 0);
}
