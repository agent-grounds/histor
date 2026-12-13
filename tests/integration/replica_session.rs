//! A session's bounds as `histor replica receive` reads them: the day's
//! budget from the day's ledger lines, what the ledger says of a sticky or
//! unenrolled scope, the directories it must list before it starts, and a
//! peer whose bytes keep coming. Only a `failpoints` build reads the
//! self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::thread::sleep;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::canonical;
use crate::replica_chain::{enroll, objects, oid, rid, scope, Chain, Limits, LIMITS, POLICY};
use crate::replica_peer::{frame, offered, session, Home};
use crate::replica_wire::{
    armed, bye, files, incoming, ledger, receipt, refused, Peer, DATA, NEED, OBJECT, RECORD,
};

const KINDS: [&str; 1] = ["capture"];

/// §FS-replica.7 item 3 §FS-replica.13 item 2: the day's records count the
/// `unit` lines of that UTC day alone: with `day_records` 1 a second unit
/// the same day is refused `budget_exceeded`, and the next day of the same
/// month, whose file holds the day before, admits one again.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_day_budget_counts_the_days_lines_alone() {
    let h = Home::new("rx-day");
    let a = scope('a');
    let one = Limits {
        day_records: 1,
        ..LIMITS
    };
    enroll(&h, &[&a], one);
    let mut c = Chain::new(&a);
    // 2026-12-30T12:00:00Z, then the day after.
    for clock in ["clock=1798632000", "clock=1798718400"] {
        let r = c.capture(&[]);
        let (mut cmd, _) = armed(&h, clock);
        let mut p = Peer::start(&mut cmd);
        p.hello(vec![offered(&a, c.offer(), &KINDS)]);
        assert_eq!(receipt(&p.unit(&[&r], &objects(&[POLICY]))).0, c.tip.0);
        p.next();
        bye(p);
        let more = canonical(&c.draft("capture", Some(&oid(POLICY)), &[], Value::Null));
        let (mut cmd, _) = armed(&h, clock);
        let mut p = Peer::start(&mut cmd);
        p.hello(vec![offered(&a, Some((c.tip.0 + 1, &rid(&more))), &KINDS)]);
        let f = p.unit(&[&more], &objects(&[POLICY]));
        assert_eq!(refused(&f), "budget_exceeded", "{clock}");
        p.next();
        bye(p);
    }
    let files: Vec<_> = files(&h.tree)
        .into_iter()
        .filter(|f| f.to_string_lossy().contains(".ledger."))
        .collect();
    assert_eq!(files.len(), 1, "one month's file: {files:?}");
}

/// §FS-replica.7 item 2 §FS-replica.4 item 3: the `offered` line carries
/// the hello's sticky code and fault and its `origin`, null when the hello's
/// is, the sessions file counts the unenrolled scopes, and no ledger file
/// names an unenrolled scope.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_ledger_carries_the_sticky_and_origin_and_never_an_unenrolled_scope() {
    let h = Home::new("rx-sticky");
    let (a, b, u) = (scope('a'), scope('b'), scope('9'));
    enroll(&h, &[&a, &b], LIMITS);
    let fault = "f".repeat(64);
    let mut stuck = offered(&a, None, &KINDS);
    stuck["sticky"] = json!({"code": "origin_rewritten", "fault": fault});
    let origin = json!({"seq": "7", "head": format!("record:{}", "ab".repeat(32))});
    let mut captured = offered(&b, None, &KINDS);
    captured["origin"] = origin.clone();
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![stuck, captured, offered(&u, None, &KINDS)]);
    for _ in 0..3 {
        p.next();
    }
    bye(p);
    let lines = ledger(&h);
    let offered: Vec<&Value> = lines.iter().filter(|l| l["event"] == "offered").collect();
    assert_eq!(offered.len(), 2, "{lines:?}");
    let sticky = |l: &Value| l["sticky"] != Value::Null;
    let (stuck, captured) = match sticky(offered[0]) {
        true => (offered[0], offered[1]),
        false => (offered[1], offered[0]),
    };
    let sticky = (&stuck["sticky"], &stuck["fault"]);
    assert_eq!(sticky, (&json!("origin_rewritten"), &json!(fault)));
    assert_eq!(
        (&stuck["origin"], &captured["origin"]),
        (&Value::Null, &origin)
    );
    let unenrolled: Vec<&Value> = lines
        .iter()
        .filter(|l| l["event"] == "unenrolled")
        .collect();
    assert_eq!(unenrolled.len(), 1, "{lines:?}");
    assert_eq!(unenrolled[0]["count"], "1");
    for f in files(&h.tree) {
        let text = fs::read_to_string(h.tree.join(&f)).unwrap_or_default();
        assert!(
            !text.contains(&u),
            "{} names the unenrolled scope",
            f.display()
        );
    }
}

/// §FS-replica.3 item 3: an `incoming` that does not exist, or a tree the
/// receiving uid cannot list or cannot search, refuses the start, `usage`
/// and exit 2, before any frame.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_tree_or_incoming_receive_cannot_list_refuses_to_start() {
    let h = Home::new("rx-unreadable");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let refuses = || {
        let r = h.receive(&mut h.command(&[]), session(vec![]));
        assert_eq!((r.code, r.frames.len()), (2, 0), "{}", r.error_text());
        assert_eq!(r.error()["code"], "usage");
    };
    let inc = incoming(&h);
    fs::rename(&inc, inc.with_extension("gone")).unwrap();
    refuses();
    fs::rename(inc.with_extension("gone"), &inc).unwrap();
    let mode = fs::metadata(&h.tree).unwrap().permissions();
    for denied in [0o300, 0o600] {
        fs::set_permissions(&h.tree, fs::Permissions::from_mode(denied)).unwrap();
        // A uid the modes do not bind, such as root, cannot be denied.
        let bound = fs::read_dir(&h.tree).is_err() || fs::metadata(h.tree.join(".")).is_err();
        if bound {
            refuses();
        }
        fs::set_permissions(&h.tree, mode.clone()).unwrap();
    }
}

/// §FS-replica.13 item 1: a byte from the peer is progress: an object sent
/// one byte a data frame, each well within the stall the scaled timers set
/// but all together past it, is read whole, and the session ends at `bye`.
/// The unit is left at `next`, never committed. A commit fsyncs, as fast as
/// the disk lets it rather than as the timers scale it, and home's own work
/// is no progress: one that outlasts the stall is cut once it is done, with
/// no receipt, as the stall has it (#63, #72). Without it the session
/// fsyncs nothing, so the stall measures the peer's bytes alone.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_peer_whose_bytes_keep_coming_is_never_cut() {
    let h = Home::new("rx-alive");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let x: &[u8] = b"slow bytes keep";
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x)]);
    let (mut cmd, _) = armed(&h, "timers=40");
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &KINDS)]);
    p.raw(&frame(RECORD, &r1));
    let (t, page) = p.recv().unwrap();
    assert_eq!(t, NEED);
    for id in page["ids"].as_array().unwrap() {
        if *id != json!(oid(x)) {
            p.object(id.as_str().unwrap(), POLICY, 1 << 20);
            continue;
        }
        p.send(OBJECT, &json!({"id": oid(x), "size": x.len().to_string()}));
        // The stall is 3 s; the object takes 6 s.
        for b in x {
            sleep(Duration::from_millis(400));
            p.raw(&frame(DATA, &[*b]));
        }
    }
    // Home asks for nothing more once every byte hashed to the id, and a cut
    // would have stopped this page: home writes no frame once one begins.
    assert_eq!(p.answer(&objects(&[])), Ok(vec![]));
    p.next();
    bye(p);
}
