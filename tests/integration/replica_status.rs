//! `histor replica status` (§FS-replica.9 item 9): the sender's local state
//! per scope, read without the lock, even while a send holds it, and with
//! nothing written, with no transport started: under `--offline`, with no
//! program on `PATH`, and with no network at all. A record at half the cap
//! or more is flagged, a scope's last run is found however far back the
//! log holds it, and a state directory it cannot trust or decode is
//! refused.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::{append, canonical, Run, WORK_A};
use crate::replica_hold::{failed_run, quiet, NOWHERE};
use crate::replica_observe::ago;
use crate::replica_sender::*;

/// `histor --json [global] replica status --config <o's> [args]`, not run.
pub fn status_command(o: &Origin, global: &[&str]) -> Command {
    let cfg = o.config.to_str().unwrap();
    o.env
        .command(&[&["--json"], global, &["replica", "status", "--config", cfg]].concat())
}

/// Runs `cmd`: its exit and each scope's status document.
pub fn statuses(mut cmd: Command) -> (i32, Vec<Value>) {
    let out = cmd.output().unwrap();
    let r = Run {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: out.stderr,
    };
    assert!(
        r.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    let docs = (r.out().lines())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    (r.code, docs)
}

/// The one scope's status.
pub fn status(o: &Origin) -> Value {
    let (code, mut docs) = statuses(status_command(o, &[]));
    assert_eq!((code, docs.len()), (0, 1));
    docs.remove(0)
}

/// `cmd` run as the last argument of `prefix`, with its environment.
fn under(prefix: &[&str], cmd: &Command) -> Command {
    let mut w = Command::new(prefix[0]);
    w.args(&prefix[1..])
        .arg(cmd.get_program())
        .args(cmd.get_args());
    for (k, v) in cmd.get_envs() {
        match v {
            Some(v) => w.env(k, v),
            None => w.env_remove(k),
        };
    }
    if let Some(d) = cmd.get_current_dir() {
        w.current_dir(d);
    }
    w
}

/// Every file under `dir` with its bytes and mode, to show nothing changed.
fn snapshot(dir: &std::path::Path) -> Vec<(String, Vec<u8>, u32)> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        let (p, m) = (e.path(), e.metadata().unwrap());
        match m.is_dir() {
            true => out.extend(snapshot(&p)),
            false => out.push((p.display().to_string(), fs::read(&p).unwrap(), m.mode())),
        }
    }
    out.sort();
    out
}

/// A sender that never ran shows its origin and nothing else, and status
/// creates no state directory; after a session it shows the hold, the
/// receipt as regression evidence, the last run and the custody gap, and
/// the same under `--offline`, with no program on `PATH`, and with no
/// network, while the state directory is left as it was.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn status_shows_the_local_state_with_no_transport() {
    let o = Origin::new("status-local");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let r2 = append(&o.vault, &[WORK_A], Some(b"two\n"));
    let s = status(&o);
    assert!(!o.state.exists(), "status creates nothing");
    assert_eq!(
        (&s["schema"], &s["scope"], &s["origin"]),
        (
            &json!("histor.replica.status.v1"),
            &json!(o.scope),
            &head_of(2, &r2)
        )
    );
    for k in [
        "observed",
        "eligible",
        "next",
        "regression_evidence",
        "last",
        "sticky",
    ] {
        assert_eq!(s[k], Value::Null, "{k}");
    }
    assert_eq!(
        (&s["faults"], &s["gap"]),
        (&json!([]), &json!({"records": "2", "since": null}))
    );

    o.observe(&[(1, &r1, 25), (2, &r2, 1)]);
    let seen = o.observations();
    let mut p = Peer::spawn(o.unaged(&["--stdio"]));
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let before = snapshot(&o.state);
    let s = status(&o);
    assert_eq!(
        (&s["eligible"], &s["regression_evidence"]),
        (&head_of(1, &r1), &head_of(1, &r1))
    );
    assert_eq!(s["observed"], seen[1]);
    assert_eq!(
        (&s["next"]["seq"], &s["next"]["head"]),
        (&json!("2"), &json!(r2))
    );
    assert!(
        s["next"]["at"].as_str().unwrap() > ago(0).as_str(),
        "{}",
        s["next"]
    );
    assert_eq!(
        (&s["last"]["status"], &s["last"]["code"]),
        (&json!("sent"), &Value::Null)
    );
    let gap = json!({"records": "1", "since": seen[1]["first_seen"]});
    assert_eq!(
        (&s["gap"], &s["sticky"], &s["fault"]),
        (&gap, &Value::Null, &Value::Null)
    );
    let bytes = o.record_bytes(&r1).len().to_string();
    assert_eq!(
        (&s["record_bytes"], &s["capacity_flagged"]),
        (&json!(bytes), &json!(false))
    );

    let offline = statuses(status_command(&o, &["--offline"]));
    let mut bare = status_command(&o, &[]);
    bare.env("PATH", "/nonexistent");
    let bare = statuses(bare);
    let want = vec![s.clone()];
    for (code, docs) in [offline, bare] {
        assert_eq!((code, docs), (0, want.clone()));
    }
    let probe = Command::new("unshare")
        .args(["--user", "--map-current-user", "--net", "true"])
        .status();
    if probe.is_ok_and(|s| s.success()) {
        let prefix = ["unshare", "--user", "--map-current-user", "--net"];
        let (code, docs) = statuses(under(&prefix, &status_command(&o, &[])));
        assert_eq!((code, docs), (0, want));
    } else {
        // CI sets this where it lifts the namespace restriction: there the
        // no-network run is required, never skipped.
        let required = std::env::var_os("HISTOR_TEST_UNSHARE").is_some();
        assert!(!required, "unshare --net is unavailable");
    }
    assert_eq!(snapshot(&o.state), before, "status wrote nothing");
}

/// A largest record at 60% of the cap is flagged, one at 40% is not; a
/// scope's own sticky code shows.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_record_at_sixty_percent_of_the_cap_is_flagged() {
    let o = Origin::new("status-cap");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let n = o.record_bytes(&r1).len();
    let text = fs::read_to_string(&o.config).unwrap();
    for (percent, flagged) in [(60, true), (40, false)] {
        let cap = format!("max_record_bytes = {}", n * 100 / percent);
        fs::write(&o.config, text.replace("max_record_bytes = 65536", &cap)).unwrap();
        assert_eq!(status(&o)["capacity_flagged"], json!(flagged), "{percent}%");
    }
    fs::write(&o.config, &text).unwrap();
    let (code, _, _) = quiet(&o, "send", Value::Null);
    assert_eq!(code, 1, "regressed");
    let s = status(&o);
    let last = (&s["last"]["status"], &s["last"]["code"]);
    assert_eq!(
        last,
        (&json!("regressed"), &json!("replica_home_regressed"))
    );
    assert_eq!(s["sticky"], "replica_home_regressed");
}

/// A state directory others may write is `usage`, a state file that does
/// not decode is `io_failed`, exit 1, and a `--scope` no row names is
/// `scope_unknown`, exit 2.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn status_refuses_a_state_it_cannot_trust_or_read() {
    let o = Origin::new("status-refused");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    let refused = |mut cmd: Command| {
        let out = cmd.output().unwrap();
        let e: Value = serde_json::from_slice(&out.stderr).unwrap();
        (
            out.status.code().unwrap(),
            e["code"].as_str().unwrap().to_string(),
        )
    };
    let cfg = o.config.to_str().unwrap();
    let args = ["--scope", "nope", "replica", "status", "--config", cfg];
    assert_eq!(refused(o.env.command(&args)), (2, "scope_unknown".into()));
    let scope = o.state.join("scopes").join(&o.scope);
    fs::create_dir_all(&scope).unwrap();
    fs::write(scope.join("state.json"), "{}\n").unwrap();
    assert_eq!(refused(status_command(&o, &[])), (1, "io_failed".into()));
    fs::set_permissions(&o.state, fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(refused(status_command(&o, &[])), (2, "usage".into()));

    // §FS-replica.9 item 1: `--store` and a configuration it refuses are
    // `usage`, as for send; so is a state path that is a file or a symlink.
    let store = [
        "--store",
        "/nonexistent",
        "replica",
        "status",
        "--config",
        cfg,
    ];
    assert_eq!(refused(o.env.command(&store)), (2, "usage".into()));
    let bad = o.env.dir.join("bad.toml");
    fs::write(&bad, "schema = \"histor.sender.v1\"\nextra = 1\n").unwrap();
    let args = ["replica", "status", "--config", bad.to_str().unwrap()];
    assert_eq!(refused(o.env.command(&args)), (2, "usage".into()));
    let real = o.env.dir.join("state.real");
    fs::set_permissions(&o.state, fs::Permissions::from_mode(0o755)).unwrap();
    fs::rename(&o.state, &real).unwrap();
    fs::write(&o.state, b"").unwrap();
    assert_eq!(
        refused(status_command(&o, &[])),
        (2, "usage".into()),
        "a file"
    );
    fs::remove_file(&o.state).unwrap();
    std::os::unix::fs::symlink(&real, &o.state).unwrap();
    assert_eq!(
        refused(status_command(&o, &[])),
        (2, "usage".into()),
        "a link"
    );
}

/// An origin status cannot read shows a null `origin` and a null custody
/// gap count, and status still answers.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_unreadable_origin_is_null() {
    let o = Origin::new("status-no-origin");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    let gone = Path::new("/nonexistent/histor-vault");
    o.configure(&[("work", &o.scope.clone(), gone)], "");
    let s = status(&o);
    assert_eq!(
        (&s["origin"], &s["gap"]["records"]),
        (&Value::Null, &Value::Null)
    );
}

/// Status takes no lock: while a send holds it mid-session, so that a
/// second send is `lock_failed`, status answers at once.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn status_answers_while_a_send_holds_the_lock() {
    let o = Origin::new("status-locked");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    let start = Instant::now();
    let (code, docs) = statuses(status_command(&o, &[]));
    assert_eq!((code, docs.len()), (0, 1));
    assert!(start.elapsed() < Duration::from_secs(30), "no lock wait");
    let out = o.unaged(&["--via", NOWHERE]).output().unwrap();
    let e: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(e["code"], "lock_failed", "the send held the lock");
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
}

/// A scope's last run is found however far back the log holds it: behind
/// megabytes of another scope's runs and a line too long to read.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_last_run_far_back_in_the_log_is_found() {
    let o = Origin::new("status-log");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    failed_run(&o, &[]);
    let mut log = OpenOptions::new()
        .append(true)
        .open(o.state.join("log.jsonl"))
        .unwrap();
    log.write_all(&[b"x".repeat(100 << 10), b"\n".to_vec()].concat())
        .unwrap();
    let other = json!({"scope": "f".repeat(32), "status": "sent", "code": null});
    let line = canonical(&json!({"at": ago(1), "hold": "24h", "result": other}));
    log.write_all(&line.repeat((3 << 20) / line.len())).unwrap();
    let last = status(&o)["last"].clone();
    assert_eq!(
        (&last["status"], &last["code"]),
        (&json!("failed"), &json!("transport_failed"))
    );
}
