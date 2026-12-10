//! An erasure delivered end to end over a real send and a real receive
//! (§FS-replica.10): the intent goes home, home's host deletes its targets
//! with `erase-confirm` and signs an acknowledgement, home relays it, the
//! sender verifies, stores and echoes it, again after a session home
//! refused before reading the hello, and home relays it no more; `replica
//! status` shows it pending, then acknowledged. Only a `failpoints` build
//! reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::process::Stdio;

use serde_json::{json, Value};

use crate::common::{canonical, object_path, sha256};
use crate::fixture::has_git;
use crate::replica_acks::{ack, digest, verifier};
use crate::replica_e2e_hold::placed;
use crate::replica_e2e_home::locked;
use crate::replica_epoch_readers::reader_verifier;
use crate::replica_pair::Pair;
use crate::replica_peer::read_only;
use crate::replica_resume::pinned;
use crate::replica_status::status;

/// The pin the scratch configuration starts with, which runs nothing.
const UNRUN: &str =
    "/usr/bin/true@sha256:0000000000000000000000000000000000000000000000000000000000000000";

#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_erasure_home_confirmed_is_acknowledged_verified_echoed_and_relayed_no_more() {
    if !has_git() {
        return;
    }
    let p = Pair::with("e2e-ack", &[(UNRUN, &verifier())]);
    let body = p.body(&p.keep("secret.txt"));
    assert_eq!(p.send().0, 0);
    p.erase(&body);
    assert_eq!(p.send().0, 0);
    let (epoch, scope) = (p.epoch(), p.o.scope.clone());
    assert!(
        object_path(&epoch, &body).exists(),
        "home deletes nothing itself"
    );
    let stored = p.o.stored();
    let entry = stored["intents"][0].clone();
    assert_eq!(stored["intents"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&entry["targets_digest"], &entry["ack"]),
        (&json!(digest(&[&body])), &json!(null))
    );
    let intent = entry["intent"].as_str().unwrap().to_string();
    let hex = intent.trim_start_matches("record:").to_string();
    let shown = status(&p.o)["intents"].clone();
    assert_eq!(
        (&shown["pending"][0]["intent"], &shown["acknowledged"]),
        (&json!(intent), &json!([])),
        "pending until an acknowledgement is verified"
    );
    assert!(shown["pending"][0]["age"].is_string());

    let mut cmd = p
        .home
        .env
        .command(&["--json", "replica", "erase-confirm", "--enrollment"]);
    let out = cmd
        .arg(&p.home.enrollment)
        .args([&scope, "1", &hex])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!object_path(&epoch, &body).exists());
    let statement = canonical(&ack(
        &scope,
        "1",
        &intent,
        &digest(&[&body]),
        "live_removed",
    ));
    let path = p
        .home
        .control
        .join("acks")
        .join(format!("{scope}.e1.{hex}.json"));
    read_only(&path, &statement);
    read_only(
        &path.with_extension("json.sig"),
        sha256(&statement).as_bytes(),
    );

    let (code, r) = p.send();
    assert_eq!(
        (code, &r["status"], &r["acks_rejected"]),
        (0, &json!("noop"), &json!(0))
    );
    let stored = p.o.stored();
    assert_eq!(
        stored["intents"][0]["ack"]["snapshot"],
        "tank/replica@daily-1"
    );
    assert_eq!(stored["echo"], json!([{"epoch": "1", "intent": intent}]));
    let shown = status(&p.o)["intents"].clone();
    let acked = &shown["acknowledged"][0];
    assert_eq!(
        (&shown["pending"], &acked["intent"], &acked["attests"]),
        (&json!([]), &json!(intent), &json!("live_removal_only"))
    );
    assert_eq!(
        (&acked["snapshot"], &acked["verified_at"]),
        (
            &stored["intents"][0]["ack"]["snapshot"],
            &stored["intents"][0]["ack"]["verified_at"]
        )
    );

    // A session home refuses before it reads the hello leaves the echo on
    // its list, and the next hello carries it. §FS-replica.10 item 6
    let mut other = p.home.command(&[]);
    other
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut other = other.spawn().unwrap();
    locked(&p.home.tree.parent().unwrap().join("session.lock"));
    let (code, r) = p.send();
    assert_eq!((code, &r["code"]), (1, &json!("lock_failed")), "{r}");
    drop(other.stdin.take());
    other.wait().unwrap();
    let acked = p.home.tree.join(format!("{scope}.e1.acked"));
    assert!(!acked.exists(), "home read no hello");
    assert_eq!(
        p.o.stored()["echo"],
        json!([{"epoch": "1", "intent": intent}])
    );

    for _ in 0..2 {
        let (code, r) = p.send();
        assert_eq!((code, &r["acks_rejected"]), (0, &json!(0)));
        let acked = fs::read_to_string(p.home.tree.join(format!("{scope}.e1.acked")));
        assert_eq!(acked.unwrap(), format!("{hex}\n"));
        assert_eq!(
            p.o.stored()["echo"],
            json!([]),
            "echoed once, then relayed no more"
        );
    }
}

/// An intent whose one target the owner carries into epoch 2, after epoch
/// 1 acknowledged it, takes no entry at epoch 2, though epoch 2's first
/// receipt reaches back past it: status shows epoch 1's acknowledgement
/// and nothing pending. §FS-replica.10 item 6
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_intent_carried_into_a_new_epoch_is_never_pending_there() {
    if !has_git() {
        return;
    }
    let p = Pair::with("e2e-ack-carried", &[(UNRUN, &verifier())]);
    pinned(&p.o, &reader_verifier());
    let body = p.body(&p.keep("secret.txt"));
    assert_eq!(p.send().0, 0);
    p.erase(&body);
    assert_eq!(p.send().0, 0);
    let scope = p.o.scope.clone();
    let intent = p.o.stored()["intents"][0]["intent"]
        .as_str()
        .unwrap()
        .to_string();
    let hex = intent.trim_start_matches("record:").to_string();
    let mut cmd = p
        .home
        .env
        .command(&["--json", "replica", "erase-confirm", "--enrollment"]);
    let out = cmd
        .arg(&p.home.enrollment)
        .args([&scope, "1", &hex])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let statement = canonical(&ack(
        &scope,
        "1",
        &intent,
        &digest(&[&body]),
        "live_removed",
    ));
    let path = (p.home.control.join("acks")).join(format!("{scope}.e1.{hex}.json"));
    placed(&path, &statement, sha256(&statement).as_bytes());
    assert_eq!(p.send().0, 0);
    assert_eq!(status(&p.o)["intents"]["pending"], json!([]));

    let receipt = p.o.stored()["receipt"].clone();
    let control = canonical(&json!({
        "schema": "histor.epoch.v1", "scope": scope, "old_epoch": "1",
        "old_head": receipt, "receipted": receipt, "corrected": p.origin_head(),
        "epoch": "2", "endpoint": "demo-m1.e2", "rejected": [], "carried": [body],
    }));
    let record = p.home.control.join(format!("epochs/{scope}.e2.json"));
    placed(&record, &control, sha256(&control).as_bytes());
    let text = fs::read_to_string(&p.home.enrollment).unwrap();
    let text = text.replace("epoch = 1\nfrozen = []", "epoch = 2\nfrozen = [1]");
    read_only(&p.home.enrollment, text.as_bytes());
    let (code, r) = p.send();
    assert_eq!((code, &r["code"]), (1, &json!("epoch_unaccepted")), "{r}");
    let (code, r) = p.send();
    assert_eq!(
        (code, &r["status"], &r["epoch"]),
        (0, &json!("sent"), &json!("2")),
        "{r}"
    );

    let stored = p.o.stored();
    let epochs: Vec<&Value> = (stored["intents"].as_array().unwrap().iter())
        .map(|e| &e["epoch"])
        .collect();
    assert_eq!(epochs, [&json!("1")], "no entry at epoch 2");
    let shown = status(&p.o)["intents"].clone();
    assert_eq!(shown["pending"], json!([]));
    assert_eq!(
        (
            &shown["acknowledged"][0]["intent"],
            &shown["acknowledged"][0]["epoch"]
        ),
        (&json!(intent), &json!("1"))
    );
}
