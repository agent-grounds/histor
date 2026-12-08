//! What admission leaves in home's tree: repaired objects, the modes of
//! what it creates, the monthly ledger, suspensions, a compressible object
//! stored compressed, and what a crash leaves. Only a `failpoints` build
//! reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::common::canonical;
use crate::replica_chain::{enroll, objects, oid, scope, Chain, Limits, LIMITS, POLICY};
use crate::replica_peer::frame;
use crate::replica_peer::{hello, offered, read_only, Home, HELLO, REFUSED};
use crate::replica_wire::{
    armed, bye, files, held, isolated, ledger, object_file, receipt, refused, sessions_left, vault,
    Peer, ABORT, DATA, NEED, OBJECT, RECORD,
};

const KINDS: [&str; 2] = ["capture", "erase-intent"];

/// The codes of `histor verify`'s findings over a vault's chain and objects.
fn findings(h: &Home, v: &Path) -> Vec<String> {
    let r = h
        .env
        .histor(&["--json", "verify", "--store", v.to_str().unwrap()]);
    let found = r.json()["findings"].as_array().cloned().unwrap_or_default();
    found
        .iter()
        .map(|f| f["code"].as_str().unwrap().to_string())
        .collect()
}

/// Writes epoch 1's repair list of `scope` naming `ids`.
fn repair_list(h: &Home, scope: &str, mut ids: Vec<String>) {
    ids.sort();
    let v = json!({"schema": "histor.replica.repair.v1", "scope": scope, "epoch": "1", "ids": ids});
    read_only(
        &h.control.join("repair").join(format!("{scope}.e1")),
        &canonical(&v),
    );
}

/// Admits one unit of `records` in a session of its own.
fn admit(h: &Home, c: &Chain, records: &[&[u8]], have: &crate::replica_chain::Objects) {
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&c.scope, c.offer(), &KINDS)]);
    receipt(&p.unit(records, have));
    p.next();
    bye(p);
}

/// §FS-replica.8 items 1-3: the repair pages ask for the listed ids a
/// record names, less erased ones: a corrupt object is replaced, a missing
/// one published, one `repaired` line written, and verify finds only the
/// pending erasure; a listed erased id is refused `erased` with nothing
/// buffered.
#[test]
fn listed_objects_are_repaired_and_an_erased_one_is_refused() {
    let h = Home::new("rx-repair");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let (x, y, z): (&[u8], &[u8], &[u8]) = (b"x to erase", b"y to corrupt", b"z to lose");
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x), &oid(y), &oid(z)]);
    admit(&h, &c, &[&r1], &objects(&[x, y, z, POLICY]));
    let r2 = c.erasure(&[&oid(x)], None);
    admit(&h, &c, &[&r2], &objects(&[]));
    let v = vault(&h, &a);
    fs::set_permissions(object_file(&v, &oid(y)), fs::Permissions::from_mode(0o640)).unwrap();
    fs::write(object_file(&v, &oid(y)), b"not zstd").unwrap();
    fs::remove_file(object_file(&v, &oid(z))).unwrap();
    assert_eq!(findings(&h, &v).len(), 3, "the pending erasure, Y and Z");
    repair_list(&h, &a, vec![oid(x), oid(y), oid(z)]);
    let mut p = Peer::start(&mut h.command(&[]));
    let s = p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(
        (&s[0]["verdict"], &s[0]["repair"]),
        (&json!("noop"), &json!(true))
    );
    let mut want = vec![oid(y), oid(z)];
    want.sort();
    assert_eq!(p.answer(&objects(&[y, z])), Ok(vec![want]));
    p.next();
    bye(p);
    assert_eq!(findings(&h, &v), ["erase_pending"]);
    let repaired: Vec<Value> = ledger(&h)
        .into_iter()
        .filter(|l| l["event"] == "repaired")
        .collect();
    assert_eq!(repaired.len(), 1);
    assert_eq!(repaired[0]["objects"], "2");

    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(p.recv().unwrap().0, NEED);
    p.send(
        crate::replica_wire::OBJECT,
        &json!({"id": oid(x), "size": x.len().to_string()}),
    );
    let f = p.recv().unwrap();
    assert_eq!(
        (refused(&f), &f.1["detail"]),
        ("erased", &json!({"object": oid(x)}))
    );
    p.next();
    bye(p);
    assert_eq!(sessions_left(&h), 0);
    assert_eq!(findings(&h, &v), ["erase_pending"]);
}

/// §FS-replica.3 item 5 §FS-replica.7 item 1: under a setgid tree and
/// umask 022, every directory admission creates is 02750 and every file
/// 0640, the ledgers included; no ledger line holds a string of the peer's.
#[test]
fn what_admission_creates_has_the_replica_modes() {
    let h = Home::new("rx-modes");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    fs::set_permissions(&h.tree, fs::Permissions::from_mode(0o2750)).unwrap();
    let mut c = Chain::new(&a);
    let x: &[u8] = b"x";
    let r1 = c.capture(&[&oid(x)]);
    let mut cmd = Command::new("/bin/sh");
    cmd.args([
        "-c",
        "umask 022; exec \"$@\"",
        "sh",
        env!("CARGO_BIN_EXE_histor"),
    ])
    .args(["replica", "receive", "--enrollment"])
    .arg(&h.enrollment)
    .env("HOME", h.env.dir.join("home"));
    let mut p = Peer::start(&mut cmd);
    let mut v = hello(vec![offered(&a, c.offer(), &KINDS)]);
    v["histor"] = json!("0.1.0-peerstring");
    p.send(HELLO, &v);
    p.recv().unwrap();
    receipt(&p.unit(&[&r1], &objects(&[x, POLICY])));
    p.next();
    bye(p);
    let mode = |p: &Path| fs::symlink_metadata(p).unwrap().mode() & 0o7777;
    let mut dirs = vec![vault(&h, &a)];
    while let Some(d) = dirs.pop() {
        assert_eq!(mode(&d), 0o2750, "{}", d.display());
        for e in fs::read_dir(&d).unwrap().flatten() {
            match e.file_type().unwrap().is_dir() {
                true => dirs.push(e.path()),
                false => assert_eq!(mode(&e.path()), 0o640, "{}", e.path().display()),
            }
        }
    }
    let ledgers: Vec<_> = files(&h.tree)
        .into_iter()
        .filter(|f| f.to_string_lossy().contains(".ledger."))
        .collect();
    assert!(!ledgers.is_empty());
    for f in ledgers {
        assert_eq!(mode(&h.tree.join(&f)), 0o640);
        assert!(!fs::read_to_string(h.tree.join(&f))
            .unwrap()
            .contains("peerstring"));
    }
}

/// §FS-replica.7 items 1 and 3: the ledger is one file per UTC month, a
/// session past the boundary starts the next and leaves the old one as it
/// was, and the day's records count only the day's lines.
#[test]
fn a_ledger_past_a_month_boundary_starts_the_next_file() {
    let h = Home::new("rx-month");
    let a = scope('a');
    enroll(
        &h,
        &[&a],
        Limits {
            day_records: 1,
            ..LIMITS
        },
    );
    let mut c = Chain::new(&a);
    for clock in ["clock=1798761540", "clock=1798761630"] {
        let r = c.capture(&[]);
        let (mut cmd, _) = armed(&h, clock);
        let mut p = Peer::start(&mut cmd);
        p.hello(vec![offered(&a, c.offer(), &KINDS)]);
        assert_eq!(receipt(&p.unit(&[&r], &objects(&[POLICY]))).0, c.tip.0);
        p.next();
        bye(p);
        if clock.ends_with("540") {
            assert!(h
                .tree
                .join(format!("{a}.e1.ledger.2026-12.jsonl"))
                .is_file());
        }
    }
    let old = fs::read(h.tree.join(format!("{a}.e1.ledger.2026-12.jsonl"))).unwrap();
    let new = fs::read_to_string(h.tree.join(format!("{a}.e1.ledger.2027-01.jsonl"))).unwrap();
    assert_eq!(
        old.split(|b| *b == b'\n').filter(|l| !l.is_empty()).count(),
        2
    );
    assert_eq!(new.lines().count(), 2);
    assert!(new.contains("2027-01-01T00:00:3"));
}

/// §FS-replica.13 item 5 §FS-replica.14 item 3: a suspension entry refuses
/// its scope while another admits; `organization` refuses every scope; a
/// held session lock or a retired uid refuses the session, exit 1.
#[test]
fn suspensions_refuse_scopes_and_session_refusals_exit_1() {
    let h = Home::new("rx-suspend");
    let (a, b) = (scope('a'), scope('b'));
    enroll(&h, &[&a, &b], LIMITS);
    let suspend = h.control.join("suspend");
    fs::create_dir_all(&suspend).unwrap();
    File::create(suspend.join(&a)).unwrap();
    let mut cb = Chain::new(&b);
    let r1 = cb.capture(&[]);
    let mut p = Peer::start(&mut h.command(&[]));
    let s = p.hello(vec![
        offered(&a, Some((1, &r1_id(&r1))), &KINDS),
        offered(&b, cb.offer(), &KINDS),
    ]);
    assert_eq!(
        (&s[0]["code"], &s[1]["verdict"]),
        (&json!("home_suspended"), &json!("send"))
    );
    p.next();
    assert_eq!(receipt(&p.unit(&[&r1], &objects(&[POLICY]))).0, 1);
    p.next();
    bye(p);
    File::create(suspend.join("organization")).unwrap();
    let mut p = Peer::start(&mut h.command(&[]));
    let s = p.hello(vec![offered(&b, cb.offer(), &KINDS)]);
    assert_eq!(s[0]["code"], "home_suspended");
    p.next();
    bye(p);
    assert_eq!(held(&vault(&h, &b)).len(), 3, "nothing held is deleted");

    let lock = File::open(h.tree.parent().unwrap().join("session.lock")).unwrap();
    lock.lock().unwrap();
    let mut p = Peer::start(&mut h.command(&[]));
    let f = p.recv().unwrap();
    assert_eq!(
        (f.0, &f.1["code"], &f.1["scope"]),
        (REFUSED, &json!("lock_failed"), &Value::Null)
    );
    assert_eq!(p.finish().0, 1);
    drop(lock);
    let refused_lock = ledger(&h)
        .into_iter()
        .filter(|l| l["code"] == "lock_failed")
        .count();
    assert_eq!(refused_lock, 1);
    let text = fs::read_to_string(&h.enrollment)
        .unwrap()
        .replace("retired = false", "retired = true");
    read_only(&h.enrollment, text.as_bytes());
    let mut p = Peer::start(&mut h.command(&[]));
    assert_eq!(refused(&p.recv().unwrap()), "scope_forbidden");
    assert_eq!(p.finish().0, 1);
}

fn r1_id(r: &[u8]) -> String {
    crate::replica_chain::rid(r)
}

/// §FS-replica.6 item 5: a 64 MiB object of zeros arrives as plaintext and
/// is stored compressed, the receiver's memory nowhere near its size. The
/// test streams it from one 1 MiB chunk, in a child of its own.
#[test]
fn a_compressible_object_is_stored_compressed_in_bounded_memory() {
    if !isolated("replica_home::a_compressible_object_is_stored_compressed_in_bounded_memory") {
        return;
    }
    let h = Home::new("rx-bomb");
    let a = scope('a');
    let big = 64 << 20;
    let l = Limits {
        object: big,
        session: 2 * big,
        day_bytes: 4 * big,
        ..LIMITS
    };
    enroll(&h, &[&a], l);
    let chunk = vec![0u8; 1 << 20];
    let mut hash = Sha256::new();
    (0..64).for_each(|_| hash.update(&chunk));
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let zeros = format!("object:{hex}");
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&zeros]);
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.raw(&frame(RECORD, &r1));
    let (_, page) = p.recv().unwrap();
    for id in page["ids"].as_array().unwrap() {
        if *id == json!(oid(POLICY)) {
            p.object(&oid(POLICY), POLICY, 1 << 20);
            continue;
        }
        p.send(OBJECT, &json!({"id": zeros, "size": big.to_string()}));
        (0..64).for_each(|_| p.raw(&frame(DATA, &chunk)));
    }
    assert_eq!(p.recv().unwrap().1["ids"], json!([]));
    assert_eq!(receipt(&p.commit()).0, 1);
    let status = fs::read_to_string(format!("/proc/{}/status", p.child.id())).unwrap();
    let hwm: u64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.trim().trim_end_matches(" kB").trim().parse().ok())
        .unwrap();
    assert!(
        hwm < (big / 1024) / 2,
        "peak RSS {hwm} KiB for a {} KiB object",
        big / 1024
    );
    p.next();
    bye(p);
    let stored = fs::metadata(object_file(&vault(&h, &a), &zeros))
        .unwrap()
        .len();
    assert!(stored < 1 << 20, "stored {stored} bytes");
}

/// §FS-replica.14 item 5 §FS-replica.8 item 3: a receiver that dies before
/// it removes a cut unit's buffers leaves them to the next session's
/// reclaim; one that dies after a repair leaves the object replaced.
#[test]
fn a_crash_leaves_buffers_the_next_session_reclaims() {
    let h = Home::new("rx-crash");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let (x, y): (&[u8], &[u8]) = (b"x", b"y");
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(y)]);
    admit(&h, &c, &[&r1], &objects(&[y, POLICY]));
    let r2 = c.capture(&[&oid(x)]);
    let (mut cmd, _) = armed(&h, "session.before_cleanup");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.record(&r2, &objects(&[x])).unwrap();
    p.send(ABORT, &json!({"scope": a}));
    assert_ne!(p.exit_within(Duration::from_secs(10)).0, Some(0));
    assert_eq!(sessions_left(&h), 1, "the dead session's buffer");
    let v = vault(&h, &a);
    fs::write(object_file(&v, &oid(y)), b"corrupt").unwrap();
    repair_list(&h, &a, vec![oid(y)]);
    let (mut cmd, _) = armed(&h, "repair.after_replace");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    assert_eq!(sessions_left(&h), 0, "reclaimed at the session's start");
    let _ = p.answer(&objects(&[y]));
    assert_ne!(p.exit_within(Duration::from_secs(10)).0, Some(0));
    assert!(findings(&h, &v).is_empty());
    assert!(ledger(&h).iter().all(|l| l["event"] != "repaired"));
}
