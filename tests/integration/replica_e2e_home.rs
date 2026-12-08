//! End to end, a real send over a real receive where home is not ready for
//! it: a session lock another receive holds, a suspended scope, a day's
//! budget spent, and a copy that lost what it held; and a sender whose
//! home directory does not exist. Only a `failpoints` build reads the
//! self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs::{self, File};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::fixture::has_git;
use crate::replica_pair::{ended, event, level, Pair};
use crate::replica_status::{status_command, statuses};
use crate::replica_wire::ledger;

/// Waits at most 30 s for a flock on `file`, as `/proc/locks` lists them.
pub fn locked(file: &Path) {
    let ino = format!(":{} ", fs::metadata(file).unwrap().ino());
    let start = Instant::now();
    while !fs::read_to_string("/proc/locks").unwrap().contains(&ino) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no lock on {file:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// §FS-replica.13 items 1 and 5 §FS-replica.9 item 7: while another receive
/// holds the session lock, home refuses the session `lock_failed`, which
/// fails the scope and is retried; while the scope is suspended, home
/// refuses it `home_suspended`. Neither leaves a vault; once both are gone
/// the scope is sent.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_held_session_lock_and_a_suspension_refuse_and_leave_nothing() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-held");
    let mut other = p.home.command(&[]);
    other
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut other = other.spawn().unwrap();
    locked(&p.home.tree.parent().unwrap().join("session.lock"));
    let (code, r) = p.send();
    assert_eq!(
        (code, ended(&r)),
        (1, ("failed", &json!("lock_failed"))),
        "{r}"
    );
    drop(other.stdin.take());
    other.wait().unwrap();
    assert!(!p.epoch().exists());

    let suspend = p.home.control.join("suspend");
    fs::create_dir_all(&suspend).unwrap();
    File::create(suspend.join(&p.o.scope)).unwrap();
    let (code, r) = p.send();
    let suspended = ("refused", &json!("home_suspended"));
    assert_eq!((code, ended(&r)), (1, suspended), "{r}");
    assert_eq!(r["receipt"], Value::Null);
    assert!(!p.epoch().exists());
    fs::remove_file(suspend.join(&p.o.scope)).unwrap();

    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    level(&p, &p.origin_head(), &[]);
}

/// §FS-replica.7 item 3 §FS-replica.6 item 4: with `day_records` 3, the
/// fourth record of a day is refused `budget_exceeded` after the three
/// before it are admitted, and on the next day it is sent.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_spent_day_budget_waits_for_the_next_day() {
    if !has_git() {
        return;
    }
    let p = Pair::with("e2e-day", &[("day_records = 1000", "day_records = 3")]);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    // Noon of today and of tomorrow, in UTC, so no run crosses midnight.
    let today = now - now % 86400 + 43200;
    let clock = |at: u64| format!("clock={at}");
    let send = |at: u64| {
        let out = p
            .command(&[("HISTOR_FAILPOINT", &clock(at))])
            .output()
            .unwrap();
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code().unwrap(), r)
    };
    assert_eq!(send(today).0, 0);
    p.keep("c.txt");
    let third = p.origin_head();
    p.keep("d.txt");
    let (code, r) = send(today);
    let spent = ("refused", &json!("budget_exceeded"));
    assert_eq!((code, ended(&r)), (1, spent), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(1), &third));
    level(&p, &third, &[]);
    let (code, r) = send(today + 86400);
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    level(&p, &p.origin_head(), &[]);
}

/// §FS-replica.9 item 5 §FS-replica.4 item 3: a copy that lost its epoch's
/// vault answers with no head while the sender holds a receipt: the scope
/// ends `regressed`, nothing is sent, and home makes no vault.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_home_that_lost_its_copy_has_regressed() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-regressed");
    assert_eq!(p.send().0, 0);
    let receipt = p.origin_head();
    fs::remove_dir_all(p.epoch()).unwrap();
    let from = ledger(&p.home).len();
    let (code, r) = p.send();
    let regressed = ("regressed", &json!("replica_home_regressed"));
    assert_eq!((code, ended(&r)), (1, regressed), "{r}");
    assert_eq!((&r["receipt"], &r["units"]), (&receipt, &json!(0)));
    assert!(!p.epoch().exists(), "nothing was sent");
    assert_eq!(p.events(from), [event("offered", "send")]);
}

/// §FS-replica.9 items 6 and 9: a sender whose passwd home is `/nonexistent`
/// runs under a unit that sets `HOME` to it and every XDG directory to a
/// path that does not exist, its environment otherwise empty. Its send,
/// the receive it starts and its status read no home or XDG directory and
/// make none: the configuration names the vault and the state directory,
/// so the run sends and status reads what it stored.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn send_and_status_need_no_home_directory() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-no-home");
    let absent = p.o.env.dir.join("absent");
    let unit = |cmd: &mut Command| {
        cmd.env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", "/nonexistent")
            .current_dir("/");
        for (var, dir) in [
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_STATE_HOME", "state"),
            ("XDG_CACHE_HOME", "cache"),
        ] {
            cmd.env(var, absent.join(dir));
        }
    };
    let mut send = p.command(&[]);
    unit(&mut send);
    let (code, r) = p.outcome(send);
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    level(&p, &p.origin_head(), &[]);
    let mut status = status_command(&p.o, &[]);
    unit(&mut status);
    let (code, docs) = statuses(status);
    let got = (&docs[0]["regression_evidence"], &docs[0]["last"]["status"]);
    assert_eq!((code, got), (0, (&p.origin_head(), &json!("sent"))));
    assert!(!absent.exists(), "no XDG directory is made");
}
