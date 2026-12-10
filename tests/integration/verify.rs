//! `histor verify` (§FS-verify) and `histor reindex` (§FS-reindex): a clean
//! vault, tamper detection and the index findings.

use std::fs;

use serde_json::Value;

use crate::common::{
    append, canonical, head, object_path, read_record, record_path, set_head, sha256, write_bytes,
    Env, WORK_A,
};

fn codes(v: &Value) -> Vec<String> {
    v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap().to_string())
        .collect()
}

fn verify(env: &Env) -> (i32, Value) {
    let r = env.histor(&["verify", "--json"]);
    let doc = r.json();
    assert_eq!(doc["schema"], "histor.verify.v1");
    if r.code == 1 {
        assert_eq!(
            r.error()["code"],
            doc["findings"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| {
                    ![
                        "erased",
                        "erased_present",
                        "external_dependency_unchecked",
                        "orphan_staging",
                        "unreferenced_object",
                        "index_missing",
                        "index_stale",
                    ]
                    .contains(&f["code"].as_str().unwrap())
                })
                .unwrap()["code"]
        );
    }
    (r.code, doc)
}

/// §FS-verify.4 §FS-output.4 §FS-witness.4
#[test]
fn a_clean_vault_verifies() {
    let env = Env::new("clean");
    let vault = env.init("demo");
    let (code, doc) = verify(&env);
    assert_eq!(code, 0);
    assert_eq!(doc["status"], "ok");
    assert_eq!(doc["head"], head(&vault).as_str());
    assert_eq!(doc["scope"], read_record(&vault, &head(&vault))["scope"]);
    assert_eq!(doc["witness"]["state"], "not_configured");
    assert!(codes(&doc).is_empty());
}

/// §FS-verify.2 item 1 §FS-verify.3: chain tampering always fails.
#[test]
fn tampered_records_fail() {
    let env = Env::new("tamper");
    let vault = env.init("demo");
    let a = append(&vault, &[WORK_A], Some(b"held"));
    fs::remove_dir_all(vault.join("index")).unwrap();
    fs::create_dir(vault.join("index")).unwrap();

    let p = record_path(&vault, &a);
    let good = fs::read(&p).unwrap();
    fs::write(
        &p,
        String::from_utf8(good.clone())
            .unwrap()
            .replace("capture", "observe"),
    )
    .unwrap();
    let (code, doc) = verify(&env);
    assert_eq!((code, doc["status"].as_str()), (1, Some("failed")));
    assert!(codes(&doc).contains(&"record_hash_mismatch".to_string()));
    fs::write(&p, &good).unwrap();

    // Bytes stored under their own hash but not canonical.
    let mut v = read_record(&vault, &a);
    v["kind"] = "observe".into();
    let pretty = serde_json::to_vec_pretty(&v).unwrap();
    let noncanonical = write_bytes(&vault, &pretty);
    set_head(&vault, &noncanonical);
    assert!(codes(&verify(&env).1).contains(&"record_noncanonical".to_string()));

    // A canonical record with a second parent is invalid.
    v["parent"] = serde_json::json!([a, a]);
    set_head(&vault, &write_bytes(&vault, &canonical(&v)));
    assert!(codes(&verify(&env).1).contains(&"record_invalid".to_string()));

    // A skipped sequence number.
    let mut v = read_record(&vault, &a);
    v["seq"] = "5".into();
    set_head(&vault, &write_bytes(&vault, &canonical(&v)));
    assert!(codes(&verify(&env).1).contains(&"sequence_invalid".to_string()));

    // A parent that is not there.
    let mut v = read_record(&vault, &a);
    v["parent"] = format!("record:{}", "e".repeat(64)).into();
    set_head(&vault, &write_bytes(&vault, &canonical(&v)));
    assert!(codes(&verify(&env).1).contains(&"parent_missing".to_string()));

    set_head(&vault, &format!("record:{}", "f".repeat(64)));
    assert_eq!(codes(&verify(&env).1), vec!["head_missing"]);
    fs::write(vault.join("HEAD"), "garbage").unwrap();
    assert_eq!(codes(&verify(&env).1), vec!["head_missing"]);

    set_head(&vault, &a);
    fs::write(vault.join("VAULT_FORMAT"), "histor.vault.v2\n").unwrap();
    assert_eq!(codes(&verify(&env).1), vec!["unsupported_version"]);
}

/// §FS-verify.2 item 3: object presence and hash.
#[test]
fn tampered_objects_fail() {
    let env = Env::new("objects");
    let vault = env.init("demo");
    let a = append(&vault, &[WORK_A], Some(b"\"held bytes\"\n"));
    let body = read_record(&vault, &a)["body"]
        .as_str()
        .unwrap()
        .to_string();
    let p = object_path(&vault, &body);
    let good = fs::read(&p).unwrap();

    fs::write(&p, zstd::stream::encode_all(&b"swapped"[..], 3).unwrap()).unwrap();
    let (code, doc) = verify(&env);
    assert_eq!(code, 1);
    let f = &doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["code"] == "object_mismatch")
        .unwrap()
        .clone();
    assert_eq!(
        (f["record"].as_str(), f["object"].as_str()),
        (Some(a.as_str()), Some(body.as_str()))
    );

    fs::remove_file(&p).unwrap();
    assert!(codes(&verify(&env).1).contains(&"object_missing".to_string()));
    fs::write(&p, &good).unwrap();
    // The selector form checks only that entity's closure.
    let scoped = env.histor(&["verify", WORK_A, "--json"]);
    assert_eq!(scoped.code, 0, "{}", scoped.out());
}

/// §FS-reindex §FS-verify.3 §FS-append.3 item 3
#[test]
fn reindex_rebuilds_what_verify_finds_stale_missing_or_inconsistent() {
    let env = Env::new("index");
    let vault = env.init("demo");
    let a = append(&vault, &[WORK_A], None);
    let (code, doc) = verify(&env);
    assert_eq!(code, 0, "a stale index is informational");
    assert_eq!(codes(&doc), vec!["index_stale"]);

    let r = env.histor(&["reindex", "--json"]);
    assert_eq!(r.code, 0);
    let result = r.json();
    assert_eq!(
        (result["status"].as_str(), result["record"].as_str()),
        (Some("noop"), Some(a.as_str()))
    );
    assert_eq!(head(&vault), a, "reindex never touches HEAD");
    let work_ref = vault
        .join("refs/work")
        .join(WORK_A.strip_prefix("histor:v1:").unwrap());
    assert_eq!(fs::read_to_string(&work_ref).unwrap(), format!("{a}\n"));
    assert!(codes(&verify(&env).1).is_empty());

    fs::write(
        &work_ref,
        format!("{}\n", read_record(&vault, &a)["parent"].as_str().unwrap()),
    )
    .unwrap();
    let (code, doc) = verify(&env);
    assert_eq!(
        (code, codes(&doc)),
        (1, vec!["index_inconsistent".to_string()])
    );

    fs::remove_file(vault.join("index/head")).unwrap();
    let (code, doc) = verify(&env);
    let want = ["index_inconsistent", "index_missing"].map(String::from);
    assert_eq!((code, codes(&doc)), (1, want.to_vec()), "still wrong");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    assert!(codes(&verify(&env).1).is_empty());
    assert_eq!(fs::read_to_string(&work_ref).unwrap(), format!("{a}\n"));
}

/// §FS-verify.3: with `index/head` absent, the `refs/work` entries are
/// still checked against every record of the chain. One holding an older
/// record that names its work is what an index built for that record left,
/// and is only missing; one naming no work in the chain, or holding bytes
/// that are no such record, is `index_inconsistent`, as with `index/head`.
#[test]
fn a_forged_work_ref_is_inconsistent_without_index_head() {
    let env = Env::new("index-unbuilt");
    let vault = env.init("demo");
    let a = append(&vault, &[WORK_A], None);
    append(&vault, &[WORK_A], None);
    assert_eq!(env.histor(&["reindex"]).code, 0);
    fs::remove_file(vault.join("index/head")).unwrap();
    let refs = vault.join("refs/work");
    let work_ref = refs.join(WORK_A.strip_prefix("histor:v1:").unwrap());
    fs::write(&work_ref, format!("{a}\n")).unwrap();
    let (code, doc) = verify(&env);
    assert_eq!((code, codes(&doc)), (0, vec!["index_missing".to_string()]));

    let forged = refs.join("f".repeat(32));
    fs::write(&forged, format!("{a}\n")).unwrap();
    fs::write(&work_ref, "garbage").unwrap();
    let (code, doc) = verify(&env);
    let want = ["index_inconsistent", "index_inconsistent", "index_missing"].map(String::from);
    assert_eq!((code, codes(&doc)), (1, want.to_vec()), "{doc}");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    assert!(codes(&verify(&env).1).is_empty());
    assert!(!forged.exists());
}

/// A derived file that is gone is `index_missing` whichever derived directory
/// held it; one present but wrong is `index_inconsistent`. §FS-verify.3
/// §FS-vault.1 §FS-reindex
#[test]
fn a_deleted_work_ref_is_missing_not_inconsistent() {
    let env = Env::new("index-ref");
    let vault = env.init("demo");
    append(&vault, &[WORK_A], None);
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let work_ref = vault
        .join("refs/work")
        .join(WORK_A.strip_prefix("histor:v1:").unwrap());
    let line = fs::read_to_string(&work_ref).unwrap();

    fs::remove_file(&work_ref).unwrap();
    let (code, doc) = verify(&env);
    assert_eq!((code, codes(&doc)), (0, vec!["index_missing".to_string()]));
    assert_eq!(doc["status"], "ok");

    fs::write(&work_ref, "record:0\n").unwrap();
    let (code, doc) = verify(&env);
    assert_eq!(
        (code, codes(&doc)),
        (1, vec!["index_inconsistent".to_string()])
    );

    assert_eq!(env.histor(&["reindex"]).code, 0);
    assert!(codes(&verify(&env).1).is_empty());
    assert_eq!(fs::read_to_string(&work_ref).unwrap(), line);
}

/// §FS-witness.4 §FS-verify.4
#[test]
fn a_witness_file_is_compared_locally() {
    let env = Env::new("witness");
    let vault = env.init("demo");
    let g = head(&vault);
    let a = append(&vault, &[WORK_A], None);
    env.histor(&["reindex"]);
    let scope = read_record(&vault, &g)["scope"]
        .as_str()
        .unwrap()
        .to_string();
    let checkpoint = |seq: &str, head: &str| {
        let v = serde_json::json!({"schema": "histor.witness.v1", "scope": scope, "seq": seq, "head": head, "previous": null});
        let p = env.dir.join("witness.json");
        fs::write(&p, canonical(&v)).unwrap();
        let r = env.histor(&["verify", "--json", "--witness-file", p.to_str().unwrap()]);
        (
            r.code,
            r.json()["witness"]["state"].as_str().unwrap().to_string(),
        )
    };
    assert_eq!(checkpoint("1", &a), (0, "equal".into()));
    assert_eq!(checkpoint("0", &g), (0, "behind".into()));
    assert_eq!(checkpoint("2", &a), (1, "ahead".into()));
    assert_eq!(checkpoint("0", &a), (1, "conflict".into()));
    let missing = env.histor(&["verify", "--witness-file", "absent.json", "--json"]);
    assert_eq!(missing.json()["witness"]["state"], "unavailable");
    let required = env.histor(&["verify", "--require-witness", "--json"]);
    assert_eq!(
        required.code, 1,
        "no authenticated, independent witness exists"
    );
    assert_eq!(required.error()["code"], "witness_failed");
}

/// §FS-witness.4 §FS-verify.3: a checkpoint for another scope is `foreign`,
/// never a fork, and a present file that is not one canonical checkpoint line
/// is `malformed`, never the same answer as a missing one.
#[test]
fn a_foreign_or_malformed_witness_file_is_told_apart() {
    let env = Env::new("witness-edges");
    let vault = env.init("demo");
    let g = head(&vault);
    env.histor(&["reindex"]);
    let scope = read_record(&vault, &g)["scope"]
        .as_str()
        .unwrap()
        .to_string();
    let verify_file = |name: &str, bytes: &[u8]| {
        let p = env.dir.join(name);
        fs::write(&p, bytes).unwrap();
        let r = env.histor(&["verify", "--json", "--witness-file", p.to_str().unwrap()]);
        let doc = r.json();
        (r.code, doc["witness"]["state"].clone(), codes(&doc))
    };
    let point = |scope: &str| serde_json::json!({"schema": "histor.witness.v1", "scope": scope, "seq": "0", "head": g, "previous": null});
    let other = "f".repeat(32);
    assert_ne!(scope, other);
    let foreign = verify_file("other.json", &canonical(&point(&other)));
    assert_eq!(
        foreign,
        (
            1,
            serde_json::json!("foreign"),
            vec!["witness_foreign".to_string()]
        )
    );
    let pretty = serde_json::to_string_pretty(&point(&scope)).unwrap();
    for (name, bytes) in [
        ("pretty.json", pretty.as_bytes()),
        ("garbage.json", b"garbage\n".as_slice()),
        ("binary.json", b"\xff\xfe\n".as_slice()),
    ] {
        assert_eq!(
            verify_file(name, bytes),
            (0, serde_json::json!("malformed"), Vec::<String>::new()),
            "{name}"
        );
    }
    let empty = verify_file("empty.json", b"");
    assert_eq!(empty.1, "unavailable", "an empty file holds no checkpoint");
    let good = verify_file("good.json", &canonical(&point(&scope)));
    assert_eq!(good.1, "equal");
}

/// §FS-witness.1 §FS-witness.4: the payload is exactly `{schema, scope, seq,
/// head, previous}`, so a canonical line with an extra or a missing key, a
/// non-canonical `seq`, or a `previous` that is neither `null` nor a record id
/// is `malformed`, never `equal` to the head it names.
#[test]
fn a_witness_checkpoint_off_the_payload_shape_is_malformed() {
    let env = Env::new("witness-shape");
    let vault = env.init("demo");
    let g = head(&vault);
    env.histor(&["reindex"]);
    let scope = read_record(&vault, &g)["scope"].clone();
    let point = serde_json::json!({"schema": "histor.witness.v1", "scope": scope, "seq": "0", "head": g, "previous": null});
    let state = |name: &str, v: &serde_json::Value| {
        let p = env.dir.join(name);
        fs::write(&p, canonical(v)).unwrap();
        let r = env.histor(&["verify", "--json", "--witness-file", p.to_str().unwrap()]);
        (r.code, r.json()["witness"]["state"].clone())
    };
    assert_eq!(state("good.json", &point), (0, "equal".into()));
    let mut extra = point.clone();
    extra["extra"] = "x".into();
    let mut missing = point.clone();
    missing.as_object_mut().unwrap().remove("previous");
    let mut padded = point.clone();
    padded["seq"] = "00".into();
    let mut bogus = point.clone();
    bogus["previous"] = "bogus".into();
    for (name, v) in [
        ("extra.json", extra),
        ("missing.json", missing),
        ("padded.json", padded),
        ("bogus.json", bogus),
    ] {
        assert_eq!(state(name, &v), (0, "malformed".into()), "{name}");
    }
}

/// §FS-verify.2 item 2 §FS-verify.3: with `--store` alone the scope identity is
/// the genesis's, so a forged `HEAD` with a foreign scope is the record that
/// mismatches, never the genuine genesis, and the reported scope is the vault's.
#[test]
fn a_forged_head_scope_mismatches_against_the_genesis() {
    let env = Env::new("forged-scope");
    let vault = env.init("demo");
    let a = append(&vault, &[WORK_A], Some(b"held"));
    let genesis = read_record(&vault, &a)["parent"]
        .as_str()
        .unwrap()
        .to_string();
    let scope = read_record(&vault, &genesis)["scope"].clone();
    let mut v = read_record(&vault, &a);
    v["scope"] = "0".repeat(32).into();
    let forged = write_bytes(&vault, &canonical(&v));
    set_head(&vault, &forged);

    let store = vault.to_str().unwrap();
    for args in [
        &["verify", "--store", store, "--json"][..],
        &["verify", "--scope", "demo", "--store", store, "--json"][..],
    ] {
        let r = env.histor(args);
        let doc = r.json();
        assert_eq!((r.code, doc["status"].as_str()), (1, Some("failed")));
        assert_eq!(doc["scope"], scope, "{args:?}");
        let blamed: Vec<&str> = doc["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["code"] == "scope_mismatch")
            .map(|f| f["record"].as_str().unwrap())
            .collect();
        assert_eq!(blamed, vec![forged.as_str()], "{args:?}");
    }
}

/// §FS-verify.2 item 2 §FS-witness.4 §FS-output.4: a `HEAD` record that
/// fails its shape still reports the genesis's scope and the record `HEAD`
/// names, and a given checkpoint is read whatever the chain's state: it stays
/// `unavailable` with its `seq` and `head`, never `not_configured`, and with
/// a known scope another scope's checkpoint is still `foreign`.
/// §DF-unplaced-witness
#[test]
fn a_checkpoint_is_read_when_head_is_unreadable() {
    let env = Env::new("unplaced-witness");
    let vault = env.init("demo");
    let a = append(&vault, &[WORK_A], None);
    let genesis = read_record(&vault, &a)["parent"]
        .as_str()
        .unwrap()
        .to_string();
    let scope = read_record(&vault, &genesis)["scope"]
        .as_str()
        .unwrap()
        .to_string();
    let checkpoint = |scope: &str| {
        let v = serde_json::json!({"schema": "histor.witness.v1", "scope": scope, "seq": "1", "head": a, "previous": null});
        let p = env.dir.join("witness.json");
        fs::write(&p, canonical(&v)).unwrap();
        p.to_str().unwrap().to_string()
    };
    let mut v = read_record(&vault, &a);
    v["x"] = "1".into();
    let forged = write_bytes(&vault, &canonical(&v));
    set_head(&vault, &forged);

    let store = vault.to_str().unwrap();
    let ours = checkpoint(&scope);
    let run = |args: &[&str]| {
        let r = env.histor(args);
        assert_eq!(r.code, 1, "{args:?}");
        r.json()
    };
    let unplaced =
        serde_json::json!({"state": "unavailable", "seq": "1", "head": a, "authenticated": false});
    for args in [
        &[
            "verify",
            "--store",
            store,
            "--witness-file",
            &ours,
            "--json",
        ][..],
        &[
            "verify",
            "--scope",
            "demo",
            "--witness-file",
            &ours,
            "--json",
        ][..],
    ] {
        let doc = run(args);
        assert_eq!(codes(&doc), vec!["record_invalid"], "{args:?}");
        assert_eq!(doc["scope"], scope.as_str(), "{args:?}");
        assert_eq!(doc["head"], forged.as_str(), "{args:?}");
        assert_eq!(doc["witness"], unplaced, "{args:?}");
    }

    fs::remove_file(vault.join("HEAD")).unwrap();
    let doc = run(&[
        "verify",
        "--store",
        store,
        "--witness-file",
        &ours,
        "--json",
    ]);
    assert_eq!(codes(&doc), vec!["head_missing"]);
    assert_eq!((&doc["scope"], &doc["head"]), (&Value::Null, &Value::Null));
    assert_eq!(doc["witness"], unplaced);
    let doc = run(&[
        "verify",
        "--scope",
        "demo",
        "--witness-file",
        &ours,
        "--json",
    ]);
    assert_eq!(doc["scope"], scope.as_str());
    assert_eq!(doc["witness"], unplaced);
    let theirs = checkpoint(&"0".repeat(32));
    let doc = run(&[
        "verify",
        "--scope",
        "demo",
        "--witness-file",
        &theirs,
        "--json",
    ]);
    assert_eq!(codes(&doc), vec!["head_missing", "witness_foreign"]);
    assert_eq!(doc["witness"]["state"], "foreign");
}

/// §FS-verify.2 item 3 §FS-trace.9 items 1-2 §FS-trace.10 item 4: a
/// selector's object checks cover every record the walk trace and restore
/// make for it reaches, so `verify record:R` fails on a corrupt object of a
/// later capture of R's root, as trace R and restore R do.
/// §DF-verify-covers-the-walk
#[test]
fn a_selector_verifies_what_the_walk_reaches() {
    let env = Env::new("verify-walk");
    let plans = env.dir.join("plans");
    let root = plans.join("p1");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.rhei.md"), "# Plan\n").unwrap();
    env.scope("demo", &[&plans], &[], &[]);
    let vault = env.vault("demo");
    let r = root.to_str().unwrap();
    let keep = ["--offline", "--json", "keep", "--scope", "demo", r];
    let k = env.histor(&keep);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let first = k.json()["record"].as_str().unwrap().to_string();
    fs::write(root.join("b.txt"), "b\n").unwrap();
    assert_eq!(env.histor(&keep).code, 0);
    let b = format!("object:{}", sha256(b"b\n"));
    let evil = zstd::stream::encode_all(&b"evil"[..], 3).unwrap();
    fs::write(object_path(&vault, &b), evil).unwrap();

    let t = env.histor(&["--offline", "--json", "trace", "--scope", "demo", &first]);
    let gaps = t.json()["gaps"].clone();
    assert!(
        gaps.as_array()
            .unwrap()
            .iter()
            .any(|g| g["code"] == "object_mismatch"),
        "{gaps}"
    );
    let v = env.histor(&["--json", "verify", "--scope", "demo", &first]);
    assert_eq!(v.code, 1, "{}", v.out());
    let doc = v.json();
    let f = doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["code"] == "object_mismatch")
        .unwrap_or_else(|| panic!("{doc}"))
        .clone();
    assert_eq!(f["object"], b.as_str());
}

/// §FS-vault.1 §FS-cli.3 item 4: `--store` on a directory holding neither
/// `VAULT_FORMAT` nor `HEAD` is no vault, reported as for a path that does
/// not exist; a vault whose `VAULT_FORMAT` is missing beside a `HEAD`, or
/// names another version, stays `unsupported_version`. §DF-no-vault
#[test]
fn an_empty_store_directory_is_no_vault() {
    let env = Env::new("no-vault");
    let empty = env.dir.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let missing = env.dir.join("nonexistent");
    for dir in [&empty, &missing] {
        let store = dir.to_str().unwrap();
        for verb in ["verify", "log"] {
            let r = env.histor(&[verb, "--store", store, "--json"]);
            let e = r.error();
            assert_eq!(
                (r.code, e["code"].as_str()),
                (1, Some("scope_unknown")),
                "{verb} {store}"
            );
            assert_eq!(
                e["detail"],
                format!("no vault at {store}"),
                "{verb} {store}"
            );
        }
    }

    let vault = env.init("demo");
    let store = vault.to_str().unwrap();
    fs::remove_file(vault.join("VAULT_FORMAT")).unwrap();
    let r = env.histor(&["log", "--store", store, "--json"]);
    assert_eq!(
        (r.code, r.error()["code"].as_str()),
        (1, Some("unsupported_version"))
    );
    let r = env.histor(&["verify", "--store", store, "--json"]);
    assert_eq!(codes(&r.json()), vec!["unsupported_version"]);
    fs::write(vault.join("VAULT_FORMAT"), "histor.vault.v2\n").unwrap();
    let r = env.histor(&["log", "--store", store, "--json"]);
    assert_eq!(
        (r.code, r.error()["code"].as_str()),
        (1, Some("unsupported_version"))
    );
}

/// §FS-output.4 §FS-verify.2 item 2: a vault whose `VAULT_FORMAT` is missing
/// or names another version is `unsupported_version` and not read on, but
/// `head` still names the record a well-formed `HEAD` names; it is `null`
/// only when `HEAD` itself is missing or malformed.
#[test]
fn an_unsupported_format_still_reports_its_head() {
    let env = Env::new("format-head");
    let vault = env.init("demo");
    let h = head(&vault);
    let verify = || {
        let r = env.histor(&["verify", "--json"]);
        assert_eq!(r.code, 1, "{}", r.out());
        let doc = r.json();
        assert_eq!(codes(&doc), vec!["unsupported_version"], "{doc}");
        doc["head"].clone()
    };
    fs::write(vault.join("VAULT_FORMAT"), "histor.vault.v2\n").unwrap();
    assert_eq!(verify(), h.as_str());
    fs::remove_file(vault.join("VAULT_FORMAT")).unwrap();
    assert_eq!(verify(), h.as_str());
    fs::write(vault.join("HEAD"), "garbage").unwrap();
    assert_eq!(verify(), Value::Null);
}
