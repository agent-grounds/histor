//! What a home's audit relies on `histor verify` for (§FS-verify): the kind
//! rules, an erasure's link to its intent among them, `erased_present`, and
//! `--scope` with `--store` loading the scope file that pins the witness
//! verifier while reading the vault `--store` names. How verify reads the
//! objects themselves is in `verify_objects.rs`.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use crate::common::*;

fn codes(v: &Value) -> Vec<String> {
    v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap().to_string())
        .collect()
}

/// A hand append whose policy is exactly `policy`, as an older or a forged
/// writer may leave it.
fn append_with_policy(vault: &Path, kind: &str, policy: Option<&str>) -> String {
    let parent = head(vault);
    let p = read_record(vault, &parent);
    let seq: u64 = p["seq"].as_str().unwrap().parse().unwrap();
    let v = json!({
        "schema": "histor.record.v1", "scope": p["scope"], "seq": (seq + 1).to_string(),
        "parent": parent, "kind": kind, "work": [WORK_A], "policy": policy, "tree": null,
        "body": null, "objects": policy.into_iter().collect::<Vec<_>>(), "erasure": null,
    });
    let id = write_bytes(vault, &canonical(&v));
    set_head(vault, &id);
    id
}

/// §FS-verify.2 item 1 §DF-replica-policy-kinds: a capture without a policy
/// and a declare with one each fail `record_invalid`, naming the record.
#[test]
fn a_policy_against_its_kind_is_record_invalid() {
    for (kind, with_policy) in [("capture", false), ("declare", true)] {
        let env = Env::new(&format!("kinds-{kind}"));
        let vault = env.init("demo");
        let policy = with_policy.then(|| put_object(&vault, b"{\"synthetic\":true}\n"));
        let bad = append_with_policy(&vault, kind, policy.as_deref());
        assert_eq!(env.histor(&["reindex"]).code, 0);
        let r = env.histor(&["verify", "--json"]);
        assert_eq!(r.code, 1, "{kind}: {}", r.out());
        assert_eq!(r.error()["code"], "record_invalid", "{kind}");
        let doc = r.json();
        assert_eq!(codes(&doc), vec!["record_invalid"], "{kind}");
        assert_eq!(doc["findings"][0]["record"], bad.as_str(), "{kind}");
    }
}

/// §FS-verify.2 item 1: on a chain `histor erase` wrote, an `erase-complete`
/// that completes an intent already completed, or one whose `reason_code`
/// differs from its intent's, fails `record_invalid`, naming that record.
#[test]
fn a_broken_erasure_link_is_record_invalid() {
    for case in ["twice", "reason"] {
        let env = Env::new(&format!("erase-link-{case}"));
        let vault = env.init("demo");
        let bytes = b"TOKEN=SYNTHETIC-LINK\n";
        let target = format!("object:{}", sha256(bytes));
        append(&vault, &[WORK_A], Some(bytes));
        assert_eq!(env.histor(&["reindex"]).code, 0);
        let e = env.histor(&["--json", "erase", &target, "--reason", "synthetic"]);
        assert_eq!(e.code, 0, "{}", String::from_utf8_lossy(&e.stderr));
        let complete = e.json()["record"].as_str().unwrap().to_string();
        let mut header = read_record(&vault, &complete)["erasure"].clone();
        if case == "reason" {
            let mut intent = header.clone();
            intent["intent"] = Value::Null;
            let id = append_record(&vault, "erase-intent", &[WORK_A], None, None, &[], intent);
            header["intent"] = json!(id);
            let other = if header["reason_code"] == "owner_request" {
                "secret_exposure"
            } else {
                "owner_request"
            };
            header["reason_code"] = json!(other);
        }
        let bad = append_record(&vault, "erase-complete", &[WORK_A], None, None, &[], header);
        assert_eq!(env.histor(&["reindex"]).code, 0, "{case}");
        let r = env.histor(&["verify", "--json"]);
        assert_eq!(r.code, 1, "{case}: {}", r.out());
        assert_eq!(r.error()["code"], "record_invalid", "{case}");
        let invalid: Vec<Value> = r.json()["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["code"] == "record_invalid")
            .map(|f| f["record"].clone())
            .collect();
        assert_eq!(invalid, vec![json!(bad)], "{case}");
    }
}

/// §FS-records.6 §FS-verify.2 item 1: an erasure header has exactly its four
/// keys, so an `erase-intent` with another key where `intent` belongs, and
/// the `erase-complete` naming it, fail `record_invalid` rather than read the
/// missing key as null and verify `ok`.
#[test]
fn an_erasure_header_with_another_key_is_record_invalid() {
    let env = Env::new("erase-key");
    let vault = env.init("demo");
    let bytes = b"TOKEN=SYNTHETIC-KEY\n";
    let target = format!("object:{}", sha256(bytes));
    append(&vault, &[WORK_A], Some(bytes));
    let header = json!({"targets": [target], "reason_code": "owner_request",
                        "authority_ref": null, "zzz": null});
    let intent = append_record(&vault, "erase-intent", &[WORK_A], None, None, &[], header);
    let complete = json!({"targets": [target], "reason_code": "owner_request",
                          "authority_ref": null, "intent": intent});
    append_record(
        &vault,
        "erase-complete",
        &[WORK_A],
        None,
        None,
        &[],
        complete,
    );
    let r = env.histor(&["verify", "--json"]);
    assert_eq!(r.code, 1, "{}", r.out());
    let invalid: Vec<Value> = r.json()["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["code"] == "record_invalid")
        .map(|f| f["record"].clone())
        .collect();
    assert!(invalid.contains(&json!(intent)), "{}", r.out());
}

/// §FS-verify.3 §FS-replica.10: a vault still holding the bytes of a target
/// its chain's completed erasure names, as a home does until the owner's
/// decision, reports the informational `erased_present`, and stays `ok`.
#[test]
fn erased_bytes_still_held_are_erased_present() {
    let env = Env::new("erased-present");
    let vault = env.init("demo");
    let bytes = b"TOKEN=SYNTHETIC-PRESENT\n";
    let target = format!("object:{}", sha256(bytes));
    append(&vault, &[WORK_A], Some(bytes));
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let e = env.histor(&["--json", "erase", &target, "--reason", "synthetic"]);
    assert_eq!(e.code, 0, "{}", String::from_utf8_lossy(&e.stderr));
    let complete = e.json()["record"].as_str().unwrap().to_string();

    let r = env.histor(&["verify", "--json"]);
    assert_eq!((r.code, codes(&r.json())), (0, vec!["erased".to_string()]));
    put_object(&vault, bytes);
    let r = env.histor(&["verify", "--json"]);
    let doc = r.json();
    assert_eq!((r.code, doc["status"].as_str()), (0, Some("ok")), "{doc}");
    assert_eq!(codes(&doc), vec!["erased", "erased_present"]);
    let f = &doc["findings"][1];
    assert_eq!(
        (&f["record"], &f["object"]),
        (&json!(complete), &json!(target))
    );
}

/// §FS-verify.4 §FS-witness.4 §FS-cli.3: the audit's invocation, `--scope`
/// with `--store` on a copy of the vault elsewhere, loads the scope file
/// from its own config home and reads the copy `--store` names, not the
/// scope's own vault, which has moved on since: so the pinned verifier
/// authenticates the checkpoint of the copy and `--require-witness` passes;
/// `--store` alone loads no verifier and cannot pass.
#[test]
fn the_audit_passes_only_with_its_scope_file() {
    let env = Env::new("audit");
    let vault = env.init("demo");
    append(&vault, &[WORK_A], Some(b"\"held\"\n"));
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let snapshot = env.dir.join("snapshot/tree/demo");
    fs::create_dir_all(snapshot.parent().unwrap()).unwrap();
    let cp = Command::new("cp")
        .arg("-a")
        .arg(&vault)
        .arg(&snapshot)
        .status()
        .unwrap();
    assert!(cp.success());
    let h = head(&vault);
    // The scope's own vault moves on, so a checkpoint of the copy is behind it.
    append(&vault, &[WORK_A], Some(b"\"after the copy\"\n"));
    assert_eq!(env.histor(&["reindex"]).code, 0);

    let verifier = env.dir.join("verify-witness");
    executable(&verifier, "#!/bin/sh\ntest -s \"$1\"\n");
    let pin = sha256(&fs::read(&verifier).unwrap());
    let text = fs::read_to_string(env.scope_file("demo")).unwrap().replace(
        "[witness]\n",
        &format!(
            "[witness]\nverifier = \"{}@sha256:{pin}\"\n",
            verifier.display()
        ),
    );
    let config = env.dir.join("audit-config");
    let scopes = config.join("histor/scopes");
    fs::create_dir_all(&scopes).unwrap();
    fs::write(scopes.join("demo.toml"), text).unwrap();

    let r = read_record(&vault, &h);
    let line = json!({"schema": "histor.witness.v1", "scope": r["scope"], "seq": r["seq"],
                      "head": h, "previous": r["parent"]});
    let witness = env.dir.join("witness.jsonl");
    fs::write(&witness, canonical(&line)).unwrap();

    let (store, file) = (snapshot.to_str().unwrap(), witness.to_str().unwrap());
    let audit = |scope: &[&str]| {
        let mut args = scope.to_vec();
        args.extend(["--store", store, "verify", "--witness-file", file]);
        args.extend(["--require-witness", "--json"]);
        env.histor_with(&args, &[("XDG_CONFIG_HOME", config.to_str().unwrap())])
    };
    let r = audit(&["--scope", "demo"]);
    let doc = r.json();
    assert_eq!((r.code, doc["status"].as_str()), (0, Some("ok")), "{doc}");
    assert_eq!(doc["head"], h.as_str(), "the copy was read");
    assert_eq!(doc["witness"]["state"], "equal");
    assert_eq!(doc["witness"]["authenticated"], true);

    let r = audit(&[]);
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "witness_failed");
    let w = &r.json()["witness"];
    assert_eq!(
        (&w["state"], &w["authenticated"]),
        (&json!("equal"), &json!(false))
    );
}
