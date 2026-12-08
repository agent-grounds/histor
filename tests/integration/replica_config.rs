//! What `send` reads before any scope (§FS-replica.9 items 1, 3 and 6): a
//! configuration that is a FIFO, a symlink or past 1 MiB is `usage`; the
//! state directory's modes hold whatever the umask; the rotation offers the
//! next scope first and a `--scope` run leaves it alone; and `--offline`
//! and `--hold` take the forms they allow (§FS-cli.2 item 3).

use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::{append, head, read_record, Run, WORK_A};
use crate::replica_sender::*;

fn send(o: &Origin, global: &[&str], config: &std::path::Path, rest: &[&str]) -> Run {
    let cfg = config.to_str().unwrap();
    let args = [global, &["replica", "send", "--config", cfg], rest].concat();
    o.env.histor(&args)
}

/// A configuration that is a FIFO is refused at once, never waited on; a
/// symlink to a valid one, and one past 1 MiB, are `usage` too.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_configuration_that_is_no_small_regular_file_is_usage() {
    let o = Origin::new("config-gate");
    let fifo = o.env.dir.join("fifo.toml");
    assert!(Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());
    let start = Instant::now();
    let r = send(&o, &[], &fifo, &["--stdio"]);
    assert_eq!((r.code, r.error()["code"].clone()), (2, json!("usage")));
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "a FIFO is never read"
    );
    let link = o.env.dir.join("link.toml");
    symlink(&o.config, &link).unwrap();
    let r = send(&o, &[], &link, &["--stdio"]);
    assert_eq!((r.code, r.error()["code"].clone()), (2, json!("usage")));
    let big = o.env.dir.join("big.toml");
    let mut w = std::io::BufWriter::new(fs::File::create(&big).unwrap());
    w.write_all(&fs::read(&o.config).unwrap()).unwrap();
    for _ in 0..110_000 {
        w.write_all(b"# padding\n").unwrap();
    }
    w.flush().unwrap();
    drop(w);
    let r = send(&o, &[], &big, &["--stdio"]);
    assert_eq!((r.code, r.error()["code"].clone()), (2, json!("usage")));
    assert!(!o.state.exists(), "nothing touched the state directory");
}

/// The command under a umask of 077.
fn under_umask(cmd: &Command) -> Command {
    let mut w = Command::new("/bin/sh");
    w.arg("-c")
        .arg("umask 077 && exec \"$0\" \"$@\"")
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

/// Two scopes: this origin's and a second vault's. The second's id.
fn two_scopes(o: &Origin) -> String {
    let second = o.env.init("second");
    let id = read_record(&second, &head(&second))["scope"]
        .as_str()
        .unwrap()
        .to_string();
    o.configure(
        &[("work", &o.scope, &o.vault), ("second", &id, &second)],
        "",
    );
    id
}

/// One session in which home answers `noop` for each scope the hello
/// offers: the offered ids, in order.
fn level(mut p: Peer) -> Vec<String> {
    let hello = p.expect(HELLO);
    let ids: Vec<String> = hello["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["scope"].as_str().unwrap().to_string())
        .collect();
    for id in &ids {
        p.send(STATE, &state(id, "noop", Value::Null));
    }
    for _ in &ids {
        p.expect(NEXT);
    }
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    ids
}

/// Under a umask of 077, every directory the sender makes is still 0755
/// and every file it writes 0644, so the owner can read its state. The
/// first run, whose record has not passed the hold, makes the directories
/// and the observations; the second, aged, stores a receipt.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_state_modes_hold_whatever_the_umask() {
    let o = Origin::new("config-umask");
    let r1 = append(&o.vault, &[WORK_A], Some(b"umask\n"));
    let id2 = two_scopes(&o);
    let mut p = Peer::spawn(under_umask(&o.unaged(&["--stdio"])));
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "noop", Value::Null));
    p.send(STATE, &state(&id2, "noop", Value::Null));
    p.expect(NEXT);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(o.logged()[0]["status"], "held");
    let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let scope = o.state.join("scopes").join(&o.scope);
    for d in [o.state.clone(), o.state.join("scopes"), scope.clone()] {
        assert_eq!(mode(&d), 0o755, "{d:?}");
    }
    for f in ["log.jsonl", "rotation", "lock"].map(|n| o.state.join(n)) {
        assert_eq!(mode(&f), 0o644, "{f:?}");
    }
    assert_eq!(mode(&scope.join("observations.json")), 0o644);

    let mut p = Peer::spawn(under_umask(&o.command(&["--stdio"])));
    let hello = p.expect(HELLO);
    let ids: Vec<String> = (hello["scopes"].as_array().unwrap().iter())
        .map(|s| s["scope"].as_str().unwrap().to_string())
        .collect();
    for id in &ids {
        let verdict = if *id == o.scope { "send" } else { "noop" };
        p.send(STATE, &state(id, verdict, Value::Null));
    }
    for id in &ids {
        if *id == o.scope {
            p.unit(&o, &[(1, &r1)], &mut Default::default());
        }
        p.expect(NEXT);
    }
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(mode(&scope.join("state.json")), 0o644);
}

/// The rotation offers the next scope first on the next run; a run that
/// `--scope` narrows offers that scope alone and leaves the rotation.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_rotation_offers_the_next_scope_first() {
    let o = Origin::new("config-rotation");
    let id2 = two_scopes(&o);
    assert_eq!(level(o.stdio(&[])), [o.scope.clone(), id2.clone()]);
    assert_eq!(level(o.stdio(&[])), [id2.clone(), o.scope.clone()]);
    let rotation = fs::read_to_string(o.state.join("rotation")).unwrap();
    assert_eq!(rotation, format!("{}\n", o.scope));
    let mut cmd = o
        .env
        .command(&["--scope", "second", "replica", "send", "--config"]);
    cmd.arg(&o.config).arg("--stdio");
    assert_eq!(level(Peer::spawn(cmd)), [id2]);
    assert_eq!(
        fs::read_to_string(o.state.join("rotation")).unwrap(),
        rotation
    );
}

/// `--offline` allows `--stdio`, and `--hold 48h` from a pipe is accepted;
/// `--hold 1d` is no DURATION and is `usage`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn offline_stdio_and_a_long_hold_reach_the_hello() {
    let o = Origin::new("config-forms");
    let mut cmd = o.env.command(&["--offline", "replica", "send", "--config"]);
    cmd.arg(&o.config).arg("--stdio");
    level(Peer::spawn(cmd));
    level(o.stdio(&["--hold", "48h"]));
    let r = send(&o, &[], &o.config, &["--stdio", "--hold", "1d"]);
    assert_eq!((r.code, r.error()["code"].clone()), (2, json!("usage")));
}
