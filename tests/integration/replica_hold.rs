//! The hold and rewritten history against `histor replica send`
//! (§FS-replica.9 items 3-4, §FS-replica.13 item 6): a seeded `first_seen`,
//! with no clock of the sender's overridden, decides what is sent; a
//! record's own time never does; a run whose transport never starts still
//! observes; and each fork, a truncation and a regressed home stick to the
//! scope over later runs, `--hold 0` from a terminal included.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::common::{append, canonical, event, set_head, write_record, Env, WORK_A, WORK_B};
use crate::fixture::rhei_root;
use crate::replica_observe::ago;
use crate::replica_sender::*;

/// A transport that does not exist: `--via` never starts.
pub const NOWHERE: &str = "/nonexistent/histor-transport";

/// One run over [`NOWHERE`], `extra` before `--via`: its exit and result.
pub fn failed_run(o: &Origin, extra: &[&str]) -> (i32, Value) {
    let out = o
        .unaged(&[extra, &["--via", NOWHERE]].concat())
        .output()
        .unwrap();
    (out.status.code().unwrap(), o.logged().remove(0))
}

/// Runs `cmd` with a terminal on its stdin, under script(1): its exit.
pub fn on_terminal(cmd: &Command) -> i32 {
    let quote = |s: &OsStr| format!("'{}'", s.to_str().unwrap().replace('\'', "'\\''"));
    let line: Vec<String> = std::iter::once(cmd.get_program())
        .chain(cmd.get_args())
        .map(quote)
        .collect();
    let mut w = Command::new("script");
    w.args(["-q", "-e", "-c", &line.join(" "), "/dev/null"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in cmd.get_envs() {
        match v {
            Some(v) => w.env(k, v),
            None => w.env_remove(k),
        };
    }
    if let Some(d) = cmd.get_current_dir() {
        w.current_dir(d);
    }
    w.status().unwrap().code().unwrap()
}

/// The hold the last run logged.
pub fn logged_hold(o: &Origin) -> Value {
    let text = fs::read_to_string(o.state.join("log.jsonl")).unwrap();
    let last: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    last["hold"].clone()
}

/// One session over `--stdio`, unaged, in which home answers `verdict` at
/// `home` and the sender sends no unit: the exit, the hello's one scope
/// and the result.
pub fn quiet(o: &Origin, verdict: &str, home: Value) -> (i32, Value, Value) {
    let mut p = Peer::spawn(o.unaged(&["--stdio"]));
    let hello = p.expect(HELLO);
    p.send(STATE, &state(&o.scope, verdict, home));
    p.expect(NEXT);
    p.expect(BYE);
    let (code, _) = p.finish();
    (code, hello["scopes"][0].clone(), o.logged().remove(0))
}

fn ended(r: &Value) -> (&Value, &Value) {
    (&r["status"], &r["code"])
}

/// 25 h after its first sight a record is sent, 23 h after it is held, and
/// a home that holds what has passed is `held`, not `noop`, while a record
/// past it waits. A head seen before keeps its first sight.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_record_seen_25_hours_ago_is_sent_and_one_seen_23_hours_ago_is_held() {
    let o = Origin::new("hold-seeded");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
    o.observe(&[(1, &r1, 23), (2, &r2, 23)]);
    let before = o.observations();
    let (code, hello, r) = quiet(&o, "noop", Value::Null);
    assert_eq!(
        (&hello["offer"], &hello["kinds"]),
        (&Value::Null, &json!([]))
    );
    assert_eq!((code, ended(&r)), (0, (&json!("held"), &Value::Null)));
    assert_eq!((&r["eligible"], &r["units"]), (&Value::Null, &json!(0)));
    assert_eq!(o.observations(), before, "each keeps its first sight");
    assert_eq!(logged_hold(&o), "24h");

    o.observe(&[(1, &r1, 25), (2, &r2, 23)]);
    let mut p = Peer::spawn(o.unaged(&["--stdio"]));
    let hello = p.expect(HELLO);
    assert_eq!(hello["scopes"][0]["offer"], head_of(1, &r1));
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["eligible"]),
        (&json!("sent"), &head_of(1, &r1))
    );

    let (code, _, r) = quiet(&o, "noop", head_of(1, &r1));
    assert_eq!((code, ended(&r)), (0, (&json!("held"), &Value::Null)));
    let heads: Vec<Value> = o.observations().iter().map(|v| v["head"].clone()).collect();
    assert_eq!(heads, [json!(r2)], "the receipt pruned what it covers");
}

/// A record whose body is dated decades back still waits a day from the
/// sender's first sight of it: no record time is read.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_backdated_body_time_still_waits() {
    let o = Origin::new("hold-backdated");
    let mut body = event(json!({}), json!({}));
    body["observed_at"] = json!("2001-01-01T00:00:00Z");
    let r1 = append(&o.vault, &[WORK_A], Some(&canonical(&body)));
    let (code, hello, r) = quiet(&o, "noop", Value::Null);
    assert_eq!(hello["offer"], Value::Null);
    assert_eq!((code, ended(&r)), (0, (&json!("held"), &Value::Null)));
    let obs = o.observations();
    assert_eq!(obs.len(), 1);
    assert_eq!(obs[0]["head"], json!(r1));
    let first = obs[0]["first_seen"].as_str().unwrap();
    assert!(first > ago(1).as_str(), "first seen now: {first}");
}

/// A run whose `--via` program does not exist has still observed; a fork
/// made between two such runs is `origin_rewritten` on the second, and the
/// code is stored as the scope's own.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_failed_transport_still_observes_and_a_fork_between_two_is_rewritten() {
    let o = Origin::new("hold-failed");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
    let (code, r) = failed_run(&o, &[]);
    assert_eq!(
        (code, ended(&r)),
        (1, (&json!("failed"), &json!("transport_failed")))
    );
    let obs = o.observations();
    assert_eq!((obs.len(), &obs[0]["head"]), (1, &json!(r2)));
    let fork = write_record(&o.vault, &r1, &[WORK_B], None);
    set_head(&o.vault, &fork);
    let (code, r) = failed_run(&o, &[]);
    assert_eq!(
        (code, ended(&r)),
        (1, (&json!("rewritten"), &json!("origin_rewritten")))
    );
    assert_eq!(r["detail"], Value::Null, "a fork at the observed seq");
    assert_eq!(o.stored()["sticky"], json!({"code": "origin_rewritten"}));
}

/// An equal-seq fork, a longer fork and a truncation are each
/// `origin_rewritten`, and it sticks over three more runs after `HEAD` is
/// put back: one whose transport fails, one whose hello carries the code
/// and offers no unit, and `--hold 0` from a terminal.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn each_fork_and_a_truncation_is_rewritten_and_sticks() {
    let cases = [
        ("equal", Value::Null),
        ("longer", Value::Null),
        ("cut", json!("truncated")),
    ];
    for (case, detail) in cases {
        let o = Origin::new(&format!("hold-{case}"));
        let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
        let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
        failed_run(&o, &[]);
        match case {
            "cut" => set_head(&o.vault, &r1),
            _ => {
                let mut f = write_record(&o.vault, &r1, &[WORK_B], None);
                if case == "longer" {
                    f = write_record(&o.vault, &f, &[WORK_B], None);
                }
                set_head(&o.vault, &f);
            }
        }
        let rewritten = (&json!("rewritten"), &json!("origin_rewritten"));
        let (code, r) = failed_run(&o, &[]);
        assert_eq!(
            (code, ended(&r), &r["detail"]),
            (1, rewritten, &detail),
            "{case}"
        );
        set_head(&o.vault, &r2);
        let (code, r) = failed_run(&o, &[]);
        assert_eq!((code, ended(&r)), (1, rewritten), "{case}");
        let (code, hello, r) = quiet(&o, "send", Value::Null);
        assert_eq!((code, ended(&r)), (1, rewritten), "{case}");
        let sticky = json!({"code": "origin_rewritten", "fault": null});
        assert_eq!((&hello["sticky"], &hello["kinds"]), (&sticky, &json!([])));
        let code = on_terminal(&o.unaged(&["--hold", "0", "--via", NOWHERE]));
        assert_eq!((code, logged_hold(&o)), (1, json!("0")), "{case}");
        assert_eq!(ended(&o.logged()[0]), rewritten, "{case}");
    }
}

/// A home that answers below the stored receipt is `regressed`, and stays
/// so over three more runs in which it answers at the receipt again.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_regressed_home_sticks() {
    let o = Origin::new("hold-regressed");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let regressed = (&json!("regressed"), &json!("replica_home_regressed"));
    let (code, _, r) = quiet(&o, "send", Value::Null);
    assert_eq!((code, ended(&r)), (1, regressed));
    for _ in 0..3 {
        let (code, hello, r) = quiet(&o, "noop", head_of(1, &r1));
        assert_eq!((code, ended(&r)), (1, regressed));
        let sticky = json!({"code": "replica_home_regressed", "fault": null});
        assert_eq!(hello["sticky"], sticky);
    }
    assert_eq!(o.stored()["receipt"], head_of(1, &r1), "the receipt stays");
}

/// `--hold 0` from a pipe is `usage`, before anything is read or written.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_short_hold_from_a_pipe_is_usage() {
    let o = Origin::new("hold-pipe");
    let out = o
        .unaged(&["--hold", "0", "--via", NOWHERE])
        .stdin(Stdio::piped())
        .output()
        .unwrap();
    let e: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!((out.status.code(), &e["code"]), (Some(2), &json!("usage")));
    assert!(!o.state.exists(), "nothing touched the state directory");
}

/// A disposal while the hold is pending runs as one before any sender ran,
/// and leaves the sender's state as it was: disposal reads the origin's
/// own receipt, never the sender's (§FS-replica.9 item 10).
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_disposal_while_the_hold_is_pending_is_unchanged() {
    let env = Env::new("hold-dispose");
    let plans = env.dir.join("plans");
    for (d, s) in [("a", "s-1"), ("b", "s-2")] {
        let t = env.dir.join(format!("sessions/{s}.jsonl"));
        rhei_root(&plans.join(d), s, &t);
    }
    env.scope("work", &[&plans], &[], &[]);
    let vault = env.vault("work");
    let o = Origin::with(env, vault);
    let dispose = |d: &str| {
        let root = plans.join(d);
        let args = [
            "--json",
            "keep",
            "--dispose",
            root.to_str().unwrap(),
            "--require-held",
        ];
        let r = o.env.histor(&args);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let v = r.json();
        (v["status"].clone(), v["items"].as_array().unwrap().len())
    };
    let before = dispose("a");
    failed_run(&o, &[]);
    assert!(o.observations()[0]["first_seen"].as_str().unwrap() > ago(1).as_str());
    let state = |f: &str| fs::read(o.state.join(f)).unwrap();
    let kept = (state("log.jsonl"), o.observations());
    assert_eq!(dispose("b"), before);
    assert_eq!((state("log.jsonl"), o.observations()), kept);
}

/// §FS-replica.9 item 3: `--hold 0` from a terminal sends records first
/// seen in this very run, through a real home, and logs the hold as `0`.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_zero_hold_from_a_terminal_sends_what_was_just_seen() {
    if !crate::fixture::has_git() {
        return;
    }
    let p = crate::replica_pair::Pair::new("hold-zero");
    let mut cmd = p.o.env.command(&["--json", "replica", "send", "--config"]);
    cmd.arg(&p.o.config)
        .args([
            "--hold",
            "0",
            "--via",
            env!("CARGO_BIN_EXE_histor"),
            "replica",
        ])
        .args(["receive", "--enrollment"])
        .arg(&p.home.enrollment);
    assert!(!p.o.state.exists(), "no observation is older than this run");
    assert_eq!(on_terminal(&cmd), 0);
    let r = p.o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["receipt"]),
        (&json!("sent"), &p.origin_head())
    );
    assert_eq!(logged_hold(&p.o), "0");
}
