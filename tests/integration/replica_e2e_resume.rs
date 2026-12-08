//! End to end, a real send over a real receive where a session is not the
//! straight line: a receipt lost after home committed, an erasure that
//! reaches a unit under way, and objects home lost or holds corrupt, asked
//! again by its repair list or by a later record. Only a `failpoints` build
//! reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::{object_path, read_record};
use crate::fixture::has_git;
use crate::replica_pair::{ended, event, level, Pair};
use crate::replica_peer::tree_hash;
use crate::replica_repair::{corrupt, repair_list};
use crate::replica_wire::{isolated, ledger, paused, resume};

/// Waits at most 30 s for `path` to exist.
fn appears(path: &std::path::Path) {
    let start = Instant::now();
    while !path.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// §FS-replica.9 item 5 §FS-replica.5 items 5-6: a sender that dies after
/// `commit`, before it reads the receipt, stores no receipt while home
/// holds the unit; the next run takes home's head up as its receipt before
/// anything else and sends the one unit left: no record is sent twice.
#[test]
fn a_receipt_lost_after_commit_is_taken_up_by_the_next_run() {
    if !isolated("replica_e2e_resume::a_receipt_lost_after_commit_is_taken_up_by_the_next_run") {
        return;
    }
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-lost");
    // The receive runs under a shell that marks when it has exited, so the
    // next run does not meet its session lock.
    let done = p.o.env.dir.join("received");
    let mut cmd = p.o.env.command(&["--json", "replica", "send", "--config"]);
    cmd.arg(&p.o.config)
        .args([
            "--via",
            "/bin/sh",
            "-c",
            "\"$0\" replica receive --enrollment \"$1\"; : >\"$2\"",
        ])
        .arg(env!("CARGO_BIN_EXE_histor"))
        .arg(&p.home.enrollment)
        .arg(&done)
        .env("HISTOR_FAILPOINT", "send.after_commit_before_receipt_read")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = cmd.status().unwrap();
    assert_eq!(status.code(), None, "the sender aborted at its failpoint");
    appears(&done);
    let first = crate::common::head(&p.epoch());
    let r1 = read_record(&p.o.vault, &first);
    assert_eq!(r1["seq"], "1", "home committed the first unit");
    let stored = p.o.state.join("scopes").join(&p.o.scope).join("state.json");
    assert!(!stored.exists(), "no receipt was stored");

    let (code, r) = p.send();
    let head = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(1), &head));
    level(&p, &head, &[]);
    let units = ledger(&p.home).into_iter().filter(|l| l["event"] == "unit");
    assert_eq!(units.count(), 2, "each record admitted once");
}

/// §FS-replica.5 item 2 §FS-replica.9 item 7: an erasure written while a
/// unit is under way aborts it, counted in `erased_in_flight`; home
/// discards it and is left as it was, and since the erasure lies past the
/// hello's offer the scope is `held`. The next run sends the unit through
/// the erasure, its target `gone`.
#[test]
fn an_erasure_that_reaches_a_unit_under_way_aborts_it() {
    if !isolated("replica_e2e_resume::an_erasure_that_reaches_a_unit_under_way_aborts_it") {
        return;
    }
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-in-flight");
    assert_eq!(p.send().0, 0);
    let first = p.origin_head();
    let body = p.body(&p.keep("c.txt"));
    let pause = p.o.env.dir.join("pause");
    fs::create_dir_all(&pause).unwrap();
    let (before, from) = (tree_hash(&p.epoch()), ledger(&p.home).len());
    let point = "send.between_object_and_commit";
    let pause_dir = pause.to_str().unwrap();
    let directive = format!("{point}=pause");
    let env = [
        ("HISTOR_FAILPOINT", directive.as_str()),
        ("HISTOR_FAILPOINT_PAUSE", pause_dir),
    ];
    let child = p.command(&env).stdout(Stdio::piped()).spawn().unwrap();
    paused(&pause, point);
    p.erase(&body);
    resume(&pause, point);
    let out = child.wait_with_output().unwrap();
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (out.status.code(), ended(&r)),
        (Some(0), ("held", &Value::Null)),
        "{r}"
    );
    assert_eq!(
        (&r["erased_in_flight"], &r["units"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(r["receipt"], first);
    assert_eq!(tree_hash(&p.epoch()), before, "home discarded the unit");
    assert_eq!(p.events(from), [event("offered", "send")]);

    let (code, r) = p.send();
    let head = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(1), &head));
    assert!(!object_path(&p.epoch(), &body).exists(), "the erased body");
    level(&p, &head, &["erased"]);
}

/// §FS-replica.8 items 1-3 §FS-replica.6 item 3 §FS-replica.5 item 4: an
/// object home holds corrupt, which its repair list names, is served in a
/// repair page of a scope with nothing new and replaced, with one
/// `repaired` line; an object home lost, which a new record names again,
/// is asked for by presence in that record's unit and sent with it.
#[test]
fn objects_home_lost_or_holds_corrupt_are_sent_again() {
    if !isolated("replica_e2e_resume::objects_home_lost_or_holds_corrupt_are_sent_again") {
        return;
    }
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-repair");
    assert_eq!(p.send().0, 0);
    let first = p.origin_head();
    let bind = read_record(&p.o.vault, first["head"].as_str().unwrap());
    let captured = read_record(&p.o.vault, bind["parent"].as_str().unwrap());
    let tree = captured["tree"].as_str().unwrap().to_string();
    corrupt(&p.epoch(), &tree);
    repair_list(&p.home, &p.o.scope, vec![tree.clone()]);
    let from = ledger(&p.home).len();
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (0, ("noop", &Value::Null)), "{r}");
    let lines = [event("offered", "noop"), event("repaired", "")];
    assert_eq!(p.events(from), lines);
    assert_eq!(ledger(&p.home)[from + 1]["objects"], "1");
    level(&p, &first, &[]);
    let list = format!("repair/{}.e1", p.o.scope);
    fs::remove_file(p.home.control.join(list)).unwrap();

    fs::remove_file(object_path(&p.epoch(), &p.policy)).unwrap();
    p.keep("c.txt");
    let (code, r) = p.send();
    let head = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(1), &head));
    level(&p, &head, &[]);
}

/// §FS-replica.14 item 5 §FS-replica.9 items 5 and 8: a receive that dies
/// in a commit, after its records or after its `HEAD`, fails the sender's
/// run `transport_failed` with no receipt moved; the next run finds home's
/// head where the death left it, sends from there, or takes it up as a
/// lost receipt, and home's copy is whole.
#[test]
fn a_receive_that_dies_in_a_commit_is_taken_up_by_the_next_run() {
    if !isolated("replica_e2e_resume::a_receive_that_dies_in_a_commit_is_taken_up_by_the_next_run")
    {
        return;
    }
    if !has_git() {
        return;
    }
    for (point, units) in [("admit.after_records_publish", 2), ("admit.after_head", 1)] {
        let p = Pair::new("e2e-crash");
        let out = p.command(&[("HISTOR_FAILPOINT", point)]).output().unwrap();
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        let failed = ("failed", &json!("transport_failed"));
        assert_eq!(
            (out.status.code(), ended(&r)),
            (Some(1), failed),
            "{point} {r}"
        );
        assert_eq!(r["receipt"], Value::Null, "{point}");
        let (code, r) = p.send();
        let head = p.origin_head();
        assert_eq!(
            (code, ended(&r)),
            (0, ("sent", &Value::Null)),
            "{point} {r}"
        );
        assert_eq!(
            (&r["units"], &r["receipt"]),
            (&json!(units), &head),
            "{point}"
        );
        level(&p, &head, &[]);
    }
}
