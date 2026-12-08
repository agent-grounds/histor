//! End to end, a real send over a real receive at the edges of the wire:
//! objects past one data frame, a session whose budget a unit passes, the
//! `--stdio` form cross-wired with receive, and several scopes in one
//! session, one of them not enrolled. Only a `failpoints` build reads the
//! self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::fixture::has_git;
use crate::replica_pair::{ended, event, level, Pair};
use crate::replica_wire::isolated;

const MIB: usize = 1 << 20;

/// Writes `n` bytes no compressor shrinks at `path`, from a xorshift seeded
/// by `seed`, a piece at a time, so the test holds none of them.
fn noise(path: &Path, n: usize, seed: u64) {
    let mut x = seed | 1;
    let mut f = BufWriter::new(File::create(path).unwrap());
    for _ in 0..n {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        f.write_all(&[(x >> 24) as u8]).unwrap();
    }
    f.flush().unwrap();
}

/// §FS-replica.4 item 1 §FS-replica.5 item 4 §FS-replica.6 item 4: a
/// revision's bundle of one and a half data frames streams whole; the
/// next, self-contained and so of three, fits the session's budget alone
/// but not what the earlier units left of it, so home refuses its unit
/// `budget_exceeded` at the bundle's header, discards the frames the
/// sender had sent on, and the next session sends it. Home keeps every
/// unit it admitted before.
#[test]
fn units_past_one_data_frame_and_past_the_session_budget() {
    if !isolated("replica_e2e_wire::units_past_one_data_frame_and_past_the_session_budget") {
        return;
    }
    if !has_git() {
        return;
    }
    let p = Pair::with(
        "e2e-big",
        &[
            ("max_object_bytes = 1048576", "max_object_bytes = 4194304"),
            ("session_bytes = 16777216", "session_bytes = 3670016"),
        ],
    );
    noise(&p.app.join("big1.bin"), 3 * MIB / 2, 1);
    p.keep_written("big1.bin");
    let at = p.origin_head();
    noise(&p.app.join("big2.bin"), 3 * MIB / 2, 2);
    p.keep_written("big2.bin");
    let (code, r) = p.send();
    let refused = ("refused", &json!("budget_exceeded"));
    assert_eq!((code, ended(&r)), (1, refused), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(3), &at));
    level(&p, &at, &[]);
    let unit = event("unit", "");
    let lines = [
        event("offered", "send"),
        unit.clone(),
        unit.clone(),
        unit.clone(),
        event("refused", "budget_exceeded"),
    ];
    assert_eq!(p.events(0), lines);

    let (code, r) = p.send();
    let head = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(1), &head));
    level(&p, &head, &[]);
}

/// §FS-replica.1 item 1 §FS-replica.9 item 7: `send --stdio`, its stdin and
/// stdout cross-wired with a receive's, admits the scope; it prints
/// nothing, and its outcome is in the state log.
#[test]
fn send_over_stdio_cross_wired_with_receive() {
    if !isolated("replica_e2e_wire::send_over_stdio_cross_wired_with_receive") {
        return;
    }
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-stdio");
    let mut rx = p
        .home
        .command(&[])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let tx =
        p.o.command(&["--stdio"])
            .stdin(Stdio::from(rx.stdout.take().unwrap()))
            .stdout(Stdio::from(rx.stdin.take().unwrap()))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
    let rx = rx.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&tx.stderr);
    assert_eq!((tx.status.code(), tx.stdout.len()), (Some(0), 0), "{err}");
    assert!(err.is_empty(), "{err}");
    assert_eq!(
        rx.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&rx.stderr)
    );
    let head = p.origin_head();
    let r = &p.o.logged()[0];
    assert_eq!((ended(r), &r["receipt"]), (("sent", &Value::Null), &head));
    level(&p, &head, &[]);
}

/// §FS-replica.4 items 2-4 §FS-replica.9 items 6-7: three scopes in one
/// session, one of them not enrolled at home: the two enrolled are sent,
/// the third is refused `scope_forbidden` while they proceed, the run
/// exits 1 with a result for each, and the next run, which offers them
/// from the rotation on, is a no-op for both.
#[test]
fn several_scopes_in_one_session_one_not_enrolled() {
    if !isolated("replica_e2e_wire::several_scopes_in_one_session_one_not_enrolled") {
        return;
    }
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-scopes");
    let env = &p.o.env;
    env.scope("side", &[], &[&p.app], &[]);
    env.scope("stray", &[], &[&p.app], &[]);
    let id = |name: &str| {
        let v = env.vault(name);
        let g = crate::common::read_record(&v, &crate::common::head(&v));
        (g["scope"].as_str().unwrap().to_string(), v)
    };
    let (side, side_vault) = id("side");
    let (stray, stray_vault) = id("stray");
    let r = env.histor_in(&p.app, &["begin", "--scope", "side"], &[], b"");
    assert_eq!(r.code, 0);
    let policy = crate::common::read_record(&side_vault, &crate::common::head(&side_vault));
    let policy = policy["policy"]
        .as_str()
        .unwrap()
        .trim_start_matches("object:");
    let ours = p.policy.trim_start_matches("object:");
    let text = p
        .home
        .enrollment_text(&[&p.o.scope, &side], &crate::replica_peer::verifier())
        .replace(
            "policies = []",
            &format!("policies = [\"{ours}\", \"{policy}\"]"),
        );
    crate::replica_peer::read_only(&p.home.enrollment, text.as_bytes());
    p.home
        .control(&side, &crate::replica_peer::epoch_control(&side, 1));
    let rows = [
        ("work", p.o.scope.as_str(), p.o.vault.as_path()),
        ("side", side.as_str(), side_vault.as_path()),
        ("stray", stray.as_str(), stray_vault.as_path()),
    ];
    p.o.configure(&rows, "");

    let results = |cmd: &mut Command| -> (i32, Vec<Value>) {
        let out = cmd.output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let values = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        (out.status.code().unwrap(), values)
    };
    let (code, rs) = results(&mut p.command(&[]));
    assert_eq!(code, 1);
    let by: Vec<(&str, &str, &Value)> = rs
        .iter()
        .map(|r| {
            (
                r["scope"].as_str().unwrap(),
                r["status"].as_str().unwrap(),
                &r["code"],
            )
        })
        .collect();
    let forbidden = json!("scope_forbidden");
    assert_eq!(
        by,
        [
            (p.o.scope.as_str(), "sent", &Value::Null),
            (side.as_str(), "sent", &Value::Null),
            (stray.as_str(), "refused", &forbidden),
        ]
    );
    level(&p, &p.origin_head(), &[]);
    let at_home = crate::replica_wire::vault(&p.home, &side);
    assert_eq!(
        crate::common::head(&at_home),
        crate::common::head(&side_vault)
    );
    assert!(!crate::replica_wire::vault(&p.home, &stray).exists());

    let (code, rs) = results(&mut p.command(&[]));
    assert_eq!(code, 1);
    let order: Vec<&str> = rs.iter().map(|r| r["scope"].as_str().unwrap()).collect();
    assert_eq!(order, [side.as_str(), stray.as_str(), p.o.scope.as_str()]);
    let statuses: Vec<&str> = rs.iter().map(|r| r["status"].as_str().unwrap()).collect();
    assert_eq!(statuses, ["noop", "refused", "noop"]);
}
