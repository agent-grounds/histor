//! What bounds the sender's handling of acknowledgements
//! (§FS-replica.10 item 6), against a scripted home: a statement it cannot
//! write privately and a state it cannot store, the hello's 1024 echoes, a
//! session's 1024 relayed statements and the time a session verifies for.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use serde_json::{json, Value};

use crate::common::canonical;
use crate::replica_acks::{ack, captured, closed, digest, intent, keyed, read_scope, relayed};
use crate::replica_acks::{relaying, signed, verifier, verify_with};
use crate::replica_peer::script;
use crate::replica_sender::*;

/// An origin whose scope has an erase-intent, verified with the synthetic
/// verifier: the origin, its scope id, the intent and a well-signed
/// acknowledgement of it.
fn origin(tag: &str) -> (Origin, String, String, Value) {
    let o = Origin::new(tag);
    verify_with(&o, &verifier());
    let x = captured(&o, b"TOKEN=SYNTHETIC-BOUNDS\n");
    let a = intent(&o, &[&x]);
    let good = canonical(&ack(&o.scope, "1", &a, &digest(&[&x]), "live_removed"));
    let s = o.scope.clone();
    (o, s, a, signed(&good))
}

/// A verifier that appends a line to the file `HISTOR_TEST_COUNT` names
/// each time it runs, then runs `then`.
fn counting(then: &str) -> String {
    script(&format!(
        "#!/bin/sh\necho ran >> \"$HISTOR_TEST_COUNT\"\n{then}\n"
    ))
}

/// `send --stdio` whose verifier counts its runs in `count`, with `env`.
fn counted(o: &Origin, count: &std::path::Path, env: &[(&str, &str)]) -> Peer {
    let mut cmd = o.command(&["--stdio"]);
    cmd.env("HISTOR_TEST_COUNT", count)
        .envs(env.iter().copied());
    Peer::spawn(cmd)
}

/// A statement the sender cannot write in its state directory is one whose
/// verifier never ran: `not_run`, and no fault.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_statement_it_cannot_write_privately_never_ran() {
    let (o, s, a, good) = origin("acks-private");
    fs::create_dir_all(&o.state).unwrap();
    fs::write(o.state.join("verify"), b"not a directory\n").unwrap();
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &relaying(&s, "noop", head_of(2, &a), vec![good]));
    let r = closed(p, &o, 0);
    assert_eq!(r["acks_rejected"], json!(1));
    assert_eq!(o.stored()["rejected"], json!([keyed(&a, "not_run")]));
    assert!(!o.state.join("faults.json").exists());
}

/// A verified acknowledgement whose state cannot be stored ends the scope
/// `io_failed`, and since it was never stored, no hello echoes it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_acknowledgement_it_cannot_store_ends_io_failed_and_is_never_echoed() {
    let (o, s, a, good) = origin("acks-unstored");
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &relaying(&s, "noop", head_of(2, &a), vec![]));
    closed(p, &o, 0);
    let dir = o.state.join("scopes").join(&s);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(dir.join("probe"), b"").is_ok() {
        // Permissions do not bind this user (root): nothing to provoke.
        let _ = fs::remove_file(dir.join("probe"));
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &relaying(&s, "noop", head_of(2, &a), vec![good]));
    p.expect(NEXT);
    p.expect(BYE);
    let exit = p.finish().0;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(exit, 1);
    let r = o.logged().remove(0);
    assert_eq!(
        (&r["status"], &r["code"]),
        (&json!("failed"), &json!("io_failed"))
    );
    let mut p = o.stdio(&[]);
    assert_eq!(
        p.expect(HELLO)["acked"],
        json!([]),
        "nothing stored to echo"
    );
    p.send(STATE, &relaying(&s, "noop", head_of(2, &a), vec![]));
    closed(p, &o, 0);
    assert_eq!(o.stored()["intents"][0]["ack"], Value::Null);
}

/// A hello echoes at most 1024 entries; only those it carried leave `echo`,
/// and the rest wait for a later hello.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_hello_echoes_at_most_1024_and_the_rest_wait() {
    let o = Origin::new("acks-echo-cap");
    let entry = |i: usize| json!({"epoch": "1", "intent": format!("record:{i:064x}")});
    let state = json!({
        "schema": "histor.sender-state.v1", "epoch": "1", "receipt": null, "sticky": null,
        "intents": [], "echo": (0..1025).map(entry).collect::<Vec<_>>(), "rejected": [],
        "capacity": {"record_bytes": "0", "policy": null},
    });
    let dir = o.state.join("scopes").join(&o.scope);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("state.json"), canonical(&state)).unwrap();
    let mut p = o.stdio(&[]);
    let acked = p.expect(HELLO)["acked"].as_array().unwrap().clone();
    assert_eq!(acked.len(), 1024);
    assert_eq!(acked[1023]["intent"], entry(1023)["intent"]);
    p.send(
        STATE,
        &crate::replica_sender::state(&o.scope, "noop", Value::Null),
    );
    closed(p, &o, 0);
    assert_eq!(o.stored()["echo"], json!([entry(1024)]));
}

/// State frames that relay more than 1024 acknowledgements in one session
/// break the protocol, found before any is verified: the frame that passes
/// the count ends its scope `protocol_violation`, and the rest `refused`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn more_than_1024_acknowledgements_in_a_session_break_the_protocol() {
    let o = Origin::new("acks-session-cap");
    let mut rows = vec![("work".to_string(), o.scope.clone(), o.vault.clone())];
    for i in 2..=5 {
        let v = o.env.init(&format!("s{i}"));
        rows.push((format!("s{i}"), read_scope(&v), v));
    }
    let refs: Vec<(&str, &str, &std::path::Path)> = rows
        .iter()
        .map(|(n, s, v)| (n.as_str(), s.as_str(), v.as_path()))
        .collect();
    o.configure(&refs, "");
    verify_with(&o, &counting("exit 0"));
    let count = o.env.dir.join("count");
    let mut p = counted(&o, &count, &[]);
    let hello = p.expect(HELLO);
    let offered: Vec<String> = hello["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["scope"].as_str().unwrap().to_string())
        .collect();
    let junk: Vec<Value> = (0..256).map(|_| relayed(b"x", b"y")).collect();
    for s in &offered {
        p.send(STATE, &relaying(s, "noop", Value::Null, junk.clone()));
    }
    assert_eq!(p.finish().0, 1);
    let results = o.logged();
    let of = |s: &str| {
        results
            .iter()
            .find(|r| r["scope"] == json!(s))
            .unwrap()
            .clone()
    };
    assert_eq!(of(&offered[4])["detail"], json!("protocol_violation"));
    assert_eq!(of(&offered[0])["code"], json!("replica_refused"));
    assert!(!count.exists(), "no verifier ran");
}

/// The scale of the budget tests' timers: the 60 s budget to 6 s, the 120 s
/// stall to 12 s. The stall clock runs while the sender verifies and stores
/// what it judged, so the 6 s between them is a margin a loaded machine's
/// scheduling and fsyncs do not spend (#62); 40, which left 1.5 s, did.
#[cfg(feature = "failpoints")]
const BUDGET_SCALE: &str = "timers=10";

/// A session verifies its acknowledgements within its budget, scaled here:
/// the verifier still running when it is spent is stopped, and it and every
/// one after it never ran, none a fault.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_session_verifies_its_acknowledgements_within_its_budget() {
    let (o, s, a, good) = origin("acks-budget");
    verify_with(&o, &counting("exec sleep 30"));
    let count = o.env.dir.join("count");
    let started = std::time::Instant::now();
    let mut p = counted(&o, &count, &[("HISTOR_FAILPOINT", BUDGET_SCALE)]);
    p.expect(HELLO);
    let acks = vec![good.clone(), good.clone(), good.clone(), good];
    p.send(STATE, &relaying(&s, "noop", head_of(2, &a), acks));
    let r = closed(p, &o, 0);
    assert!(started.elapsed().as_secs() < 20, "stopped at the budget");
    assert_eq!(r["acks_rejected"], json!(4));
    assert_eq!(o.stored()["rejected"], json!(vec![keyed(&a, "not_run"); 4]));
    assert_eq!(
        fs::read_to_string(&count).unwrap(),
        "ran\n",
        "the first alone ran"
    );
    assert!(!o.state.join("faults.json").exists());
}

/// The budget is the session's, not each scope's: once the verifier of
/// the first scope offered has spent it, the acknowledgement of the next
/// runs none, though it is well signed and bound to its scope's intent.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_session_shares_its_budget_among_its_scopes() {
    use crate::replica_acks::{captured_in, intent_in};
    let (o, s, a, good) = origin("acks-budget-shared");
    let other = o.env.init("other");
    let y = captured_in(&other, b"TOKEN=SYNTHETIC-BOUNDS-OTHER\n");
    let b = intent_in(&other, &[&y]);
    let t = read_scope(&other);
    o.configure(&[("work", &s, &o.vault), ("other", &t, &other)], "");
    verify_with(&o, &counting("exec sleep 30"));
    let statement = ack(&t, "1", &b, &digest(&[&y]), "live_removed");
    let theirs = signed(&canonical(&statement));
    let count = o.env.dir.join("count");
    let started = std::time::Instant::now();
    let mut p = counted(&o, &count, &[("HISTOR_FAILPOINT", BUDGET_SCALE)]);
    let hello = p.expect(HELLO);
    assert_eq!(
        hello["scopes"][0]["scope"],
        json!(s),
        "work is offered first"
    );
    for scope in [&s, &t] {
        let (head, acked) = match scope == &s {
            true => (head_of(2, &a), good.clone()),
            false => (head_of(2, &b), theirs.clone()),
        };
        p.send(STATE, &relaying(scope, "noop", head, vec![acked]));
    }
    p.expect(NEXT);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert!(started.elapsed().as_secs() < 20, "stopped at the budget");
    let rejected: Vec<Value> = o
        .logged()
        .iter()
        .map(|r| r["acks_rejected"].clone())
        .collect();
    assert_eq!(rejected, [json!(1), json!(1)]);
    assert_eq!(o.stored()["rejected"], json!([keyed(&a, "not_run")]));
    let path = o.state.join("scopes").join(&t).join("state.json");
    let theirs_stored: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(theirs_stored["rejected"], json!([keyed(&b, "not_run")]));
    assert_eq!(
        fs::read_to_string(&count).unwrap(),
        "ran\n",
        "one verifier ran in the session's budget"
    );
}
