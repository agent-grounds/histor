//! `histor log` (§FS-log) and `histor show` (§FS-show) over a hand-built
//! chain, a torn append that confers nothing (§FS-append.2), and erasing
//! the bytes a crash left behind (§FS-erase.1).

use std::fs;

use serde_json::json;

use crate::common::{
    append, canonical, event, head, object_path, put_object, record_path, set_head, write_record,
    Env, WORK_A, WORK_B,
};

/// §FS-log.1 §FS-log.2
#[test]
fn log_lists_records_newest_first_and_filters_by_work() {
    let env = Env::new("log");
    let vault = env.init("demo");
    let g = head(&vault);
    let a = append(&vault, &[WORK_A], Some(b"first"));
    let b = append(&vault, &[WORK_A, WORK_B], None);

    let r = env.histor(&["log", "--json"]);
    assert_eq!(r.code, 0);
    let doc = r.json();
    assert_eq!(doc["schema"], "histor.log.v1");
    assert_eq!(doc["head"], b.as_str());
    let ids: Vec<&str> = doc["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["record"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![b.as_str(), a.as_str(), g.as_str()]);
    assert_eq!(doc["records"][1]["seq"], "1");
    assert_eq!(doc["records"][1]["parent"], g.as_str());
    assert_eq!(
        doc["records"][0]["work"],
        serde_json::json!([WORK_A, WORK_B])
    );

    let text = env.histor(&["log"]).out();
    assert_eq!(
        text,
        format!("{b} 2 capture {WORK_A},{WORK_B}\n{a} 1 capture {WORK_A}\n{g} 0 genesis -\n")
    );
    assert_eq!(
        env.histor(&["log", "--limit", "1"]).out().lines().count(),
        1
    );
    assert_eq!(
        env.histor(&["log", "--limit", "0"]).out().lines().count(),
        3
    );
    assert_eq!(env.histor(&["log", WORK_B]).out().lines().count(), 1);
    let at = env.histor(&["log", "--at", &a[..19]]);
    assert_eq!(at.out().lines().count(), 2, "an abbreviated --at cut");
    let none = env.histor(&[
        "log",
        "histor:v1:00000000000000000000000000000000",
        "--json",
    ]);
    assert_eq!(none.code, 0, "an empty list succeeds");
    assert_eq!(none.json()["records"], serde_json::json!([]));
}

/// §FS-show
#[test]
fn show_prints_records_and_objects_and_refuses_missing_bytes() {
    let env = Env::new("show");
    let vault = env.init("demo");
    let a = append(&vault, &[WORK_A], Some(b"body \x7f bytes"));
    let body = crate::common::read_record(&vault, &a)["body"]
        .as_str()
        .unwrap()
        .to_string();

    // §FS-show item 1: --json prints the record file's exact bytes.
    let r = env.histor(&["show", &a, "--json"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stdout, fs::read(record_path(&vault, &a)).unwrap());
    let text = env.histor(&["show", &a[..19]]).out();
    assert!(text.contains(&format!("record {a}\n")));
    assert!(text.contains("kind capture\n"));
    assert!(text.contains(&format!("work \"{WORK_A}\"\n")));

    // §FS-show items 2-3
    let raw = env.histor(&["show", &body, "--raw"]);
    assert_eq!(
        (raw.code, raw.stdout.as_slice()),
        (0, &b"body \x7f bytes"[..])
    );
    let refused = env.histor(&["show", &body, "--raw", "--json"]);
    assert_eq!(refused.code, 2);
    assert_eq!(refused.error()["code"], "usage");
    let meta = env.histor(&["show", &body, "--json"]).json();
    assert_eq!(meta["bytes"], "12");
    assert_eq!(meta["state"], "held");

    // §FS-show item 5: missing or corrupt bytes refuse, exit 1.
    fs::write(
        object_path(&vault, &body),
        zstd::stream::encode_all(&b"other"[..], 3).unwrap(),
    )
    .unwrap();
    let corrupt = env.histor(&["show", &body, "--raw"]);
    assert_eq!(
        (corrupt.code, corrupt.error()["code"].as_str()),
        (1, Some("object_mismatch"))
    );
    assert!(corrupt.stdout.is_empty());
    fs::remove_file(object_path(&vault, &body)).unwrap();
    let missing = env.histor(&["show", &body]);
    assert_eq!(
        (missing.code, missing.error()["code"].as_str()),
        (1, Some("bytes_missing"))
    );

    // §FS-identifiers.2 §FS-identifiers.4: malformed selectors are exit 2.
    let bad = env.histor(&["show", "acme/app#7"]);
    assert_eq!(bad.code, 2);
    assert_eq!(
        bad.error()["candidates"],
        serde_json::json!(["issue:acme/app#7", "pr:acme/app#7"])
    );
    assert_eq!(env.histor(&["show", "record:0123456789a"]).code, 2);
}

/// §FS-restore.5 §FS-restore.6: a scope image refuses a corrupt object it
/// would copy as `object_mismatch`, as restore and show do, so corruption is
/// never reported as a deleted file, and a missing one as `bytes_missing`.
#[test]
fn a_scope_image_names_a_corrupt_object_as_corrupt() {
    let env = Env::new("image-corrupt");
    let vault = env.init("demo");
    let a = append(&vault, &[WORK_A], Some(b"\"held\"\n"));
    let body = crate::common::read_record(&vault, &a)["body"]
        .as_str()
        .unwrap()
        .to_string();
    let image = |to: &str| {
        let r = env.histor(&["restore", "--scope", "demo", "--scope-image", "--to", to]);
        let err = r.error();
        (
            r.code,
            err["code"].as_str().unwrap().to_string(),
            err["detail"].clone(),
        )
    };
    let other = zstd::stream::encode_all(&b"other"[..], 3).unwrap();
    fs::write(object_path(&vault, &body), other).unwrap();
    let (code, err, detail) = image("corrupt");
    assert_eq!((code, err.as_str()), (1, "object_mismatch"), "{detail}");
    assert!(detail.as_str().unwrap().starts_with(&body), "{detail}");
    fs::remove_file(object_path(&vault, &body)).unwrap();
    let (code, err, detail) = image("missing");
    assert_eq!((code, err.as_str()), (1, "bytes_missing"), "{detail}");
}

/// §FS-append.2 item 1: a record published without its HEAD update is an
/// orphan; readers never see it and it confers no receipt.
#[test]
fn a_torn_append_confers_nothing() {
    let env = Env::new("torn");
    let vault = env.init("demo");
    let g = head(&vault);
    let body = put_object(&vault, b"torn body");
    let orphan = write_record(&vault, &g, &[WORK_A], Some(&body));
    assert!(record_path(&vault, &orphan).is_file());

    assert_eq!(head(&vault), g);
    assert_eq!(env.histor(&["log"]).out().lines().count(), 1);
    let show = env.histor(&["show", &orphan]);
    assert_eq!(
        (show.code, show.error()["code"].as_str()),
        (1, Some("bytes_missing"))
    );
    assert_eq!(env.histor(&["log", WORK_A]).out(), "");

    let v = env.histor(&["verify", "--json"]);
    assert_eq!(v.code, 0, "an orphan is informational");
    let codes: Vec<String> = v.json()["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap().to_string())
        .collect();
    // The orphan's body and its policy.
    assert_eq!(
        codes,
        vec![
            "orphan_staging",
            "unreferenced_object",
            "unreferenced_object"
        ]
    );

    // A retry publishes HEAD and only then confers the record.
    set_head(&vault, &orphan);
    assert_eq!(env.histor(&["log", WORK_A]).out().lines().count(), 1);
}

/// §FS-append.1 §FS-erase.1 item 1: an object a crash left in `objects/`,
/// which verify reports as `unreferenced_object` and reindex never touches,
/// is erased by its id alone, with a tombstone; an id the vault neither holds
/// nor references stays `selector_invalid`.
#[test]
fn erase_removes_an_object_a_crash_left_behind() {
    let env = Env::new("erase-leftover");
    let vault = env.init("demo");
    let leftover = put_object(&vault, b"TOKEN=FAKE-LEFTOVER\n");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    assert!(object_path(&vault, &leftover).is_file(), "reindex keeps it");
    let codes = |env: &Env| -> Vec<String> {
        env.histor(&["verify", "--json"]).json()["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["object"] == leftover.as_str())
            .map(|f| f["code"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(codes(&env), vec!["unreferenced_object"]);

    let erase = |env: &Env, id: &str| {
        env.histor(&[
            "--json",
            "erase",
            id,
            "--reason",
            "a staged secret",
            "--reason-code",
            "secret_exposure",
        ])
    };
    let r = erase(&env, &leftover);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rec = r.json()["record"].as_str().unwrap().to_string();
    assert_eq!(r.json()["status"], "unheld", "{}", r.out());
    assert!(!object_path(&vault, &leftover).exists());
    let v = env.histor(&["verify", "--json"]);
    assert_eq!(v.code, 0, "{}", v.out());
    assert!(!codes(&env).contains(&"unreferenced_object".to_string()));
    let again = erase(&env, &leftover);
    assert_eq!(
        (again.code, again.json()["status"].as_str()),
        (0, Some("noop"))
    );
    assert_eq!(again.json()["record"], rec.as_str(), "the completion");

    let absent = format!("object:{}", "0".repeat(64));
    let r = erase(&env, &absent);
    assert_eq!(
        (r.code, r.error()["code"].as_str()),
        (2, Some("selector_invalid"))
    );
}

/// §FS-log.1 §FS-keep.4: a keep without `--work` names its target only as the
/// top-level directory of its tree, and log still selects it by that target.
#[test]
fn log_selects_a_record_that_names_the_entity_only_in_its_tree() {
    if !crate::fixture::has_git() {
        return;
    }
    let env = Env::new("log-tree");
    let app = crate::fixture::repo(&env.dir.join("app"), "sha1");
    let oid = crate::fixture::commit(&app, "b.txt", "two\n", "second");
    env.scope("demo", &[], &[&app], &[]);
    let r = env.histor(&["--json", "keep", "--repo", app.to_str().unwrap(), "HEAD"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rec = r.json()["record"].as_str().unwrap().to_string();

    let got = env.histor(&["log", &format!("git:sha1:{oid}"), "--json"]);
    assert_eq!(got.code, 0, "{}", String::from_utf8_lossy(&got.stderr));
    let ids: Vec<String> = got.json()["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["record"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids, vec![rec]);
}

/// §FS-log.1: `log W` lists the records whose `work` array, tree or relations
/// mention W, so a keep without `--work` whose body joins a trailered commit
/// `part-of` W is listed with the bind record.
#[test]
fn log_selects_a_record_that_names_the_work_only_in_its_relations() {
    if !crate::fixture::has_git() {
        return;
    }
    let env = Env::new("log-relation");
    let app = crate::fixture::repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    let c = crate::fixture::commit(&app, "f.txt", "a\n", &format!("one\n\nHistor-Work: {w}\n"));
    let tree = app.to_str().unwrap();
    let kept = env.histor_in(
        &app,
        &["--json", "keep", "--repo", tree, &format!("git:{c}")],
        &[],
        b"",
    );
    assert_eq!(kept.code, 0, "{}", String::from_utf8_lossy(&kept.stderr));
    let rec = kept.json()["record"].as_str().unwrap().to_string();

    let got = env.histor_in(&app, &["--json", "log", &w], &[], b"");
    assert_eq!(got.code, 0, "{}", String::from_utf8_lossy(&got.stderr));
    let rows: Vec<(String, String)> = got.json()["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["record"].as_str().unwrap().into(),
                r["kind"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0], (rec, "capture".to_string()));
    assert_eq!(rows[1].1, "bind");
}

/// §FS-log.1 §FS-identifiers.3 item 1 §FS-identifiers.4 §FS-trace.10 items
/// 1-2: log resolves a selector as trace does, so an abbreviated git id,
/// `git:<hex>` without a format, `pr:<owner>/<repo>#N` and `pr:#N` list the
/// records their canonical id lists, and an abbreviation several retained ids
/// share is `selector_ambiguous`, exit 2, never an empty list.
#[test]
fn log_resolves_abbreviated_and_host_less_selectors_as_trace_does() {
    let env = Env::new("log-resolve");
    let vault = env.init("demo");
    let hex = "69b579b1b6e9076e9f198ee71f7172385ae6562f";
    let git = format!("git:sha1:{hex}");
    let pr = "pr:forge.example/acme/r2#1";
    let none = json!({"record": null, "object": null, "locator": null});
    let rel = |from: &str, to: &str| json!({"from": from, "type": "part-of", "to": to, "basis": "declared", "evidence": none});
    let body = event(json!([rel(&git, WORK_A), rel(pr, WORK_A)]), json!({}));
    let rec = append(&vault, &[], Some(&canonical(&body)));
    let other = event(json!([rel(&git, WORK_B)]), json!({}));
    let rec2 = append(&vault, &[], Some(&canonical(&other)));
    let ids = |sel: &str| -> Vec<String> {
        let r = env.histor(&["--json", "log", "--scope", "demo", sel]);
        assert_eq!(r.code, 0, "{sel}: {}", String::from_utf8_lossy(&r.stderr));
        r.json()["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["record"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ids(&git), vec![rec2.clone(), rec.clone()]);
    for sel in [format!("git:sha1:{}", &hex[..12]), format!("git:{hex}")] {
        assert_eq!(ids(&sel), ids(&git), "{sel}");
    }
    assert_eq!(ids(pr), vec![rec.clone()]);
    for sel in ["pr:#1", "pr:acme/r2#1"] {
        assert_eq!(ids(sel), ids(pr), "{sel}");
    }

    // A second retained id under the same 12-digit prefix makes it ambiguous.
    let twin = format!("git:sha1:{}{}", &hex[..12], "0".repeat(28));
    let body = event(json!([rel(&twin, WORK_B)]), json!({}));
    append(&vault, &[], Some(&canonical(&body)));
    let r = env.histor(&[
        "--json",
        "log",
        "--scope",
        "demo",
        &format!("git:{}", &hex[..12]),
    ]);
    assert_eq!(r.code, 2, "{}", r.out());
    assert_eq!(r.error()["code"], "selector_ambiguous");
    assert_eq!(r.error()["candidates"], json!([twin, git]));
}
