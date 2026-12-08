//! An epoch's first commit: it makes the vault, completing a directory that
//! is there, and a refused one removes what it made and nothing else,
//! `HEAD` first, so a receiver that dies while removing it leaves a vault
//! the next commit completes. Only a `failpoints` build reads the
//! self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::time::Duration;

use serde_json::{json, Value};

use crate::replica_chain::{enroll, objects, oid, rid, scope, Chain, Objects, LIMITS, POLICY};
use crate::replica_peer::{offered, Home};
use crate::replica_repair::findings;
use crate::replica_wire::{armed, buffers, bye, held, receipt, refused, vault, Peer, COMMIT};

const KINDS: [&str; 1] = ["capture"];

/// A home with scope `a` enrolled, its first record, naming x, and the
/// objects that record needs.
fn home(tag: &str) -> (Home, String, Chain, Vec<u8>, Objects) {
    let h = Home::new(tag);
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let x: &[u8] = b"x bytes";
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x)]);
    (h, a, c, r1, objects(&[x, POLICY]))
}

/// Opens a session and checks the scope is sent from genesis: `send`, and
/// home's head null.
fn from_genesis(cmd: &mut std::process::Command, a: &str, c: &Chain) -> Peer {
    let mut p = Peer::start(cmd);
    let s = p.hello(vec![offered(a, c.offer(), &KINDS)]);
    let null = Value::Null;
    assert_eq!((&s[0]["verdict"], &s[0]["head"]), (&json!("send"), &null));
    p
}

/// §FS-replica.6 item 7 §FS-replica.14 item 5 §FS-replica.13 item 3: a
/// vault that has lost its `HEAD` but holds records and objects is sent
/// from genesis; a first commit into it refused `disk_full` removes the
/// genesis `HEAD` it wrote and nothing the vault held, and the next session
/// admits the unit again.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_refused_first_commit_keeps_what_a_vault_without_head_holds() {
    let (h, a, c, r1, have) = home("rx-first-held");
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(receipt(&p.unit(&[&r1], &have)), (1, rid(&r1)));
    p.next();
    bye(p);
    let v = vault(&h, &a);
    let before = held(&v);
    fs::remove_file(v.join("HEAD")).unwrap();
    let (mut cmd, _) = armed(&h, "admit.after_restage=edquot");
    let mut p = from_genesis(&mut cmd, &a, &c);
    assert_eq!(refused(&p.unit(&[&r1], &have)), "disk_full");
    p.next();
    bye(p);
    assert_eq!(held(&v), before, "every record and object it held");
    assert!(!v.join("HEAD").exists(), "the genesis HEAD it wrote");
    assert!(buffers(&h).is_empty());
    let mut p = from_genesis(&mut h.command(&[]), &a, &c);
    assert_eq!(receipt(&p.unit(&[&r1], &have)), (1, rid(&r1)));
    p.next();
    bye(p);
    assert_eq!(held(&v), before);
}

/// §FS-replica.6 item 7 §FS-replica.14 item 5: a refused first commit
/// removes `HEAD` before the rest, so a receiver that dies right after
/// leaves a vault with no `HEAD`, never one whose `HEAD` names a genesis
/// it lost: the next session sends from genesis, admits into it, and verify
/// finds nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_first_commit_that_dies_removing_its_vault_is_completed_next() {
    let (h, a, c, r1, have) = home("rx-first-crash");
    let directives = "admit.after_restage=edquot,epoch.after_head_removed";
    let (mut cmd, _) = armed(&h, directives);
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.record(&r1, &have).unwrap();
    p.send(COMMIT, &json!({}));
    let died = p
        .status_within(Duration::from_secs(10))
        .and_then(|s| s.signal());
    assert_eq!(died, Some(libc::SIGABRT));
    let v = vault(&h, &a);
    assert!(v.join("VAULT_FORMAT").exists() && !v.join("HEAD").exists());
    let mut p = from_genesis(&mut h.command(&[]), &a, &c);
    assert_eq!(receipt(&p.unit(&[&r1], &have)), (1, rid(&r1)));
    p.next();
    bye(p);
    assert_eq!(findings(&h, &v), Vec::<String>::new());
}
