//! The sender's timers (§FS-replica.9 item 8, §FS-replica.1 item 1), scaled
//! in the `failpoints` build alone: a home that never answers, or never
//! reads, is `transport_failed` within the stall; a `--stdio` run that
//! stalls still logs its outcome; and a child that outlives `bye` is
//! killed after the grace. Each `--via` child writes its pid first, and no
//! `sleep` runs at it once the sender has returned.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::{append_record, WORK_A};
use crate::replica_open::pattern_object;
use crate::replica_peer::{exits_within, json as frame};
use crate::replica_sender::*;

/// Timers at a fortieth: a 3 s stall and a 250 ms grace.
const SCALE: &str = "timers=40";

fn via(o: &Origin, script: &str, extra: &[&str]) -> (crate::common::Run, Duration) {
    let cfg = o.config.to_str().unwrap();
    let mut args = vec![
        "--json", "replica", "send", "--config", cfg, "--via", "/bin/sh", "-c", script,
    ];
    args.extend_from_slice(extra);
    let start = Instant::now();
    let r = o.env.histor_with(&args, &[("HISTOR_FAILPOINT", SCALE)]);
    (r, start.elapsed())
}

/// Whether the `sleep` whose pid `file` holds still runs, within 5 s of
/// the sender's return: a child the sender killed is gone, or a zombie
/// until whoever took it over reaps it. A pid another program took is not
/// the `sleep`. §FS-replica.1 item 1
fn still_sleeps(file: &Path) -> bool {
    let pid = fs::read_to_string(file).unwrap();
    let pid = pid.trim();
    let sleeps = || {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let state = stat.rsplit_once(") ").and_then(|(_, r)| r.chars().next());
        let argv = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        state.is_some_and(|s| s != 'Z') && argv.starts_with(b"sleep\0")
    };
    let start = Instant::now();
    while sleeps() {
        if start.elapsed() > Duration::from_secs(5) {
            return true;
        }
        sleep(Duration::from_millis(10));
    }
    false
}

/// A home that reads nothing and answers nothing is `transport_failed`
/// once the stall passes, and its child is killed.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_home_that_never_answers_is_transport_failed_within_the_stall() {
    let o = Origin::new("timers-silent");
    let pid = o.env.dir.join("home.pid");
    let script = "echo $$ > \"$0\"; exec sleep 1000";
    let (r, took) = via(&o, script, &[pid.to_str().unwrap()]);
    assert_eq!(r.code, 1);
    assert_eq!(
        (&r.json()["status"], &r.json()["code"]),
        (&json!("failed"), &json!("transport_failed"))
    );
    assert!(
        took >= Duration::from_secs(2) && took < Duration::from_secs(30),
        "{took:?}"
    );
    assert!(!still_sleeps(&pid), "the child is killed");
}

/// A child that answers and then ignores the end of its input is killed
/// after the grace, not waited on.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_child_that_outlives_bye_is_killed_after_the_grace() {
    let o = Origin::new("timers-grace");
    let file = o.env.dir.join("home.frames");
    fs::write(&file, frame(STATE, &state(&o.scope, "noop", Value::Null))).unwrap();
    let pid = o.env.dir.join("home.pid");
    let script = "echo $$ > \"$1\"; cat \"$0\"; exec sleep 1000";
    let args = [file.to_str().unwrap(), pid.to_str().unwrap()];
    let (r, took) = via(&o, script, &args);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "noop");
    assert!(
        took < Duration::from_secs(8),
        "the grace was not scaled: {took:?}"
    );
    assert!(!still_sleeps(&pid), "the child is killed after the grace");
}

/// A forced command whose home stops reading mid-object is
/// `transport_failed` once the stall passes: one error on stderr, and the
/// outcome in the state log.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_stdio_run_that_stalls_still_logs_its_outcome() {
    let o = Origin::new("timers-stdio");
    let x = pattern_object(&o.vault, 256 << 10, 0, None);
    append_record(
        &o.vault,
        "capture",
        &[WORK_A],
        None,
        Some(&x),
        &[],
        Value::Null,
    );
    let mut cmd = o.command(&["--stdio"]);
    cmd.env("HISTOR_FAILPOINT", SCALE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    // Home writes its answers ahead and never reads the sender's output.
    input
        .write_all(&frame(STATE, &state(&o.scope, "send", Value::Null)))
        .unwrap();
    input
        .write_all(&frame(NEED, &json!({ "ids": [x] })))
        .unwrap();
    let start = Instant::now();
    let code = exits_within(&mut child, Duration::from_secs(60));
    assert_eq!(code, Some(1), "after {:?}", start.elapsed());
    let mut err = Vec::new();
    child.stderr.take().unwrap().read_to_end(&mut err).unwrap();
    let e: Value = serde_json::from_slice(&err).unwrap();
    assert_eq!(e["code"], "transport_failed");
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["code"]),
        (&json!("failed"), &json!("transport_failed"))
    );
    drop(input);
}
