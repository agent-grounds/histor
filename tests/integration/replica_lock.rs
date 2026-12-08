//! The vault lock a unit's commit waits for: 60 s, scaled in a
//! `failpoints` build, after which a lock still held refuses the unit
//! `lock_failed`, and within which a freed lock lets it commit. Only a
//! `failpoints` build reads the self-owned enrollment a test can write.
//! §FS-replica.13 item 1 §FS-acceptance.7 item 4
#![cfg(feature = "failpoints")]

use std::fs::File;
use std::time::{Duration, Instant};

use crate::replica_chain::{enroll, objects, scope, Chain, LIMITS, POLICY};
use crate::replica_peer::{offered, Home};
use crate::replica_wire::{
    armed, bye, held, receipt, refused, sessions_left, unchanged, vault, Peer,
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
