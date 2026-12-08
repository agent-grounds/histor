//! A crash at every failpoint a pipe pair reaches: the point is armed to
//! pause, which proves it was reached, and the process stopped there is
//! killed with SIGKILL, so nothing it would have done next is done. Then
//! the checks a crash owes, and the retry. The two points no pipe pair
//! reaches, a restore's publication and the sender's acceptance of an
//! epoch, are crashed by the integration tests the manifest names, with the
//! checks that apply there. §FS-acceptance.7 items 2, 3 and 6
#![warn(dead_code, unused_imports)]

use std::process::Stdio;
use std::time::Duration;

use crate::after::{after_crash, home_head, retried, scratch};
use crate::common::{object_path, sha256};
use crate::fixture::has_git;
use crate::pool::Job;
use crate::procs::{children, exit_within, gone_within, kill, reached};
use crate::replica_pair::Pair;
use crate::units::chain;

/// What home and the origin hold before the crashing run.
#[derive(Clone, Copy, Debug)]
pub enum Stage {
    /// Nothing at home: the run makes the epoch's vault.
    First,
    /// Home holds the origin's first two records; the run sends a third.
    Later,
    /// Home holds them, one object corrupt and listed for repair.
    Repair,
    /// Home holds two bodies its origin erased since under one intent, the
    /// bundles of both revisions carrying b.txt's blob; erase-confirm
    /// deletes them. §FS-revisions.6 item 4 §FS-erase.4
    Confirm,
    /// Home holds the first two records; the run sends one unit of three, a
    /// capture extended through the erasure of its body. §FS-replica.5 item 1
    Extended,
}

/// Each crash: the point, what home holds first, and the directives.
pub const CRASHES: &[(&str, Stage, &str)] = &[
    ("epoch.after_vault_create", Stage::First, ""),
    ("epoch.after_genesis_record", Stage::First, ""),
    (
        "epoch.after_head_removed",
        Stage::First,
        "admit.after_restage=edquot",
    ),
    ("admit.after_lock", Stage::First, ""),
    ("admit.after_restage", Stage::First, ""),
    ("admit.after_object_publish", Stage::First, ""),
    ("admit.after_records_publish", Stage::First, ""),
    ("admit.after_head_rename", Stage::First, ""),
    ("admit.after_head", Stage::First, ""),
    ("receive.after_buffer", Stage::First, ""),
    ("send.before_cut", Stage::First, ""),
    ("send.between_object_and_commit", Stage::First, ""),
    ("send.after_commit_before_receipt_read", Stage::First, ""),
    ("send.after_receipt_read_before_state", Stage::First, ""),
    ("send.mid_state_rename", Stage::First, ""),
    ("admit.after_lock", Stage::Later, ""),
    ("admit.after_restage", Stage::Later, ""),
    ("admit.after_object_publish", Stage::Later, ""),
    ("admit.after_records_publish", Stage::Later, ""),
    ("admit.after_head_rename", Stage::Later, ""),
    ("admit.after_head", Stage::Later, ""),
    ("receive.after_buffer", Stage::Later, ""),
    (
        "session.before_cleanup",
        Stage::Later,
        "receive.after_buffer=enospc",
    ),
    ("send.before_cut", Stage::Later, ""),
    ("send.between_object_and_commit", Stage::Later, ""),
    ("send.after_commit_before_receipt_read", Stage::Later, ""),
    ("send.after_receipt_read_before_state", Stage::Later, ""),
    ("send.mid_state_rename", Stage::Later, ""),
    ("admit.after_records_publish", Stage::Extended, ""),
    ("admit.after_head_rename", Stage::Extended, ""),
    ("repair.after_replace", Stage::Repair, ""),
    ("erase_confirm.after_delete_one", Stage::Confirm, ""),
];

/// The points [`CRASHES`] reaches.
pub fn points() -> Vec<&'static str> {
    let mut out: Vec<&str> = CRASHES.iter().map(|(p, _, _)| *p).collect();
    out.sort();
    out.dedup();
    out
}

/// One job per crash.
pub fn jobs() -> Vec<Job> {
    CRASHES
        .iter()
        .map(|&(point, stage, extra)| {
            let name = format!("{point} ({stage:?})");
            let job: Box<dyn FnOnce() + Send> = Box::new(move || crash(point, stage, extra));
            (name, job)
        })
        .collect()
}

/// The pair, brought to `stage`; for `Confirm`, the intent to confirm.
fn staged(point: &str, stage: Stage) -> (Pair, Option<String>) {
    let p = Pair::new(&format!("crash-{point}-{stage:?}"));
    if matches!(stage, Stage::First) {
        return (p, None);
    }
    assert_eq!(p.send().0, 0, "the first send");
    match stage {
        Stage::Later => {
            p.keep("c.txt");
        }
        Stage::Repair => {
            let bind = crate::common::head(&p.o.vault);
            let capture = crate::common::read_record(&p.o.vault, &bind)["parent"].clone();
            let body = p.body(capture.as_str().unwrap());
            crate::replica_repair::corrupt(&p.epoch(), &body);
            crate::replica_repair::repair_list(&p.home, &p.o.scope, vec![body]);
        }
        Stage::Confirm => {
            let bundles = [p.body(&p.keep("c.txt")), p.body(&chain(&p)[1].0)];
            assert_eq!(p.send().0, 0, "the capture's send");
            p.erase(&format!("object:{}", sha256(b"b.txt\n")));
            assert_eq!(p.send().0, 0, "the erasure's send");
            let held = |b: &String| object_path(&p.epoch(), b).exists();
            assert!(bundles.iter().all(held), "two targets at home");
            let intent = p.o.stored()["intents"][0]["intent"].clone();
            return (p, intent.as_str().map(String::from));
        }
        Stage::Extended => {
            let capture = p.keep("x.txt");
            p.erase(&p.body(&capture));
        }
        Stage::First => unreachable!(),
    }
    (p, None)
}

/// Crashes at `point` after `stage`, `extra` directives beside it, then
/// checks what is left and retries.
fn crash(point: &str, stage: Stage, extra: &str) {
    if !has_git() {
        panic!("the proof needs git");
    }
    let (p, intent) = staged(point, stage);
    let what = format!("{point} ({stage:?})");
    // The extended unit's body travels `gone`, so home holds it erased.
    let mut left = Vec::new();
    if matches!(stage, Stage::Extended) {
        left.push("erased");
    }
    // After `HEAD`, the derived files stay stale until an append, which the
    // retry of a last unit has none of. §FS-verify.3 §FS-append.1
    if point == "admit.after_head_rename" && matches!(stage, Stage::Later | Stage::Extended) {
        left.push("index_stale");
    }
    let before = home_head(&p);
    let pause = scratch(&p, "pause");
    let directives = [extra, &format!("{point}=pause")].join(",");
    let directives = directives.trim_start_matches(',');
    let env = [
        ("HISTOR_FAILPOINT", directives),
        ("HISTOR_FAILPOINT_PAUSE", pause.to_str().unwrap()),
    ];
    let mut cmd = match &intent {
        Some(intent) => confirm(&p, intent),
        None => p.command(&[]),
    };
    cmd.envs(env).stdout(Stdio::null()).stderr(Stdio::null());
    let mut run = cmd.spawn().unwrap();
    let limit = Duration::from_secs(60);
    if let Err(why) = reached(&pause.join(point), &mut run, limit) {
        let _ = run.kill();
        let _ = run.wait();
        panic!("{what}: the point was never reached: {why}");
    }
    let receivers = children(run.id());
    let home_side = !point.starts_with("send.") && intent.is_none();
    match home_side {
        true => kill(*receivers.first().expect("the receive the sender started")),
        false => kill(run.id()),
    }
    assert!(exit_within(&mut run, limit).is_some(), "{what}: the run");
    for r in receivers {
        assert!(
            gone_within(r, limit),
            "{what}: the receive outlived its sender"
        );
    }
    after_crash(&p, before.as_deref(), &what);
    match intent {
        Some(intent) => {
            let out = confirm(&p, &intent).output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{what}: erase-confirm again");
            retried(&p, &erased(&p), &what);
        }
        None => retried(&p, &left, &what),
    }
}

/// `histor --json replica erase-confirm` of `intent` in epoch 1.
fn confirm(p: &Pair, intent: &str) -> std::process::Command {
    let mut cmd = p
        .home
        .env
        .command(&["--json", "replica", "erase-confirm", "--enrollment"]);
    let hex = intent.trim_start_matches("record:");
    cmd.arg(&p.home.enrollment).args([&p.o.scope, "1", hex]);
    cmd
}

/// The findings a home whose host confirmed every erasure has: `erased`,
/// informational, for each erased object a record names.
fn erased(p: &Pair) -> Vec<&'static str> {
    let found = crate::replica_repair::findings(&p.home, &p.epoch());
    let all_erased = found.iter().all(|f| f == "erased");
    assert!(
        all_erased,
        "only erased objects after erase-confirm: {found:?}"
    );
    vec!["erased"; found.len()]
}
