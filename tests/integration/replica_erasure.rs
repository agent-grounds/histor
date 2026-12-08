//! `histor replica erase-confirm`, which deletes one intent's targets from
//! an enrolled replica epoch and nothing else (§FS-replica.10 item 2). Only
//! a `failpoints` build reads the self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::{json, Value};

use crate::common::{append, append_record, object_path, sha256, WORK_A};
use crate::replica_peer::{tree_hash, Home};
use crate::replica_wire::ledger;

pub const A: &str = "0123456789abcdef0123456789abcdef";
pub const B: &str = "fedcba9876543210fedcba9876543210";

/// `histor --json replica erase-confirm --enrollment <h's> args`.
pub fn confirm(h: &Home, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut cmd = h
        .env
        .command(&["--json", "replica", "erase-confirm", "--enrollment"]);
    cmd.arg(&h.enrollment).args(args);
    cmd.envs(env.iter().copied()).output().unwrap()
}

/// What erase-confirm leaves as it was: `HEAD`, `records/`, `refs/` and
/// `index/`.
pub fn kept(v: &Path) -> Vec<String> {
    ["HEAD", "records", "refs", "index"]
        .map(|n| match v.join(n) {
            p if p.is_dir() => tree_hash(&p),
            p => fs::read(p).map(|b| sha256(&b)).unwrap_or_default(),
        })
        .to_vec()
}

/// An epoch holding two captured objects and an intent erasing `erased`
/// of them: its scope, its vault, the objects and the intent.
pub fn epoch(h: &Home, erased: usize) -> (String, std::path::PathBuf, Vec<String>, String) {
    let (scope, vault) = h.epoch("work");
    let mut objects = Vec::new();
    for b in [
        &b"TOKEN=SYNTHETIC-CONFIRM-X\n"[..],
        b"TOKEN=SYNTHETIC-CONFIRM-Y\n",
    ] {
        append(&vault, &[WORK_A], Some(b));
        objects.push(format!("object:{}", sha256(b)));
    }
    let mut targets = objects[..erased].to_vec();
    targets.sort();
    let header = json!({"targets": targets, "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    let intent = append_record(&vault, "erase-intent", &[WORK_A], None, None, &[], header);
    h.enroll(&[&scope]);
    (scope, vault, objects, intent)
}

pub fn code(out: &Output) -> Option<i32> {
    out.status.code()
}

pub fn error(out: &Output) -> Value {
    serde_json::from_slice(&out.stderr).unwrap()
}

/// erase-confirm deletes exactly the intent's targets, writes no record
/// and leaves `HEAD`, `refs/` and `index/` byte for byte; a rerun finds
/// them gone and changes nothing; each writes its ledger line.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn erase_confirm_deletes_only_the_targets_and_a_rerun_changes_nothing() {
    let h = Home::new("rx-confirm");
    let (scope, vault, objects, intent) = epoch(&h, 1);
    let before = kept(&vault);
    let hex = intent.trim_start_matches("record:");
    for _ in 0..2 {
        let out = confirm(&h, &[&scope, "1", hex], &[]);
        assert_eq!(
            code(&out),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        let shown = (&r["schema"], &r["status"], &r["record"], &r["items"]);
        assert_eq!(
            shown,
            (
                &json!("histor.result.v1"),
                &json!("noop"),
                &json!(intent),
                &json!([])
            )
        );
        assert!(
            !object_path(&vault, &objects[0]).exists(),
            "the target is gone"
        );
        assert!(object_path(&vault, &objects[1]).exists(), "nothing else is");
        assert_eq!(kept(&vault), before);
    }
    let lines: Vec<Value> = ledger(&h)
        .into_iter()
        .filter(|l| l["event"] == "erase_confirmed")
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["intent"], json!(intent));
}

/// An id that is no erase-intent of the epoch's chain is `selector_invalid`,
/// exit 2; arguments out of form are `usage`, exit 2; an epoch, scope or
/// uid not enrolled is `scope_forbidden`, exit 1. None deletes a byte.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn erase_confirm_refuses_what_is_no_intent_or_no_enrolled_epoch() {
    let h = Home::new("rx-confirm-refused");
    let (scope, vault, objects, intent) = epoch(&h, 2);
    let before = tree_hash(&vault);
    let capture = crate::common::read_record(&vault, &intent)["parent"].clone();
    let capture = capture
        .as_str()
        .unwrap()
        .trim_start_matches("record:")
        .to_string();
    let hex = intent.trim_start_matches("record:");
    let (s, other) = (scope.as_str(), "5".repeat(64));
    for (args, exit, why) in [
        ([s, "1", &capture], 2, "selector_invalid"),
        ([s, "1", &other], 2, "selector_invalid"),
        ([s, "01", hex], 2, "usage"),
        ([s, "0", hex], 2, "usage"),
        ([s, "1", &intent], 2, "usage"),
        ([&s[..31], "1", hex], 2, "usage"),
        ([s, "2", hex], 1, "scope_forbidden"),
        ([B, "1", hex], 1, "scope_forbidden"),
    ] {
        let out = confirm(&h, &args, &[]);
        assert_eq!(
            (code(&out), error(&out)["code"].as_str()),
            (Some(exit), Some(why)),
            "{args:?}"
        );
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    assert_eq!(tree_hash(&vault), before);
    assert!(objects.iter().all(|o| object_path(&vault, o).exists()));
}

/// A run stopped after its first deletion leaves the rest, and the rerun
/// completes it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_rerun_completes_an_erase_confirm_stopped_after_one_deletion() {
    let h = Home::new("rx-confirm-crash");
    let (scope, vault, objects, intent) = epoch(&h, 2);
    let hex = intent.trim_start_matches("record:");
    let stop = [("HISTOR_FAILPOINT", "erase_confirm.after_delete_one")];
    let out = confirm(&h, &[&scope, "1", hex], &stop);
    assert_eq!(code(&out), None, "it aborted at the failpoint");
    let left: Vec<bool> = objects
        .iter()
        .map(|o| object_path(&vault, o).exists())
        .collect();
    assert_eq!(
        left.iter().filter(|l| **l).count(),
        1,
        "one deleted, one left"
    );
    assert_eq!(code(&confirm(&h, &[&scope, "1", hex], &[])), Some(0));
    assert!(objects.iter().all(|o| !object_path(&vault, o).exists()));
}

/// An origin vault is never a replica epoch: `--store` is `usage`, its
/// scope not enrolled is `scope_forbidden`, and an enrolled epoch's path
/// that is a symlink to it is `scope_unknown`. Its bytes stay.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn erase_confirm_refuses_an_origin_vault() {
    let h = Home::new("rx-confirm-origin");
    let origin = h.env.init("origin");
    let secret = b"TOKEN=SYNTHETIC-ORIGIN\n";
    append(&origin, &[WORK_A], Some(secret));
    let target = format!("object:{}", sha256(secret));
    let header = json!({"targets": [target], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    let intent = append_record(&origin, "erase-intent", &[WORK_A], None, None, &[], header);
    let scope = crate::common::read_record(&origin, &intent)["scope"]
        .as_str()
        .unwrap()
        .to_string();
    let hex = intent.trim_start_matches("record:");
    let before = tree_hash(&origin);
    let store = origin.display().to_string();
    let mut cmd = h
        .env
        .command(&["--store", &store, "replica", "erase-confirm"]);
    let out = cmd
        .args(["--enrollment"])
        .arg(&h.enrollment)
        .args([&scope, "1", hex])
        .output()
        .unwrap();
    assert_eq!(
        (code(&out), error(&out)["code"].clone()),
        (Some(2), json!("usage"))
    );
    h.enroll(&[A]);
    let out = confirm(&h, &[&scope, "1", hex], &[]);
    assert_eq!(
        (code(&out), error(&out)["code"].clone()),
        (Some(1), json!("scope_forbidden"))
    );
    h.enroll(&[&scope]);
    std::os::unix::fs::symlink(&origin, h.tree.join(format!("{scope}.e1"))).unwrap();
    let out = confirm(&h, &[&scope, "1", hex], &[]);
    assert_eq!(
        (code(&out), error(&out)["code"].clone()),
        (Some(1), json!("scope_unknown"))
    );
    assert_eq!(tree_hash(&origin), before);
    assert!(object_path(&origin, &target).exists());
}
