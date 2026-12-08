//! What a home's audit relies on `histor verify` for (§FS-verify): a
//! missing native verifier looked up before any copy is staged.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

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

/// A capture holding `entries` of `(object, kind, name, bytes)`, its body
/// recording `digest` for every archive.
fn capture_of(vault: &Path, entries: &[(&str, &str, &str, usize)], digest: &str) -> String {
    let rows: Vec<Value> = entries
        .iter()
        .map(|(o, kind, name, n)| {
            json!({"bytes": n.to_string(), "kind": kind, "mode": "100644", "object": o,
                   "path": name})
        })
        .collect();
    let tree = json!({"schema": "histor.tree.v1", "entries": rows});
    let tree = put_object(vault, &canonical(&tree));
    let items: Vec<Value> = entries
        .iter()
        .filter(|(_, kind, _, _)| *kind == "archive")
        .map(|(o, ..)| json!({"kind": "archive", "target": o, "digest": digest}))
        .collect();
    let body = event(json!([]), json!({"items": items}));
    let body = put_object(vault, &canonical(&body));
    let objects: Vec<&str> = entries.iter().map(|(o, ..)| *o).collect();
    append_record(
        vault,
        "capture",
        &[WORK_A],
        Some(&tree),
        Some(&body),
        &objects,
        Value::Null,
    )
}

/// A `rhei` that records the size of the copy it was given and accepts it.
fn counting_rhei(dir: &Path, seen: &Path) -> PathBuf {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let p = bin.join("rhei");
    let script = format!("#!/bin/sh\nwc -c < \"$2\" > '{}'\n", seen.display());
    fs::write(&p, script).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// §FS-verify.2 item 3 §FS-verify.3: with no native verifier installed,
/// each held archive is `external_dependency_unchecked` and no copy is
/// staged: the staging parent is never even created. With one installed,
/// it reads the copy and adds no finding.
#[test]
fn a_missing_verifier_is_unchecked_and_stages_nothing() {
    let env = Env::new("no-rhei");
    let vault = env.init("demo");
    let tar = b"synthetic archive bytes\n";
    let a = put_object(&vault, tar);
    let rec = capture_of(&vault, &[(&a, "archive", "run-1.tar", tar.len())], "c");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let stage = env.dir.join("stage");
    let empty = env.dir.join("empty-bin");
    fs::create_dir_all(&empty).unwrap();
    let verify = |path: &str| {
        let env_vars = [("PATH", path), ("TMPDIR", stage.to_str().unwrap())];
        env.histor_with(&["verify", "--json"], &env_vars)
    };

    let r = verify(empty.to_str().unwrap());
    let doc = r.json();
    assert_eq!((r.code, doc["status"].as_str()), (0, Some("ok")), "{doc}");
    assert_eq!(codes(&doc), vec!["external_dependency_unchecked"]);
    let f = &doc["findings"][0];
    assert_eq!((&f["record"], &f["object"]), (&json!(rec), &json!(a)));
    assert!(!stage.exists(), "nothing was staged");

    let seen = env.dir.join("seen");
    let bin = counting_rhei(&env.dir, &seen);
    let r = verify(&format!("{}:/usr/bin:/bin", bin.display()));
    assert_eq!((r.code, codes(&r.json())), (0, Vec::<String>::new()));
    assert_eq!(
        fs::read_to_string(&seen).unwrap().trim(),
        tar.len().to_string()
    );
    assert_eq!(
        fs::read_dir(&stage).unwrap().count(),
        0,
        "the copy is removed"
    );
}
