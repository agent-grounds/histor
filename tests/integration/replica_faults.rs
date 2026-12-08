//! The organization's fault chain (§FS-replica.13 item 6, §FS-replica.9
//! items 6 and 8, §FS-acceptance.7 item 4): a fault found while the
//! organization is sticky is recorded too, naming the one before as its
//! `prior`, while one repeated in the same scope and epoch adds nothing;
//! status shows every entry; a resume naming an earlier fault, or relayed
//! past the first state frame, changes nothing, and only one naming the
//! last clears. A fault or a sticky code the sender cannot write is
//! `io_failed`, never an ordinary refusal, and a verifier that never exits
//! is killed at the session's stall.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::common::{append, canonical, read_record, sha256, WORK_A};
use crate::replica_hostile::faults;
use crate::replica_resume::{control_verifier, relay, statement};
use crate::replica_sender::*;
use crate::replica_status::{status_command, statuses};

/// Makes `dir` read-only; false, leaving it as it was, where permissions
/// do not bind this user (root).
fn read_only(dir: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(dir.join("probe"), b"").is_ok() {
        let _ = fs::remove_file(dir.join("probe"));
        writable(dir);
        return false;
    }
    true
}

fn writable(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
}

/// One session of the row `name` alone, whose state frame for `scope` is
/// `frame`, `repair` set, and whose repair page asks one id twice: the
/// second ask is a request the sender forbids, and the session ends.
fn asked_twice(o: &Origin, name: &str, scope: &str) {
    let mut p = Peer::spawn(o.command(&["--stdio", "--scope", name]));
    let hello = p.expect(HELLO);
    assert_eq!(hello["scopes"][0]["sticky"]["code"], "replica_refused");
    let mut v = state(scope, "noop", Value::Null);
    v["repair"] = json!(true);
    p.send(STATE, &v);
    let x = format!("object:{}", "cd".repeat(32));
    p.send(NEED, &json!({ "ids": [x] }));
    assert_eq!(p.answer(), Sent::Gone(x.clone()));
    p.send(NEED, &json!({ "ids": [x] }));
    assert!(p.next().is_none(), "nothing is sent after the request");
    assert_eq!(p.finish().0, 1);
}

/// One session of the row `name` alone whose state frame for `scope`
/// relays a resume naming `fault`.
fn resumed(o: &Origin, name: &str, scope: &str, fault: &str) {
    let mut p = Peer::spawn(o.command(&["--stdio", "--scope", name]));
    p.expect(HELLO);
    let mut v = state(scope, "noop", Value::Null);
    v["resume"] = relay(&statement("demo", fault), "histor-control");
    p.send(STATE, &v);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
}

/// Two scopes: a need outside the unit in `work` is the first fault; the
/// same request again in `work` adds nothing; one in `second` is a second
/// fault chained to the first, which status shows beside it. A resume
/// naming the first changes nothing, nor does one naming the last in the
/// second state frame, a frame outside the protocol; one naming the last
/// in the first frame clears the organization.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_second_fault_chains_to_the_first_and_only_a_resume_of_the_last_clears() {
    let o = Origin::new("faults-chain");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    let vault = o.env.init("second");
    let y1 = append(&vault, &[WORK_A], Some(b"second\n"));
    let b = read_record(&vault, &y1)["scope"]
        .as_str()
        .unwrap()
        .to_string();
    let rows = [
        ("work", o.scope.as_str(), o.vault.as_path()),
        ("second", &b, &vault),
    ];
    o.configure(&rows, "");
    control_verifier(&o);

    let mut p = Peer::spawn(o.command(&["--stdio", "--scope", "work"]));
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    p.send(
        NEED,
        &json!({"ids": [format!("object:{}", "ab".repeat(32))]}),
    );
    assert!(p.next().is_none());
    assert_eq!(p.finish().0, 1);
    let one = faults(&o);
    let first = sha256(&canonical(&one[0]));
    let bytes = fs::read(o.state.join("faults.json")).unwrap();
    asked_twice(&o, "work", &o.scope);
    assert_eq!(
        fs::read(o.state.join("faults.json")).unwrap(),
        bytes,
        "a repeat adds none"
    );
    asked_twice(&o, "second", &b);
    let two = faults(&o);
    assert_eq!(
        (two.len(), &two[0], &two[1]["scope"]),
        (2, &one[0], &json!(b))
    );
    assert_eq!(
        (&two[1]["cause"], &two[1]["prior"]),
        (&json!("request"), &json!(first))
    );
    let last = sha256(&canonical(&two[1]));
    let (code, docs) = statuses(status_command(&o, &[]));
    assert_eq!((code, docs.len()), (0, 2));
    for d in &docs {
        let ids: Vec<&Value> = d["faults"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| &f["id"])
            .collect();
        assert_eq!(
            (&d["fault"], ids),
            (&json!(last), vec![&json!(first), &json!(last)])
        );
    }

    let bytes = fs::read(o.state.join("faults.json")).unwrap();
    resumed(&o, "second", &b, &first);
    assert_eq!(
        fs::read(o.state.join("faults.json")).unwrap(),
        bytes,
        "an earlier fault"
    );
    let verify = fs::read(o.state.join("verify/statement.json")).unwrap();
    let mut p = Peer::spawn(o.command(&["--stdio"]));
    let hello = p.expect(HELLO);
    assert_eq!(hello["scopes"][1]["scope"], json!(b));
    p.send(STATE, &state(&o.scope, "noop", Value::Null));
    let mut v = state(&b, "noop", Value::Null);
    v["resume"] = relay(&statement("demo", &last), "histor-control");
    p.send(STATE, &v);
    assert!(p.next().is_none(), "nothing is sent after a violation");
    assert_eq!(p.finish().0, 1);
    let r = o.logged();
    assert_eq!(
        (&r[1]["code"], &r[1]["detail"]),
        (&json!("replica_refused"), &json!("protocol_violation"))
    );
    assert_eq!(
        (&r[0]["code"], &r[0]["detail"]),
        (&json!("replica_refused"), &Value::Null)
    );
    assert_eq!(
        fs::read(o.state.join("faults.json")).unwrap(),
        bytes,
        "a later frame"
    );
    assert_eq!(
        fs::read(o.state.join("verify/statement.json")).unwrap(),
        verify,
        "not read"
    );

    resumed(&o, "work", &o.scope, &last);
    assert!(
        !o.state.join("faults.json").exists(),
        "the last fault clears"
    );
}

/// A fault that cannot be appended ends its scope `io_failed`, the scope's
/// own `replica_home_regressed` stored first, and records nothing; a sticky
/// code that cannot be stored is `io_failed` too. Neither reads as an
/// ordinary refusal.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_fault_or_a_code_that_cannot_be_written_is_io_failed() {
    let o = Origin::new("faults-unwritten");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut Default::default());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);

    let scope_dir = o.state.join("scopes").join(&o.scope);
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    if !read_only(&scope_dir) {
        return;
    }
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    writable(&scope_dir);
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["code"]),
        (&json!("failed"), &json!("io_failed"))
    );
    assert_eq!(o.stored()["sticky"], Value::Null, "the code was not stored");

    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    assert!(read_only(&o.state));
    let mut v = state(&o.scope, "send", Value::Null);
    v["repair"] = json!(true);
    p.send(STATE, &v);
    let x = format!("object:{}", "cd".repeat(32));
    p.send(NEED, &json!({ "ids": [x] }));
    assert_eq!(p.answer(), Sent::Gone(x.clone()));
    p.send(NEED, &json!({ "ids": [x] }));
    assert!(p.next().is_none());
    let (code, err) = p.finish();
    writable(&o.state);
    let e: Value = serde_json::from_slice(&err).unwrap();
    assert_eq!((code, &e["code"]), (1, &json!("io_failed")));
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["code"]),
        (&json!("failed"), &json!("io_failed"))
    );
    assert!(
        !o.state.join("faults.json").exists(),
        "nothing was recorded"
    );
    assert_eq!(
        o.stored()["sticky"],
        json!({"code": "replica_home_regressed"})
    );
}

/// A `control_verifier` that never exits is killed at the session's stall
/// and counts as one that never ran: even a resume naming the last fault
/// then clears nothing, and the sender exits rather than hold its lock.
/// §FS-replica.9 item 8
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_verifier_that_never_exits_is_killed_at_the_stall() {
    let o = Origin::new("faults-slow-verifier");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    crate::replica_resume::pinned(
        &o,
        &crate::replica_peer::script("#!/bin/sh\nexec sleep 600\n"),
    );
    let entry = json!({"organization": "demo", "cause": "ack", "scope": o.scope,
                       "epoch": "1", "at": crate::replica_observe::ago(1), "prior": null});
    fs::create_dir_all(&o.state).unwrap();
    writable(&o.state);
    fs::write(o.state.join("faults.json"), canonical(&json!([entry]))).unwrap();
    let mut cmd = o.command(&["--stdio"]);
    cmd.env("HISTOR_FAILPOINT", "timers=24");
    let mut p = Peer::spawn(cmd);
    p.expect(HELLO);
    let mut v = state(&o.scope, "noop", Value::Null);
    v["resume"] = relay(
        &statement("demo", &sha256(&canonical(&entry))),
        "histor-control",
    );
    p.send(STATE, &v);
    let start = std::time::Instant::now();
    assert_eq!(p.finish().0, 1);
    assert!(start.elapsed() < std::time::Duration::from_secs(25));
    assert!(o.state.join("faults.json").exists(), "nothing cleared");
}
