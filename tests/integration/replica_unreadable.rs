//! State the sender cannot decode is never read as none (§FS-replica.9
//! items 6 and 9, §FS-replica.13 item 6): a `faults.json` that is empty,
//! not JSON, or whose entries do not chain offers no scope and fails the
//! run, so a torn file never lifts the organization's suspension; an
//! `observations.json` that is not canonical or holds more than 4096 fails
//! its scope, so no observation is silently dropped; a `state.json` whose
//! sticky code is unknown or carries another field fails its scope; and
//! status refuses each as `io_failed`, exit 1.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;

use serde_json::{json, Value};

use crate::common::{append, canonical, WORK_A};
use crate::replica_hold::failed_run;
use crate::replica_observe::ago;
use crate::replica_sender::*;
use crate::replica_status::status_command;

/// Status's exit and error code.
fn status_refused(o: &Origin) -> (i32, Value) {
    let out = status_command(o, &[]).output().unwrap();
    let e: Value = serde_json::from_slice(&out.stderr).unwrap();
    (out.status.code().unwrap(), e["code"].clone())
}

fn io_failed() -> (i32, Value) {
    (1, json!("io_failed"))
}

/// An origin with one capture and a state directory of its own, written
/// as the sender would make it.
fn origin(tag: &str) -> Origin {
    let o = Origin::new(tag);
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    fs::create_dir_all(o.state.join("scopes").join(&o.scope)).unwrap();
    fs::set_permissions(&o.state, fs::Permissions::from_mode(0o755)).unwrap();
    o
}

/// Faults that do not decode, or whose `prior` links do not chain, offer
/// no scope: the hello is empty and the run fails `io_failed`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn faults_it_cannot_read_offer_no_scope() {
    let entry = |prior: Value| {
        json!({"organization": "demo", "cause": "request", "scope": "0".repeat(32),
               "epoch": "1", "at": ago(1), "prior": prior})
    };
    let broken = canonical(&json!([entry(Value::Null), entry(json!("e".repeat(64)))]));
    let cases = [
        ("empty", b"[]\n".to_vec()),
        ("garbage", b"not json\n".to_vec()),
        ("prior", broken),
    ];
    for (case, bytes) in cases {
        let o = origin(&format!("bad-faults-{case}"));
        fs::write(o.state.join("faults.json"), &bytes).unwrap();
        let mut p = o.stdio(&[]);
        let hello = p.expect(HELLO);
        assert_eq!(hello["scopes"], json!([]), "{case}: nothing offered");
        p.expect(BYE);
        let (code, err) = p.finish();
        let e: Value = serde_json::from_slice(&err).unwrap();
        assert_eq!((code, e["code"].clone()), io_failed(), "{case}");
        assert_eq!(o.logged()[0]["code"], "io_failed", "{case}");
        assert_eq!(status_refused(&o), io_failed(), "{case}");
        assert_eq!(
            fs::read(o.state.join("faults.json")).unwrap(),
            bytes,
            "{case}"
        );
    }
}

/// Observations that are not canonical, or more than 4096, fail the scope
/// and are left as they were.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn observations_it_cannot_read_fail_the_scope() {
    let seen = |n: u64| json!({"seq": n.to_string(), "head": format!("record:{n:064x}"), "first_seen": ago(30)});
    let pretty = serde_json::to_vec_pretty(&json!([seen(1)])).unwrap();
    let many = canonical(&Value::from((1..=4097).map(seen).collect::<Vec<_>>()));
    for (case, bytes) in [("pretty", pretty), ("many", many)] {
        let o = origin(&format!("bad-obs-{case}"));
        let file = o
            .state
            .join("scopes")
            .join(&o.scope)
            .join("observations.json");
        fs::write(&file, &bytes).unwrap();
        let (code, r) = failed_run(&o, &[]);
        let ended = (code, &r["status"], &r["code"]);
        assert_eq!(ended, (1, &json!("failed"), &json!("io_failed")), "{case}");
        assert_eq!(status_refused(&o), io_failed(), "{case}");
        assert_eq!(fs::read(&file).unwrap(), bytes, "{case}");
    }
}

/// A stored sticky code the sender does not know, or one with another
/// field, fails the scope rather than read as no code.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_sticky_code_it_cannot_read_fails_the_scope() {
    let o = Origin::new("bad-sticky");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    let file = o.state.join("scopes").join(&o.scope).join("state.json");
    let stickies = [
        json!({"code": "bogus"}),
        json!({"code": "origin_rewritten", "since": "1"}),
    ];
    for sticky in stickies {
        let mut v = o.stored();
        v["sticky"] = sticky.clone();
        fs::write(&file, canonical(&v)).unwrap();
        let (code, r) = failed_run(&o, &[]);
        let ended = (code, &r["status"], &r["code"]);
        assert_eq!(
            ended,
            (1, &json!("failed"), &json!("io_failed")),
            "{sticky}"
        );
        assert_eq!(status_refused(&o), io_failed(), "{sticky}");
    }
}
