//! Query and recovery: trace answers, link, restore, erase and the witness,
//! over synthetic vaults written by hand. §FS-trace §FS-link §FS-restore
//! §FS-erase §FS-witness.4

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common::*;
use crate::fixture::{has_git, repo, rhei_root};

const REV: &str = "git:sha1:1111111111111111111111111111111111111111";

struct Fx {
    env: Env,
    vault: PathBuf,
    prompt: String,
    archive: String,
    capture: String,
}

fn entry(kind: &str, object: &str, name: &str, bytes: usize) -> Value {
    json!({"bytes": bytes.to_string(), "kind": kind, "mode": "100644",
           "object": object, "path": format!("{WORK_A}/{name}")})
}

/// One capture of work A: a prompt inside an archive, a config, and a
/// revision that lands the work.
fn fixture(tag: &str) -> Fx {
    let env = Env::new(tag);
    let vault = env.init("demo");
    let p = b"a synthetic prompt\n";
    let c = b"{\"synthetic\":true}\n";
    let a = b"synthetic archive bytes\n";
    let prompt = put_object(&vault, p);
    let config = put_object(&vault, c);
    let archive = put_object(&vault, a);
    let tree = json!({"schema": "histor.tree.v1", "entries": [
        entry("archive", &archive, "a.tar", a.len()),
        entry("config", &config, "c.json", c.len()),
        entry("prompt", &prompt, "p.md", p.len()),
    ]});
    let tree = put_object(&vault, &canonical(&tree));
    let none = json!({"record": null, "object": null, "locator": null});
    let body = event(
        json!([{"from": REV, "type": "lands", "to": WORK_A, "basis": "observed",
                "evidence": none}]),
        json!({"contains": [{"container": archive, "member": prompt}]}),
    );
    let body = put_object(&vault, &canonical(&body));
    let capture = append_record(
        &vault,
        "capture",
        &[WORK_A],
        Some(&tree),
        Some(&body),
        &[&prompt, &config, &archive],
        Value::Null,
    );
    Fx {
        env,
        vault,
        prompt,
        archive,
        capture,
    }
}

fn trace(fx: &Fx, extra: &[&str]) -> Run {
    let mut args = vec!["trace", "--scope", "demo", WORK_A, "--format", "json"];
    args.extend_from_slice(extra);
    fx.env.histor(&args)
}

/// §FS-trace.4 §DF-readable-trace-text: text prints one readable line per
/// row, in JSON order, with store and git ids abbreviated and no evidence;
/// the header keeps full ids and JSON stays the byte-stable projection.
#[test]
fn trace_text_prints_one_readable_line_per_row() {
    let fx = fixture("trace-text");
    let mut body = event(
        json!([]),
        json!({"attributes": {WORK_A: {"state": "open", "title": "A synthetic title"}}}),
    );
    body["coverage"] = json!([
        {"subject": WORK_A, "profile": "rhei-v1", "source": "workspace",
         "state": "present", "reason": null},
        {"subject": WORK_A, "profile": "rhei-v1", "source": "accounting",
         "state": "not_applicable", "reason": "no invocation records"},
    ]);
    let body = put_object(&fx.vault, &canonical(&body));
    let head = append_record(
        &fx.vault,
        "capture",
        &[WORK_A],
        None,
        Some(&body),
        &[],
        Value::Null,
    );
    let v = trace(&fx, &[]).json();
    let r = fx.env.histor(&["trace", "--scope", "demo", WORK_A]);
    assert_eq!(r.code, 0, "{}", r.out());
    let text = r.out();
    let lines: Vec<&str> = text.lines().collect();

    // The header keeps its full ids.
    assert!(lines.contains(&format!("head {head}").as_str()), "{text}");
    let rev = &REV[..9 + 12];
    let short = |o: &str| o[..7 + 12].to_string();
    // An artifact prints its tree path first. §DF-artifact-paths
    let path = |o: &str| {
        let rows = v["artifacts"].as_array().unwrap();
        let row = rows.iter().find(|a| a["object"] == o).unwrap();
        row["path"].as_str().unwrap().to_string()
    };
    let want = [
        "coverage accounting histor:v1:0123456789abcdef0123456789abcdef not_applicable \"no invocation records\"".to_string(),
        format!("coverage workspace {WORK_A} present"),
        format!("node revision {rev}"),
        format!("node work {WORK_A} state open title \"A synthetic title\""),
        format!("relation {rev} lands {WORK_A} observed"),
        format!(
            "artifact {} present archive {} bytes 24",
            path(&fx.archive),
            short(&fx.archive)
        ),
        format!(
            "artifact {} present prompt {} bytes 19",
            path(&fx.prompt),
            short(&fx.prompt)
        ),
    ];
    for w in &want {
        assert!(lines.contains(&w.as_str()), "missing {w:?} in\n{text}");
    }
    // One line per row, in JSON order, with no JSON blob and no full hash.
    let rows: Vec<&str> = lines
        .iter()
        .copied()
        .skip_while(|l| !l.starts_with("status "))
        .skip(1)
        .collect();
    let count = |k: &str| v[k].as_array().unwrap().len();
    let n: usize = [
        "coverage",
        "nodes",
        "relations",
        "reviews",
        "artifacts",
        "candidates",
        "gaps",
    ]
    .iter()
    .map(|k| count(k))
    .sum();
    assert_eq!(rows.len(), n, "{text}");
    for (i, row) in v["nodes"].as_array().unwrap().iter().enumerate() {
        let id = row["id"].as_str().unwrap();
        let line = rows[count("coverage") + i];
        assert!(line.contains(&id[..id.len().min(21)]), "{line} vs {id}");
    }
    for row in &rows {
        assert!(!row.contains('{'), "JSON blob in {row:?}");
        let longest = row
            .split(|c: char| !c.is_ascii_hexdigit())
            .map(str::len)
            .max()
            .unwrap_or(0);
        assert!(longest <= 32, "unabbreviated hash in {row:?}");
    }
}

/// §FS-trace.6 §FS-trace.10 §FS-restore.6
#[test]
fn trace_bytes_are_equal_across_reindex_relocation_environment_and_policy() {
    let fx = fixture("equal");
    let first = trace(&fx, &[]);
    assert_eq!(first.code, 0, "{}", first.out());
    let v = first.json();
    assert_eq!(v["schema"], "histor.trace.v1");
    assert_eq!(v["projection"], "1.0");
    assert_eq!(v["head"], json!(fx.capture));
    assert!(
        v["relations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["from"] == REV),
        "{v}"
    );

    assert_eq!(fx.env.histor(&["reindex", "--scope", "demo"]).code, 0);
    assert_eq!(trace(&fx, &[]).stdout, first.stdout, "reindex");

    let moved = fx.env.histor_with(
        &["trace", "--scope", "demo", WORK_A, "--format", "json"],
        &[("TZ", "Pacific/Kiritimati"), ("LC_ALL", "C"), ("LANG", "C")],
    );
    assert_eq!(moved.stdout, first.stdout, "TZ and locale");

    let file = fx.env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("# a later policy edit\n{text}")).unwrap();
    assert_eq!(trace(&fx, &[]).stdout, first.stdout, "policy edit");

    let image = fx.env.dir.join("image");
    let r = fx.env.histor(&[
        "restore",
        "--scope",
        "demo",
        "--scope-image",
        "--to",
        "image",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let relocated = fx.env.histor(&[
        "trace",
        "--store",
        image.to_str().unwrap(),
        WORK_A,
        "--format",
        "json",
    ]);
    assert_eq!(relocated.stdout, first.stdout, "scope image");
}

/// §FS-trace.2 item 3 §FS-trace.10 item 8
#[test]
fn require_complete_exits_by_status_and_unmatched_queries_disclose_nothing() {
    let fx = fixture("status");
    let status = trace(&fx, &[]).json()["status"].clone();
    let r = trace(&fx, &["--require-complete"]);
    let want = if status == "complete" { 0 } else { 3 };
    assert_eq!(r.code, want, "{status}");

    let r = fx
        .env
        .histor(&["trace", "--scope", "demo", WORK_B, "--require-complete"]);
    assert_eq!(r.code, 4);
    let r = fx
        .env
        .histor(&["trace", "--scope", "demo", WORK_B, "--format", "json"]);
    assert_eq!(
        (r.code, r.json()["status"].clone()),
        (0, json!("no_record"))
    );

    let r = fx.env.histor(&["trace", WORK_B, "--format", "json"]);
    let v = r.json();
    assert_eq!(r.code, 0);
    assert_eq!(
        (&v["scope"], &v["head"], &v["erasure_head"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );

    let r = fx.env.histor(&[
        "trace",
        "--scope",
        "demo",
        "mail:me/m1%40example.invalid",
        "--format",
        "json",
    ]);
    let v = r.json();
    assert_eq!(v["status"], "no_record", "{v}");
    assert!(v["coverage"].to_string().contains("not_enrolled"), "{v}");
}

/// The retained policy's `scope.coverage.require` grades the answer: a bound
/// work with every required source unobserved is partial, one gap per
/// source. §FS-trace.9 item 6 §FS-trace.9 item 7 §FS-trace.2 item 3
#[test]
fn trace_grades_the_retained_policys_required_sources() {
    if !has_git() {
        return;
    }
    let env = Env::new("required");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let r = env.histor_in(&app, &["begin"], &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let w = r.out().trim().to_string();

    let r = env.histor(&["trace", "--scope", "demo", &w, "--format", "json"]);
    let v = r.json();
    assert_eq!(v["status"], "partial", "{v}");
    let required = [
        "accounting",
        "accounting-transcripts",
        "produced-code",
        "reviewed-code",
        "rhei-prompts",
        "workspace",
    ];
    let mut rows: Vec<(String, String)> = v["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["source"].as_str().unwrap().into(),
                c["state"].as_str().unwrap().into(),
            )
        })
        .collect();
    rows.sort();
    let want: Vec<(String, String)> = required
        .iter()
        .map(|s| (s.to_string(), "gap".into()))
        .collect();
    assert_eq!(rows, want, "{v}");
    let mut codes: Vec<&str> = v["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["code"].as_str().unwrap())
        .collect();
    codes.sort();
    assert_eq!(
        codes,
        ["missing_required"; 5]
            .into_iter()
            .chain(["review_absent"])
            .collect::<Vec<_>>(),
        "{v}"
    );
    let r = env.histor(&["trace", "--scope", "demo", &w, "--require-complete"]);
    assert_eq!(r.code, 3, "{}", r.out());
}

/// A generic scope enrolls no producer source, so its answers carry the
/// `producer-sources` row in state `not_enrolled` and are never complete.
/// §FS-scope-file.2 item 1 §FS-trace.9 item 6 §FS-trace.2 item 3
#[test]
fn a_scope_without_a_producer_source_never_answers_complete() {
    if !has_git() {
        return;
    }
    let env = Env::new("generic");
    let app = repo(&env.dir.join("app"), "sha1");
    let r = env.histor(&["init", "demo", "--repo", app.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let r = env.histor_in(&app, &["begin"], &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let w = r.out().trim().to_string();

    let r = env.histor(&["trace", "--scope", "demo", &w, "--format", "json"]);
    let v = r.json();
    assert_eq!(v["status"], "partial", "{v}");
    let rows = v["coverage"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{v}");
    assert_eq!(rows[0]["subject"], w.as_str(), "{v}");
    assert_eq!(rows[0]["source"], "producer-sources", "{v}");
    assert_eq!(rows[0]["state"], "not_enrolled", "{v}");
    let gaps = v["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 1, "{v}");
    assert_eq!(gaps[0]["code"], "missing_required", "{v}");
    assert_eq!(gaps[0]["subject"], w.as_str(), "{v}");
    let r = env.histor(&["trace", "--scope", "demo", &w, "--require-complete"]);
    assert_eq!(r.code, 3, "{}", r.out());
}

/// Coverage is graded per subject: a required source that one session of the
/// answer covers stays uncovered for another, whose own row and gap keep the
/// answer partial. §FS-trace.9 item 6 §FS-trace.9 item 7 §FS-coverage.1
#[test]
fn one_present_subject_never_covers_another() {
    if !has_git() {
        return;
    }
    let env = Env::new("per-subject");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(&plans.join("a"), "sA", &env.dir.join("t/sA.jsonl"));
    fs::write(
        root.join("runtime/accounting/invocations/i2.json"),
        r#"{"agent":"claude-code","cli_session":{"id":"sB"}}"#,
    )
    .unwrap();
    let (p, a) = (plans.to_str().unwrap(), app.to_str().unwrap());
    let r = env.histor(&[
        "init",
        "demo",
        "--plan-root",
        p,
        "--repo",
        a,
        "--sources",
        "both",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let file = env.scope_file("demo");
    let text: String = fs::read_to_string(&file)
        .unwrap()
        .lines()
        .map(|l| match l.starts_with("require ") {
            true => "require = [\"accounting-transcripts\"]\n".to_string(),
            false => format!("{l}\n"),
        })
        .collect();
    fs::write(&file, text).unwrap();
    let args = ["begin", "--scope", "demo", "--rhei", root.to_str().unwrap()];
    let r = env.histor_in(&app, &args, &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let w = r.out().trim().to_string();
    let r = env.histor(&["keep", "--scope", "demo", "--all"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let r = env.histor(&[
        "keep",
        "--scope",
        "demo",
        root.to_str().unwrap(),
        "--work",
        &w,
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));

    let trace = || {
        env.histor(&["trace", "--scope", "demo", &w, "--format", "json"])
            .json()
    };
    let rows = |v: &Value| -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = v["coverage"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["source"] == "accounting-transcripts")
            .map(|c| {
                let s = |k: &str| c[k].as_str().unwrap().to_string();
                (s("subject"), s("state"))
            })
            .collect();
        rows.sort();
        rows.dedup();
        rows
    };
    let v = trace();
    let sa = rows(&v)
        .into_iter()
        .find(|(_, state)| state == "present")
        .map(|(s, _)| s)
        .unwrap_or_else(|| panic!("session sA is held: {v}"));
    let sb = format!("{}sB", sa.strip_suffix("sA").unwrap());

    // Once the unheld session sB is in the component, sA's row covers only sA.
    let r = env.histor(&["link", "--scope", "demo", &sb, &w, "--as", "part-of"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = trace();
    assert_eq!(v["status"], "partial", "{v}");
    let want = vec![(sa.clone(), "present".into()), (sb.clone(), "gap".into())];
    assert_eq!(rows(&v), want, "{v}");
    let gaps: Vec<&Value> = v["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["code"] == "missing_required")
        .collect();
    assert_eq!(gaps.len(), 1, "{v}");
    assert_eq!(gaps[0]["subject"], sb.as_str(), "{v}");
    let r = env.histor(&["trace", "--scope", "demo", &w, "--require-complete"]);
    assert_eq!(r.code, 3, "{}", r.out());
}

/// A newer observation of a subject and source replaces an older one: a
/// session first kept with no transcript path and later held shows one
/// `present` row, not the stale `gap` beside it. §FS-trace.9 item 3
/// §FS-trace.5 §FS-coverage.1
#[test]
fn the_newest_observation_of_a_subject_is_its_coverage() {
    let env = Env::new("newest-coverage");
    let plans = env.dir.join("plans");
    let transcript = env.dir.join("t/s1.jsonl");
    let root = rhei_root(&plans.join("a"), "s1", &transcript);
    let inv = root.join("runtime/accounting/invocations/i1.json");
    fs::write(&inv, r#"{"agent":"codex","cli_session":{"id":"s1"}}"#).unwrap();
    let p = plans.to_str().unwrap();
    let r = env.histor(&["init", "demo", "--plan-root", p, "--sources", "rhei"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let keep = || {
        let r = env.histor(&["keep", "--scope", "demo", "--all"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    };
    keep();
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    fs::write(&transcript, "{\"payload\":{\"id\":\"s1\"}}\n").unwrap();
    let held = format!(
        r#"{{"agent":"codex","cli_session":{{"id":"s1","store_path":"{}"}}}}"#,
        transcript.display()
    );
    fs::write(&inv, held).unwrap();
    keep();

    let v = env
        .histor(&[
            "trace",
            "--scope",
            "demo",
            "session:local/codex/s1",
            "--format",
            "json",
        ])
        .json();
    let rows: Vec<&Value> = v["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["source"] == "accounting-transcripts")
        .collect();
    assert_eq!(rows.len(), 1, "{v}");
    assert_eq!(rows[0]["subject"], "session:local/codex/s1", "{v}");
    assert_eq!(rows[0]["state"], "present", "{v}");
}

/// §FS-trace.6 item 4
#[test]
fn the_pr_block_carries_markers_and_the_work() {
    let fx = fixture("pr");
    let r = fx
        .env
        .histor(&["trace", "--scope", "demo", WORK_A, "--format", "pr"]);
    let out = r.out();
    assert_eq!(r.code, 0);
    assert!(out.starts_with("<!-- histor:v1:start -->\n"), "{out}");
    assert!(out.contains(&format!("Histor-Work: {WORK_A}\n")), "{out}");
    assert!(out.ends_with("<!-- histor:v1:end -->\n"), "{out}");
}

/// §FS-trace.7 item 3 §FS-scope-file.1: the PR block follows the `[links]`
/// policy the work's records retained, so `pr_description = false` leaves it
/// empty between its markers.
#[test]
fn the_pr_block_follows_the_retained_links_policy() {
    if !crate::fixture::has_git() {
        return;
    }
    let env = Env::new("pr-links");
    let app = crate::fixture::repo(&env.dir.join("app"), "sha1");
    env.scope(
        "demo",
        &[],
        &[&app],
        &[("pr_description = true", "pr_description = false")],
    );
    let b = env.histor_in(&app, &["begin"], &[], b"");
    assert_eq!(b.code, 0, "{}", String::from_utf8_lossy(&b.stderr));
    let w = b.out().trim().to_string();
    let r = env.histor(&["trace", "--scope", "demo", &w, "--format", "pr"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        r.out(),
        "<!-- histor:v1:start -->\n<!-- histor:v1:end -->\n",
        "nothing between the markers"
    );
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let s = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("HOME", dir)
        .output()
        .unwrap();
    assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stderr));
}

/// Line queries blame a readable checkout. §FS-trace.9 item 1 §FS-trace.2 item 2
#[test]
fn a_line_query_blames_the_checkout() {
    let fx = fixture("line");
    let repo = fx.env.dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "synthetic"]);
    let r = fx.env.histor(&[
        "trace",
        "--scope",
        "demo",
        "--repo",
        "repo",
        "--line",
        "a.txt:1-2",
        "--format",
        "json",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let lines = &v["query"]["lines"];
    assert_eq!(
        (&lines["start"], &lines["end"]),
        (&json!(1), &json!(2)),
        "{v}"
    );
    let runs = lines["blame"].as_array().expect("one blame run");
    assert_eq!(runs.len(), 1, "one commit wrote both lines: {v}");
    assert_eq!((&runs[0]["start"], &runs[0]["end"]), (&json!(1), &json!(2)));
    assert_eq!(runs[0]["revision"], v["query"]["revision"], "{v}");
    assert!(v["gaps"].to_string().contains("editor_unavailable"), "{v}");
    let r = fx.env.histor(&[
        "trace", "--scope", "demo", "--repo", "repo", "--line", "b.txt:1",
    ]);
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (2, json!("path_missing"))
    );
    let r = fx.env.histor(&[
        "trace", "--scope", "demo", "--repo", "repo", "--line", "a.txt:9",
    ]);
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (2, json!("selector_invalid"))
    );
}

/// A line query blamed at `HEAD` whose checkout file differs, staged or not,
/// answers `HEAD`'s lines byte for byte and says so on stderr; `--rev` names
/// the revision, so it prints no note. §FS-trace.10 item 3 §FS-trace.8 item 2
/// §FS-cli.5 item 3
#[test]
fn a_line_query_on_an_edited_file_notes_the_revision_it_blamed() {
    let fx = fixture("line-dirty");
    let repo = fx.env.dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "synthetic"]);
    let ask = |extra: &[&str]| {
        let base = ["--json", "trace", "--scope", "demo", "--repo", "repo"];
        fx.env
            .histor(&[&base[..], extra, &["line:a.txt:1"]].concat())
    };
    let clean = ask(&[]);
    assert_eq!(clean.code, 0, "{}", String::from_utf8_lossy(&clean.stderr));
    assert!(clean.stderr.is_empty(), "a clean file prints no note");
    let rev = clean.json()["query"]["revision"]
        .as_str()
        .unwrap()
        .to_string();
    let note = format!(
        "histor: note: a.txt differs in the checkout from {rev}; the lines are that revision's\n"
    );
    fs::write(repo.join("a.txt"), "edited, never committed\ntwo\n").unwrap();
    let dirty = ask(&[]);
    assert_eq!(dirty.code, 0, "{}", String::from_utf8_lossy(&dirty.stderr));
    assert_eq!(
        dirty.stdout, clean.stdout,
        "dirty files never enter the answer"
    );
    assert_eq!(String::from_utf8_lossy(&dirty.stderr), note);
    git(&repo, &["add", "a.txt"]);
    let staged = ask(&[]);
    assert_eq!(staged.stdout, clean.stdout);
    assert_eq!(String::from_utf8_lossy(&staged.stderr), note, "staged");
    let named = ask(&["--rev", &rev]);
    assert_eq!(named.code, 0, "{}", String::from_utf8_lossy(&named.stderr));
    assert!(named.stderr.is_empty(), "--rev names the revision blamed");
}

/// A range whose end is past the last line is beyond the file, however git
/// clamps it; a range ending on the last line, terminated or not, answers.
/// §FS-trace.10 item 3
#[test]
fn a_line_range_ending_past_the_file_is_selector_invalid() {
    let fx = fixture("line-end");
    let repo = fx.env.dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
    fs::write(repo.join("b.txt"), "one\ntwo").unwrap();
    git(&repo, &["add", "a.txt", "b.txt"]);
    git(&repo, &["commit", "-qm", "synthetic"]);
    let trace = |line: &str| {
        fx.env.histor(&[
            "trace", "--scope", "demo", "--repo", "repo", "--line", line, "--format", "json",
        ])
    };
    for line in ["a.txt:2-99", "a.txt:1-3", "b.txt:2-3"] {
        let r = trace(line);
        assert_eq!(r.code, 2, "{line}: {}", String::from_utf8_lossy(&r.stdout));
        assert_eq!(r.error()["code"], json!("selector_invalid"), "{line}");
    }
    for line in ["a.txt:2-2", "b.txt:1-2"] {
        let r = trace(line);
        assert_eq!(r.code, 0, "{line}: {}", String::from_utf8_lossy(&r.stderr));
    }
}

/// No configuration reaches `git-blame-v1`: the caller's `GIT_CONFIG_*`
/// variables and the checkout's own `blame.ignoreRevsFile`, textconv driver
/// and `diff.indentHeuristic` leave every line on the commit that changed it,
/// byte for byte. §FS-trace.8 item 3 §DF-blame-defaults
#[test]
fn a_line_query_ignores_the_checkouts_blame_configuration() {
    let fx = fixture("line-config");
    let repo = fx.env.dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("a.txt"), "a\nb\n").unwrap();
    fs::write(repo.join("c.txt"), "1\n2\na\n\nb\n3\n4\n").unwrap();
    git(&repo, &["add", "a.txt", "c.txt"]);
    git(&repo, &["commit", "-qm", "one"]);
    fs::write(repo.join("a.txt"), "a\nB\n").unwrap();
    fs::write(repo.join("c.txt"), "1\n2\na\n\nb\na\n\nb\n3\n4\n").unwrap();
    git(&repo, &["commit", "-qam", "two"]);
    let ask = |env: &[(&str, &str)]| {
        ["line:a.txt:2", "line:c.txt:4-8"].map(|sel| {
            let args = ["--json", "trace", "--scope", "demo", "--repo", "repo", sel];
            let r = fx.env.histor_with(&args, env);
            assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
            String::from_utf8(r.stdout).unwrap()
        })
    };
    let plain = ask(&[]);
    let v: Value = serde_json::from_str(&plain[0]).unwrap();
    let two = v["query"]["revision"].as_str().unwrap().to_string();
    assert_eq!(
        v["query"]["lines"]["blame"][0]["revision"],
        json!(two),
        "{v}"
    );
    let ignore = fx.env.dir.join("ignore-revs");
    fs::write(&ignore, format!("{}\n", two.rsplit(':').next().unwrap())).unwrap();
    let file = ignore.to_str().unwrap();
    let count = [
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", "blame.ignoreRevsFile"),
        ("GIT_CONFIG_VALUE_0", file),
    ];
    assert_eq!(ask(&count), plain, "GIT_CONFIG_COUNT");
    let param = format!("'blame.ignorerevsfile={file}'");
    assert_eq!(
        ask(&[("GIT_CONFIG_PARAMETERS", &param)]),
        plain,
        "GIT_CONFIG_PARAMETERS"
    );
    git(&repo, &["config", "blame.ignoreRevsFile", file]);
    git(&repo, &["config", "diff.indentHeuristic", "false"]);
    git(&repo, &["config", "diff.upper.textconv", "sed y/b/B/"]);
    fs::write(repo.join(".git/info/attributes"), "a.txt diff=upper\n").unwrap();
    assert_eq!(ask(&[]), plain, "the checkout's own configuration");
}

/// §FS-link
#[test]
fn link_declares_once_and_validates_its_endpoints() {
    let fx = fixture("link");
    let pr = "pr:github.com/o/r#7";
    let args = [
        "link", "--scope", "demo", pr, WORK_A, "--as", "answers", "--format", "json",
    ];
    let r = fx.env.histor(&args);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let head1 = head(&fx.vault);
    assert_eq!(r.json()["record"], json!(head1), "{}", r.out());
    assert_eq!(read_record(&fx.vault, &head1)["kind"], "declare");
    let r = fx.env.histor(&args);
    assert_eq!(r.code, 0);
    assert_eq!(r.json()["status"], "noop", "{}", r.out());
    assert_eq!(head(&fx.vault), head1, "idempotent");

    let v = trace(&fx, &[]).json();
    assert!(
        v["relations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["from"] == pr && r["basis"] == "declared"),
        "{v}"
    );
    for bad in [
        &["link", "--scope", "demo", pr, WORK_B, "--as", "answers"][..],
        &[
            "link",
            "--scope",
            "demo",
            &fx.capture,
            WORK_A,
            "--as",
            "answers",
        ],
        &[
            "link",
            "--scope",
            "demo",
            "git:sha1:11",
            WORK_A,
            "--as",
            "lands",
        ],
    ] {
        let r = fx.env.histor(bad);
        assert_eq!(r.code, 2, "{bad:?}");
    }
}

/// §FS-link item 2 §DF-link-git-without-format: without `--repo`, forty
/// digits name the held SHA-256 commit they begin, as log resolves them, and
/// never a SHA-1 entity that would make the commit's abbreviations ambiguous;
/// forty digits nothing retained begins are the SHA-1 oid.
#[test]
fn link_resolves_forty_digits_among_the_retained_ids() {
    if !has_git() {
        return;
    }
    let env = Env::new("link-git40");
    let app = repo(&env.dir.join("app"), "sha256");
    env.scope("demo", &[], &[&app], &[]);
    let dir = app.to_str().unwrap();
    let oid = crate::fixture::git(&app, &["rev-parse", "HEAD"]);
    let r = env.histor(&[
        "keep",
        "--scope",
        "demo",
        "--repo",
        dir,
        &format!("git:{oid}"),
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let w = env.histor(&["begin", "--scope", "demo", "--repo", dir]);
    assert_eq!(w.code, 0, "{}", String::from_utf8_lossy(&w.stderr));
    let w = w.out().trim().to_string();
    let unheld = "2".repeat(40);
    for from in [&oid[..40], &unheld] {
        let sel = format!("git:{from}");
        let r = env.histor(&["link", "--scope", "demo", &sel, &w, "--as", "part-of"]);
        assert_eq!(r.code, 0, "{sel}: {}", String::from_utf8_lossy(&r.stderr));
    }
    let shown = env.histor(&["show", "--scope", "demo", &w, "--json"]);
    assert_eq!(shown.code, 0, "{}", String::from_utf8_lossy(&shown.stderr));
    let mut from: Vec<String> = shown.json()["relations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == "part-of" && r["basis"] == "declared")
        .filter_map(|r| r["from"].as_str().map(String::from))
        .filter(|f| f.starts_with("git:"))
        .collect();
    from.sort();
    let want = [format!("git:sha1:{unheld}"), format!("git:sha256:{oid}")];
    assert_eq!(from, want);
    let log = env.histor(&["log", "--scope", "demo", &format!("git:{}", &oid[..12])]);
    assert_eq!(log.code, 0, "{}", String::from_utf8_lossy(&log.stderr));
}

/// §FS-show item 4: an entity prints its node and the relations with it as an
/// endpoint, exactly as its trace computes those rows.
#[test]
fn show_of_an_entity_prints_its_node_and_the_relations_that_touch_it() {
    let fx = fixture("show-entity");
    let pr = "pr:github.com/o/r#7";
    let link = ["link", "--scope", "demo", pr, WORK_A, "--as", "answers"];
    assert_eq!(fx.env.histor(&link).code, 0);
    let show = |sel: &str, extra: &[&str]| {
        let mut args = vec!["show", "--scope", "demo", sel];
        args.extend_from_slice(extra);
        fx.env.histor(&args)
    };
    let full = trace(&fx, &[]).json();
    let rel = |from: &str| -> Value {
        full["relations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["from"] == from)
            .cloned()
            .unwrap()
    };
    let node = |id: &str| -> Value {
        full["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id)
            .cloned()
            .unwrap()
    };

    // The revision's trace reaches the pull request through the work, but
    // only the relation it is an endpoint of touches it.
    let r = show(REV, &["--format", "json"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let want = json!({"node": node(REV), "relations": [rel(REV)]});
    assert_eq!(r.stdout, canonical(&want), "{}", r.out());
    let text = show(REV, &[]).out();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    // Each row prints as trace text prints it. §FS-trace.4
    assert_eq!(lines[0], format!("node revision {}", &REV[..21]), "{text}");
    assert_eq!(
        lines[1],
        format!("relation {} lands {WORK_A} observed", &REV[..21]),
        "{text}"
    );

    let v = show(WORK_A, &["--format", "json"]).json();
    assert_eq!(v["node"], node(WORK_A));
    assert_eq!(v["relations"], json!([rel(REV), rel(pr)]), "{v}");
    // A cut before the link answers from that prefix.
    let v = show(WORK_A, &["--at", &fx.capture, "--format", "json"]).json();
    assert_eq!(v["relations"], json!([rel(REV)]), "{v}");

    let unheld = show("pr:github.com/o/r#9", &[]);
    assert_eq!(
        (unheld.code, unheld.error()["code"].clone()),
        (1, json!("bytes_missing"))
    );
    for (extra, sel) in [(&[][..], "line:src/a.rs:1"), (&["--raw"][..], WORK_A)] {
        let r = show(sel, extra);
        assert_eq!(r.code, 2, "{sel} {extra:?}: {}", r.out());
        assert_eq!(r.error()["operation"], "show");
    }
}

/// A minted id the scope never recorded and a self-relation resolve to no
/// relation; a run or review resolves through its recorded root.
/// §FS-link §DF-link-endpoints
#[test]
fn link_refuses_unrecorded_minted_ids_and_self_relations() {
    let fx = fixture("link-endpoints");
    let none = json!({"record": null, "object": null, "locator": null});
    let body = event(
        json!([{"from": "rhei:o/r/run/1", "type": "part-of", "to": "rhei:o/r",
                "basis": "observed", "evidence": none}]),
        json!({}),
    );
    let body = put_object(&fx.vault, &canonical(&body));
    append_record(
        &fx.vault,
        "capture",
        &[WORK_A],
        None,
        Some(&body),
        &[],
        Value::Null,
    );
    let before = head(&fx.vault);
    let short = REV.replacen("git:sha1:", "git:", 1);
    for (from, to, ty) in [
        ("rhei:o/nosuch/review/t/1", REV, "reviews"),
        ("rhei:o/nosuch", WORK_A, "part-of"),
        (REV, REV, "lands"),
        (short.as_str(), REV, "lands"),
        (WORK_A, WORK_A, "part-of"),
    ] {
        let r = fx
            .env
            .histor(&["link", "--scope", "demo", from, to, "--as", ty]);
        assert_eq!(
            (r.code, r.error()["code"].clone()),
            (2, json!("selector_invalid")),
            "{from} {ty} {to}"
        );
        assert_eq!(head(&fx.vault), before, "nothing written: {from} {ty} {to}");
    }
    for (from, to, ty) in [
        ("rhei:o/r/review/t/1", REV, "reviews"),
        ("rhei:o/r", WORK_A, "part-of"),
    ] {
        let r = fx
            .env
            .histor(&["link", "--scope", "demo", from, to, "--as", ty]);
        assert_eq!(r.code, 0, "{from} {ty} {to}: {}", r.out());
    }
}

/// A work a record names only as a relation endpoint (a capture's part-of
/// from a `Histor-Work` trailer) is shown, but not recorded: link refuses it
/// and writes nothing, since a declaration would then name it in a `work`
/// array. §FS-link item 2 §DF-a-work-is-recorded-by-a-policy
#[test]
fn link_refuses_a_work_a_record_names_only_through_a_relation() {
    let fx = fixture("link-relation-work");
    let none = json!({"record": null, "object": null, "locator": null});
    let body = event(
        json!([{"from": REV, "type": "part-of", "to": WORK_B,
                "basis": "recorded", "evidence": none}]),
        json!({}),
    );
    let body = put_object(&fx.vault, &canonical(&body));
    append_record(
        &fx.vault,
        "capture",
        &[],
        None,
        Some(&body),
        &[],
        Value::Null,
    );
    let r = fx.env.histor(&["show", "--scope", "demo", WORK_B]);
    assert_eq!(r.code, 0, "{}", r.out());
    let before = head(&fx.vault);
    let r = fx
        .env
        .histor(&["link", "--scope", "demo", REV, WORK_B, "--as", "authored"]);
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (2, json!("selector_invalid"))
    );
    assert_eq!(head(&fx.vault), before, "nothing written");
}

/// A malformed selector's refusal names the form it came closest to: a short
/// bare hex is a git id abbreviated too far, a bare word points at its lines,
/// and an unknown type before a colon is named. §FS-identifiers.2 item 3
/// §DF-selector-hints
#[test]
fn malformed_selectors_refuse_with_a_typed_hint() {
    let fx = fixture("selector-hints");
    let before = head(&fx.vault);
    let short = &REV["git:sha1:".len()..][..10];
    let cases = [
        (
            vec!["trace", short],
            "git id abbreviated below 12 hex digits",
        ),
        (
            vec!["trace", "F1A2B3C4D5E6"],
            "git id must be lowercase hex",
        ),
        (
            vec!["trace", "f"],
            "not a selector: \"f\"; lines are line:f:<start>[-<end>]",
        ),
        (
            vec!["trace", "worktree:abc"],
            "unknown selector type \"worktree:\"; types are histor, record, \
             object, git, pr, issue, rhei, session, matter, mail, line and \
             workspace",
        ),
        (
            vec!["trace", "workspace:abc"],
            "a workspace path is absolute",
        ),
        (
            vec!["link", short, REV, "--as", "lands"],
            "git id abbreviated below 12 hex digits",
        ),
    ];
    for (args, detail) in cases {
        let mut argv = vec![args[0], "--scope", "demo"];
        argv.extend(&args[1..]);
        let r = fx.env.histor(&argv);
        let e = r.error();
        assert_eq!(
            (r.code, e["code"].clone(), e["detail"].clone()),
            (2, json!("selector_invalid"), json!(detail)),
            "{args:?}"
        );
        assert_eq!(e["candidates"], json!([]), "{args:?}");
    }
    assert_eq!(head(&fx.vault), before, "nothing written");
}

/// A revision named by a ref or a revision expression is refused naming the
/// typed form, never as lines of a file of that name; bare hex outside a
/// repository context is refused with the `git:` spelling to retry with,
/// naming `--repo` only where the command takes one, from any directory.
/// §FS-identifiers.2 item 3 §FS-identifiers.3 item 3 §FS-trace.10 item 1
/// §DF-selector-hints
#[test]
fn revision_like_selectors_refuse_naming_git_hex() {
    if !has_git() {
        return;
    }
    let env = Env::new("revision-hints");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let oid = crate::fixture::git(&app, &["rev-parse", "HEAD"]);
    let hex = &oid[..12];
    let dir = app.to_str().unwrap();
    let rev = "a revision is git:<12-64 lowercase hex>";
    let lines = |w: &str| format!("not a selector: \"{w}\"; lines are line:{w}:<start>[-<end>]");
    let cases = [
        (
            vec!["trace", "--repo", dir, "main"],
            format!("{rev}, not \"main\""),
        ),
        (
            vec!["trace", "--repo", dir, "HEAD~1"],
            format!("{rev}, not \"HEAD~1\""),
        ),
        (vec!["trace", "HEAD"], format!("{rev}, not \"HEAD\"")),
        (vec!["trace", "main^"], format!("{rev}, not \"main^\"")),
        (
            vec!["trace", "main@{1}"],
            format!("{rev}, not \"main@{{1}}\""),
        ),
        // A word --repo resolves as no revision, and any word without
        // --repo, keeps its line hint: the cwd never resolves a git id.
        (vec!["trace", "--repo", dir, "README"], lines("README")),
        (vec!["trace", "main"], lines("main")),
        (
            vec!["trace", hex],
            format!("bare hex names a git revision only with --repo; write git:{hex}"),
        ),
        (
            vec!["log", hex],
            format!("bare hex is no log selector; write git:{hex}"),
        ),
        (
            vec!["show", hex],
            format!("bare hex is no show selector; write git:{hex}"),
        ),
    ];
    for (args, detail) in cases {
        let mut argv = vec![args[0], "--scope", "demo"];
        argv.extend(&args[1..]);
        let r = env.histor_in(&app, &argv, &[], b"");
        let e = r.error();
        assert_eq!(
            (r.code, e["code"].clone(), e["detail"].clone()),
            (2, json!("selector_invalid"), json!(detail)),
            "{args:?}"
        );
        assert_eq!(e["candidates"], json!([]), "{args:?}");
    }
}

/// An option that takes one form names that form when refused, never the
/// positional selector's line hint, and a value spelled as the form keeps its
/// own reason. §FS-identifiers.2 item 4 §FS-trace.3 §DF-option-values
#[test]
fn option_values_refuse_with_the_form_the_option_takes() {
    let fx = fixture("option-values");
    let before = head(&fx.vault);
    let at = "--at takes record:<12-64 lowercase hex>";
    let rev = "--rev takes git:<12-64 lowercase hex>";
    let cases = [
        (
            vec!["trace", WORK_A, "--at", "HEAD~1"],
            format!("{at}, not \"HEAD~1\""),
        ),
        (
            vec!["trace", WORK_A, "--at", REV],
            format!("{at}, not \"{REV}\""),
        ),
        (
            vec!["trace", WORK_A, "--at", "record:main"],
            format!("{at}: record id must be lowercase hex"),
        ),
        (
            vec!["restore", WORK_A, "--to", "out", "--at", "main"],
            format!("{at}, not \"main\""),
        ),
        (vec!["log", "--at", "feat"], format!("{at}, not \"feat\"")),
        (
            vec!["verify", "--at", "feat"],
            format!("{at}, not \"feat\""),
        ),
        (
            vec!["trace", "--rev", "feat", "line:x:1"],
            format!("{rev}, not \"feat\""),
        ),
        (
            vec!["trace", "--rev", "main", "line:x:1"],
            format!("{rev}, not \"main\""),
        ),
        (
            vec!["trace", "--rev", "git:feat", "line:x:1"],
            format!("{rev}: git id must be lowercase hex"),
        ),
        (
            vec!["trace", "--rev", "cafe", "line:x:1"],
            format!("{rev}: git id abbreviated below 12 hex digits"),
        ),
    ];
    for (args, detail) in cases {
        let mut argv = vec![args[0], "--scope", "demo"];
        argv.extend(&args[1..]);
        let r = fx.env.histor(&argv);
        let e = r.error();
        assert_eq!(
            (r.code, e["code"].clone(), e["detail"].clone()),
            (2, json!("selector_invalid"), json!(detail)),
            "{args:?}"
        );
        assert_eq!(e["candidates"], json!([]), "{args:?}");
    }
    assert!(!fx.env.dir.join("out").exists(), "nothing published");
    assert_eq!(head(&fx.vault), before, "nothing written");
}

/// A `--code-base` that names no readable git repository is a usage error,
/// exit 2, before anything is read or written. §FS-identifiers.5 item 5
/// §DF-option-values
#[test]
fn a_missing_code_base_is_refused() {
    let fx = fixture("missing-code-base");
    let before = head(&fx.vault);
    let base = ["--code-base", "missing-base"];
    for args in [
        vec!["restore", WORK_A, "--to", "out"],
        vec!["trace", WORK_A],
        vec!["verify"],
    ] {
        let mut argv = vec![args[0], "--scope", "demo"];
        argv.extend(&args[1..]);
        argv.extend(base);
        let r = fx.env.histor(&argv);
        let e = r.error();
        assert_eq!(
            (r.code, e["code"].clone(), e["detail"].clone()),
            (
                2,
                json!("usage"),
                json!("--code-base \"missing-base\" is no readable git repository")
            ),
            "{args:?}"
        );
    }
    assert!(!fx.env.dir.join("out").exists(), "nothing published");
    assert_eq!(head(&fx.vault), before, "nothing written");
}

/// §FS-restore.2 §FS-restore.3 §FS-restore.5
#[test]
fn restore_lays_out_a_recovery_tree_and_refuses_an_existing_destination() {
    let fx = fixture("restore");
    let r = fx
        .env
        .histor(&["restore", "--scope", "demo", WORK_A, "--to", "out"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let out = fx.env.dir.join("out");
    let hex = fx.prompt.strip_prefix("object:").unwrap();
    assert_eq!(
        fs::read(out.join(format!("prompts/{hex}.md"))).unwrap(),
        b"a synthetic prompt\n"
    );
    let manifest: Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["schema"], "histor.restore.v1");
    assert_eq!(manifest["files"].as_array().unwrap().len(), 3, "{manifest}");
    let build: Value = serde_json::from_slice(&fs::read(out.join("BUILD.json")).unwrap()).unwrap();
    assert_eq!(build["schema"], "histor.build.v1");

    let r = fx
        .env
        .histor(&["restore", "--scope", "demo", WORK_A, "--to", "out"]);
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (2, json!("destination_exists"))
    );
}

/// §FS-erase.2 §FS-erase.3 §FS-erase.4 §FS-restore.5
#[test]
fn erase_takes_the_closure_and_nothing_resurrects_it() {
    let fx = fixture("erase");
    let dry = fx.env.histor(&[
        "erase",
        "--scope",
        "demo",
        &fx.prompt,
        "--reason",
        "test",
        "--dry-run",
        "--format",
        "json",
    ]);
    assert_eq!(dry.code, 0, "{}", String::from_utf8_lossy(&dry.stderr));
    let items = dry.json()["items"].to_string();
    for id in [&fx.prompt, &fx.archive, &fx.capture] {
        assert!(items.contains(id.as_str()), "{items}");
    }
    assert!(
        object_path(&fx.vault, &fx.prompt).exists(),
        "a dry run changes nothing"
    );

    let r = fx.env.histor(&[
        "erase",
        "--scope",
        "demo",
        &fx.prompt,
        "--reason",
        "test",
        "--reason-code",
        "secret_exposure",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    for o in [&fx.prompt, &fx.archive] {
        assert!(!object_path(&fx.vault, o).exists(), "{o}");
    }
    let v = trace(&fx, &[]).json();
    assert_eq!(v["status"], "partial", "{v}");
    assert!(v["gaps"].to_string().contains("\"erased\""), "{v}");
    assert!(v["erasure_head"].is_string(), "{v}");

    let r = fx.env.histor(&["verify", "--scope", "demo"]);
    assert_eq!(r.code, 0, "{}", r.out());

    // No resurrection: reindex, an earlier cut, and restore all keep it out.
    assert_eq!(fx.env.histor(&["reindex", "--scope", "demo"]).code, 0);
    assert!(!object_path(&fx.vault, &fx.prompt).exists());
    let v = trace(&fx, &["--at", &fx.capture]).json();
    assert!(v["gaps"].to_string().contains("\"erased\""), "{v}");
    let r = fx
        .env
        .histor(&["restore", "--scope", "demo", WORK_A, "--to", "out"]);
    assert_eq!(r.code, 1, "{}", r.out());
    assert!(!fx.env.dir.join("out").exists(), "nothing is published");
    let staged = fs::read_dir(&fx.env.dir)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("staging")
        })
        .count();
    assert_eq!(staged, 0);
    let r = fx.env.histor(&[
        "restore",
        "--scope",
        "demo",
        WORK_A,
        "--to",
        "out",
        "--allow-partial",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let m: Value =
        serde_json::from_slice(&fs::read(fx.env.dir.join("out/manifest.json")).unwrap()).unwrap();
    assert!(!m["gaps"].as_array().unwrap().is_empty(), "{m}");

    let again = fx.env.histor(&[
        "erase", "--scope", "demo", &fx.prompt, "--reason", "test", "--format", "json",
    ]);
    assert_eq!(
        (again.code, again.json()["status"].clone()),
        (0, json!("noop"))
    );
}

/// An audit by object finds its erasure: log lists the erase records whose
/// header names the object, besides the record that held it. §FS-log.1
/// §FS-records.6
#[test]
fn log_by_object_lists_the_erase_records_that_name_it() {
    let fx = fixture("erase-log");
    let r = fx
        .env
        .histor(&["erase", "--scope", "demo", &fx.prompt, "--reason", "test"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    for o in [&fx.prompt, &fx.archive] {
        let got = fx
            .env
            .histor(&["log", "--scope", "demo", o, "--limit", "0", "--json"]);
        assert_eq!(got.code, 0, "{}", String::from_utf8_lossy(&got.stderr));
        let kinds: Vec<Value> = got.json()["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["kind"].clone())
            .collect();
        assert_eq!(
            kinds,
            [
                json!("erase-complete"),
                json!("erase-intent"),
                json!("capture")
            ],
            "{o}"
        );
    }
}

/// An intent without its completion withholds the bytes and fails verify.
/// §FS-erase.3 item 1 §FS-verify.2 item 4
#[test]
fn a_pending_erase_withholds_and_fails_verify() {
    let fx = fixture("pending");
    pending_intent(&fx);
    let r = fx.env.histor(&["verify", "--scope", "demo"]);
    assert_eq!(r.code, 1, "{}", r.out());
    assert!(r.out().contains("erase_pending"), "{}", r.out());
    let v = trace(&fx, &[]).json();
    assert!(v["gaps"].to_string().contains("\"erased\""), "{v}");
}

fn pending_intent(fx: &Fx) {
    let header = json!({"targets": [fx.prompt], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    append_record(
        &fx.vault,
        "erase-intent",
        &[WORK_A],
        None,
        None,
        &[],
        header,
    );
}

/// A scope image taken while an erasure is pending omits the tombstoned bytes,
/// shard directories included; the retry in the image completes it there.
/// §FS-erase.3 item 1 §FS-restore.6
#[test]
fn a_retry_in_a_scope_image_completes_a_pending_erase() {
    let fx = fixture("image-pending");
    pending_intent(&fx);
    let img = fx.env.dir.join("img");
    let img = img.to_str().unwrap();
    let r = fx
        .env
        .histor(&["restore", "--scope", "demo", "--scope-image", "--to", img]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert!(!object_path(Path::new(img), &fx.prompt)
        .parent()
        .unwrap()
        .exists());
    let r = fx.env.histor(&[
        "erase", "--store", img, &fx.prompt, "--reason", "test", "--format", "json",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let log = fx.env.histor(&["log", "--store", img, "--json"]);
    assert_eq!(log.json()["records"][0]["kind"], json!("erase-complete"));
    let v = fx.env.histor(&["verify", "--store", img]);
    assert_eq!(v.code, 0, "{}", v.out());
}

/// A retry that fails appends nothing, so stdout stays empty and stderr
/// carries the one error. §FS-erase.3 item 1 §FS-cli.5 item 2
#[test]
fn a_failed_retry_of_a_pending_erase_leaves_stdout_empty() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture("retry-fails");
    pending_intent(&fx);
    let shard = object_path(&fx.vault, &fx.prompt)
        .parent()
        .unwrap()
        .to_path_buf();
    fs::set_permissions(&shard, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(shard.join("probe"), b"").is_ok() {
        // Permissions do not bind this user (root): nothing to provoke.
        fs::set_permissions(&shard, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let before = head(&fx.vault);
    let r = fx.env.histor(&[
        "erase", "--scope", "demo", &fx.prompt, "--reason", "test", "--format", "json",
    ]);
    fs::set_permissions(&shard, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.out(), "");
    let e: Value = serde_json::from_slice(&r.stderr).unwrap();
    assert_eq!(e["code"], json!("io_failed"), "{e}");
    assert_eq!(head(&fx.vault), before);
}

fn checkpoint(fx: &Fx) -> PathBuf {
    let h = head(&fx.vault);
    let r = read_record(&fx.vault, &h);
    let scope = r["scope"].as_str().unwrap();
    let scope = scope.strip_prefix("scope:").unwrap_or(scope);
    let line = json!({"schema": "histor.witness.v1", "scope": scope, "seq": r["seq"],
                      "head": h, "previous": r["parent"]});
    let p = fx.env.dir.join("checkpoint");
    fs::write(&p, canonical(&line)).unwrap();
    p
}

fn verifier(fx: &Fx, name: &str, exit: u8, pin: Option<&str>) {
    let p = fx.env.dir.join(name);
    executable(&p, &format!("#!/bin/sh\nexit {exit}\n"));
    let pin = pin.map_or_else(|| sha256(&fs::read(&p).unwrap()), str::to_string);
    let file = fx.env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let text = text.replace(
        "[witness]\n",
        &format!("[witness]\nverifier = \"{}@sha256:{pin}\"\n", p.display()),
    );
    fs::write(&file, text).unwrap();
}

/// §FS-witness.4
#[test]
fn only_an_authenticated_equal_satisfies_require_witness() {
    let fx = fixture("witness");
    let cp = checkpoint(&fx);
    let cp = cp.to_str().unwrap();
    let state = |r: &Run| r.json()["witness"]["state"].clone();
    let verify = |extra: &[&str]| {
        let mut a = vec![
            "verify",
            "--scope",
            "demo",
            "--format",
            "json",
            "--witness-file",
            cp,
        ];
        a.extend_from_slice(extra);
        fx.env.histor(&a)
    };
    let r = verify(&[]);
    assert_eq!((r.code, state(&r)), (0, json!("equal")), "{}", r.out());
    let r = verify(&["--require-witness"]);
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (1, json!("witness_failed"))
    );

    let base = fs::read_to_string(fx.env.scope_file("demo")).unwrap();
    verifier(&fx, "accept", 0, None);
    let r = verify(&["--require-witness"]);
    assert_eq!((r.code, state(&r)), (0, json!("equal")), "{}", r.out());

    fs::write(fx.env.scope_file("demo"), &base).unwrap();
    verifier(&fx, "pinned", 0, Some(&"0".repeat(64)));
    let r = verify(&[]);
    assert_eq!(state(&r), "unavailable", "a pin mismatch");

    fs::write(fx.env.scope_file("demo"), &base).unwrap();
    verifier(&fx, "reject", 1, None);
    let r = verify(&[]);
    assert_eq!((r.code, state(&r)), (1, json!("invalid_signature")));

    fs::write(fx.env.scope_file("demo"), &base).unwrap();
    append(&fx.vault, &[WORK_A], None);
    let r = verify(&[]);
    assert_eq!((r.code, state(&r)), (0, json!("behind")), "{}", r.out());
}

/// §FS-output.4 §FS-witness.4: the witness says whether the pinned verifier
/// authenticated the checkpoint, so an unauthenticated `equal` shows why
/// `--require-witness` fails, and a rejection says the verifier rejected it.
#[test]
fn the_witness_reports_whether_the_checkpoint_was_authenticated() {
    let fx = fixture("witness-auth");
    let cp = checkpoint(&fx);
    let cp = cp.to_str().unwrap();
    let verify = || {
        fx.env.histor(&[
            "verify",
            "--scope",
            "demo",
            "--format",
            "json",
            "--witness-file",
            cp,
        ])
    };
    let seen = |r: &Run| {
        let w = &r.json()["witness"];
        (r.code, w["state"].clone(), w["authenticated"].clone())
    };
    let r = verify();
    assert_eq!(seen(&r), (0, json!("equal"), json!(false)), "{}", r.out());

    let base = fs::read_to_string(fx.env.scope_file("demo")).unwrap();
    verifier(&fx, "accept", 0, None);
    let r = verify();
    assert_eq!(seen(&r), (0, json!("equal"), json!(true)), "{}", r.out());

    fs::write(fx.env.scope_file("demo"), &base).unwrap();
    verifier(&fx, "reject", 1, None);
    let r = verify();
    assert_eq!(seen(&r), (1, json!("invalid_signature"), json!(false)));
    let detail = r.error()["detail"].as_str().unwrap().to_string();
    assert!(detail.contains("verifier rejected"), "{detail}");
    let doc = r.json();
    let finding = doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["code"] == "witness_invalid_signature")
        .unwrap();
    assert_eq!(finding["detail"], json!(detail));
}

/// A durable loss stays visible: trace reaches a `loss` record through a lost
/// item's target or through the record's work, and reports a `loss` gap with
/// the recorded reason, so the answer is partial. §FS-workspace.3
/// §FS-trace.9 item 2 §FS-trace.9 item 7 §FS-trace.6
#[test]
fn trace_reports_a_recorded_loss_as_a_gap() {
    if !has_git() {
        return;
    }
    let env = Env::new("loss-gap");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let repo_arg = app.to_str().unwrap();
    let gone = format!("git:sha1:{}", "1".repeat(40));
    let loss_gaps = |w: &str| -> (Value, Vec<Value>) {
        let v = env
            .histor(&["trace", "--scope", "demo", w, "--format", "json"])
            .json();
        let rows = v["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["code"] == "loss")
            .cloned()
            .collect();
        (v, rows)
    };

    // Reached through the lost target, once a relation joins it to a work.
    let r = env.histor(&[
        "--json",
        "keep",
        "--scope",
        "demo",
        "--repo",
        repo_arg,
        &gone,
        "--allow-loss",
        "gone",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let loss = r.json()["record"].as_str().unwrap().to_string();
    let w = env
        .histor_in(&app, &["begin", "--scope", "demo"], &[], b"")
        .out()
        .trim()
        .to_string();
    let r = env.histor(&["link", "--scope", "demo", &gone, &w, "--as", "part-of"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    for q in [w.as_str(), gone.as_str()] {
        let (v, rows) = loss_gaps(q);
        assert_eq!(v["status"], "partial", "{v}");
        assert_eq!(rows.len(), 1, "{v}");
        assert_eq!(rows[0]["subject"], gone.as_str(), "{v}");
        assert_eq!(rows[0]["detail"], "gone", "{v}");
        assert_eq!(rows[0]["evidence"]["record"], loss.as_str(), "{v}");
    }

    // Reached through the record's work.
    let w2 = env
        .histor_in(&app, &["begin", "--scope", "demo"], &[], b"")
        .out()
        .trim()
        .to_string();
    let gone2 = format!("git:sha1:{}", "2".repeat(40));
    let r = env.histor(&[
        "--json",
        "keep",
        "--scope",
        "demo",
        "--repo",
        repo_arg,
        &gone2,
        "--work",
        &w2,
        "--allow-loss",
        "pruned",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let (v, rows) = loss_gaps(&w2);
    assert_eq!(v["status"], "partial", "{v}");
    assert_eq!(rows.len(), 1, "{v}");
    assert_eq!(rows[0]["subject"], gone2.as_str(), "{v}");
    assert_eq!(rows[0]["detail"], "pruned", "{v}");
}

/// A retained git id answers the same from any directory: an unrelated
/// checkout as the current directory never enters its resolution.
/// §FS-trace.10 item 1 §FS-trace.8 item 2 §FS-restore.1
#[test]
fn a_retained_git_id_ignores_an_unrelated_checkout_as_the_cwd() {
    let fx = fixture("cwd");
    let other = fx.env.dir.join("other");
    fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q"]);
    let short = &REV[..21];
    let outside = fx
        .env
        .histor(&["trace", "--scope", "demo", REV, "--format", "json"]);
    assert_eq!(
        outside.code,
        0,
        "{}",
        String::from_utf8_lossy(&outside.stderr)
    );
    for sel in [REV, short] {
        let inside = fx.env.histor_in(
            &other,
            &["trace", "--scope", "demo", sel, "--format", "json"],
            &[],
            b"",
        );
        assert_eq!(
            inside.code,
            0,
            "{sel}: {}",
            String::from_utf8_lossy(&inside.stderr)
        );
        assert_eq!(inside.stdout, outside.stdout, "{sel}");
    }
    // REV is only related, never held, so its export is partial. §FS-restore.5
    let r = fx.env.histor_in(
        &other,
        &[
            "restore",
            "--scope",
            "demo",
            REV,
            "--to",
            "../out",
            "--allow-partial",
        ],
        &[],
        b"",
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert!(fx.env.dir.join("out/manifest.json").is_file());
}

/// A line query through an enrolled checkout answers the same bytes from the
/// vault, from its scope image and after the scope file's paths change: the
/// checkout never names `query.repository`.
/// §FS-trace.10 item 3 §FS-trace.8 item 2 §FS-trace.1 §FS-restore.6
#[test]
fn a_line_query_answers_alike_whatever_the_scope_file_says() {
    let env = Env::new("line-repo");
    let repo = env.dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("f"), "a\nb\n").unwrap();
    git(&repo, &["add", "f"]);
    git(&repo, &["commit", "-qm", "synthetic"]);
    let dir = repo.to_str().unwrap();
    let r = env.histor(&["init", "demo", "--repo", dir]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let line = |store: &[&str]| {
        let mut args = vec!["trace"];
        args.extend_from_slice(store);
        args.extend_from_slice(&["--repo", dir, "--line", "f:2", "--format", "json"]);
        let r = env.histor(&args);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.stdout
    };
    let first = line(&["--scope", "demo"]);
    let v: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(v["query"]["repository"], Value::Null, "{v}");

    let r = env.histor(&[
        "restore",
        "--scope",
        "demo",
        "--scope-image",
        "--to",
        "image",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let image = env.dir.join("image");
    assert_eq!(
        line(&["--store", image.to_str().unwrap()]),
        first,
        "scope image"
    );

    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(dir), "{text}");
    fs::write(&file, text.replace(dir, "/nonexistent")).unwrap();
    assert_eq!(line(&["--scope", "demo"]), first, "scope file edit");
}

/// Every path under `dir`, relative and sorted.
fn listing(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            out.push(p.strip_prefix(dir).unwrap().to_path_buf());
            if p.is_dir() {
                todo.push(p);
            }
        }
    }
    out.sort();
    out
}

/// A line query by logical repository id at a held revision blames the
/// held bundle in a scratch repository under the vault's `tmp/`, reaches what
/// the checkout reaches, and leaves nothing behind. §FS-trace.10 item 3
/// §FS-identifiers.5 item 3 §DF-held-blame
#[test]
fn a_line_query_by_repository_id_blames_the_held_revision() {
    use crate::fixture::{commit, has_git, repo};
    if !has_git() {
        return;
    }
    let env = Env::new("line-held");
    let app = repo(&env.dir.join("app"), "sha1");
    let c2 = commit(&app, "a.txt", "one\ntwo\n", "second");
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let dir = app.to_str().unwrap();
    let r = env.histor(&["keep", "--scope", "demo", "--repo", dir, &c2]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rev = format!("git:sha1:{c2}");
    let line = |repo: &str| -> Value {
        let args = ["--json", "trace", "--scope", "demo", "--repo", repo];
        let r = env.histor(&[&args[..], &["--rev", &rev, "line:a.txt:2"]].concat());
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.json()
    };
    let vault = env.vault("demo");
    let before = listing(&vault);
    let mut held = line(&id);
    assert_eq!(listing(&vault), before, "the scratch repository is removed");
    assert_eq!(held["query"]["repository"], id.as_str());
    assert_eq!(held["query"]["revision"], rev.as_str());
    let codes: Vec<&Value> = held["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| &g["code"])
        .collect();
    assert!(!codes.contains(&&json!("unsupported")), "{held}");
    assert!(
        held["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["id"] == rev.as_str()),
        "{held}"
    );
    held["query"]["repository"] = Value::Null;
    assert_eq!(
        held,
        line(dir),
        "the held bytes answer as the checkout does"
    );
}

/// Outside a checkout a line query names its repository: with no `--repo`,
/// or a logical one without `--rev`, it is refused with the form that works,
/// never answered as an unblamed revision of no repository.
/// §FS-identifiers.5 item 3 §FS-trace.10 item 3 §DF-line-needs-repository
#[test]
fn a_line_query_outside_a_checkout_names_its_repository() {
    use crate::fixture::{commit, has_git, repo};
    if !has_git() {
        return;
    }
    let env = Env::new("line-no-repo");
    let app = repo(&env.dir.join("app"), "sha1");
    let c2 = commit(&app, "a.txt", "one\ntwo\n", "second");
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let dir = app.to_str().unwrap();
    let r = env.histor(&["keep", "--scope", "demo", "--repo", dir, &c2]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rev = format!("git:sha1:{c2}");
    let ceiling = env.dir.to_str().unwrap();
    let detail =
        "a line query without a readable checkout needs --repo <REPO-ID|alias> --rev <git-id>";
    for extra in [vec![], vec!["--rev", &rev], vec!["--repo", &id]] {
        let args = ["--json", "trace", "--scope", "demo", "line:a.txt:2"];
        let r = env.histor_with(
            &[&args[..], &extra].concat(),
            &[("GIT_CEILING_DIRECTORIES", ceiling)],
        );
        let e = r.error();
        assert_eq!(
            (r.code, e["code"].clone(), e["detail"].clone()),
            (2, json!("usage"), json!(detail)),
            "{extra:?}"
        );
    }
}

/// A commit a held bundle carries is held: its own trailer joins it to its
/// work, a carried commit without one answers `partial` with `work_unknown`
/// and the bundle, a line it last changed reaches what it reaches, restore
/// exports the bundle, and carriage never spreads to a later bundle.
/// §FS-revisions.4 item 5 §FS-revisions.8 item 4 §FS-trace.9 item 2
/// §FS-trace.2 item 2 §FS-restore.1 item 3 §DF-bundle-carries
#[test]
fn a_commit_a_held_bundle_carries_is_held() {
    use crate::fixture::{commit, git};
    if !has_git() {
        return;
    }
    let env = Env::new("carried");
    let app = repo(&env.dir.join("app"), "sha1");
    let first = git(&app, &["rev-parse", "HEAD"]);
    let w = format!("histor:v1:{}", "c".repeat(32));
    let w2 = format!("histor:v1:{}", "d".repeat(32));
    let a = commit(
        &app,
        "a.txt",
        "one\ntwo\n",
        &format!("A\n\nHistor-Work: {w}"),
    );
    let b = commit(
        &app,
        "a.txt",
        "one\ntwo\n3\n",
        &format!("B\n\nHistor-Work: {w}"),
    );
    env.scope("demo", &[], &[&app], &[]);
    let dir = app.to_str().unwrap();
    let r = env.histor(&["keep", "--scope", "demo", "--repo", dir, &b, "--work", &w]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let ask = |args: &[&str]| -> Value {
        let r = env.histor(&[&["--json", "trace", "--scope", "demo"][..], args].concat());
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.json()
    };
    let has = |v: &Value, key: &str, field: &str, want: &str| {
        v[key].as_array().unwrap().iter().any(|n| n[field] == want)
    };
    let (sa, sb, sf) = (
        format!("git:sha1:{a}"),
        format!("git:sha1:{b}"),
        format!("git:sha1:{first}"),
    );

    let t = ask(&[&sa]);
    assert_eq!(t["status"], "partial", "{t}");
    assert!(has(&t, "nodes", "id", &w), "{t}");
    assert!(!has(&t, "gaps", "code", "cause_unknown"), "{t}");
    assert!(has(&t, "artifacts", "kind", "bundle"), "{t}");

    let t = ask(&[&sf]);
    assert_eq!(t["status"], "partial", "{t}");
    assert!(has(&t, "gaps", "code", "work_unknown"), "{t}");
    assert!(!has(&t, "nodes", "id", &w), "{t}");
    assert_eq!(t["artifacts"].as_array().unwrap().len(), 1, "{t}");

    let rev = ["--repo", dir, "--rev", &sb];
    let t = ask(&[&rev[..], &["line:a.txt:2"]].concat());
    assert_eq!(t["status"], "partial", "{t}");
    assert!(has(&t, "nodes", "id", &w), "{t}");

    let out = env.histor(&["restore", "--scope", "demo", &sa, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
    let key = env.repo_id("demo").replace(':', "-");
    assert!(env.dir.join(format!("out/bundles/{key}")).is_dir());

    let c = commit(&app, "a.txt", "one\ntwo\n3\n4\n", "C");
    let r = env.histor(&["keep", "--scope", "demo", "--repo", dir, &c, "--work", &w2]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let t = ask(&[&w]);
    assert!(has(&t, "nodes", "id", &sa), "{t}");
    assert_eq!(t["artifacts"].as_array().unwrap().len(), 1, "{t}");
    assert!(!has(&t, "nodes", "id", &w2), "{t}");
}

/// Equivalent spellings resolve to one full-id query and so to the same bytes:
/// an encoded `/` in a line path is the path separator, and an alias in
/// `--repo` is the logical id it names; an alias the scope file does not
/// declare is exit 2. §FS-trace.8 item 1 §FS-identifiers.2 item 2
/// §FS-identifiers.5 item 1 §FS-trace.10 item 3
#[test]
fn equivalent_spellings_answer_the_same_bytes() {
    use crate::fixture::{commit, has_git, repo};
    if !has_git() {
        return;
    }
    let env = Env::new("line-spellings");
    let app = repo(&env.dir.join("app"), "sha1");
    fs::create_dir_all(app.join("d")).unwrap();
    let c2 = commit(&app, "d/f.txt", "one\ntwo\n", "second");
    let alias = "forge.example/acme/app";
    let aliased = format!("aliases       = [\"{alias}\"]");
    env.scope("demo", &[], &[&app], &[("aliases       = []", &aliased)]);
    let id = env.repo_id("demo");
    let dir = app.to_str().unwrap();
    let r = env.histor(&["keep", "--scope", "demo", "--repo", dir, &c2]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rev = format!("git:sha1:{c2}");
    let trace = |repo: &str, line: &str| {
        let args = [
            "--json", "trace", "--scope", "demo", "--repo", repo, "--rev",
        ];
        env.histor(&[&args[..], &[&rev, line]].concat())
    };
    let ok = |repo: &str, line: &str| {
        let r = trace(repo, line);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stdout));
        r.out()
    };
    let first = ok(&id, "line:d/f.txt:2");
    let v: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(v["query"]["id"], "line:d/f.txt:2", "{v}");
    assert_eq!(v["query"]["repository"], id.as_str(), "{v}");
    assert_eq!(ok(&id, "line:d%2Ff.txt:2"), first, "encoded separator");
    assert_eq!(ok(alias, "line:d/f.txt:2"), first, "alias");
    let r = trace("forge.example/acme/other", "line:d/f.txt:2");
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (2, json!("selector_invalid"))
    );
}

/// A thin bundle materializes only with its prerequisites from
/// `--code-base`; without one the resolver is `unsupported`.
/// §FS-trace.10 item 3 §FS-revisions.5 §DF-held-blame
#[test]
fn a_thin_held_revision_blames_with_a_code_base() {
    use crate::fixture::{commit, git as fgit, has_git, repo};
    if !has_git() {
        return;
    }
    let env = Env::new("line-thin");
    let app = repo(&env.dir.join("app"), "sha1");
    fgit(&app, &["checkout", "-q", "-b", "feature"]);
    let f = commit(&app, "f.txt", "feature\n", "F");
    env.scope(
        "demo",
        &[],
        &[&app],
        &[
            ("bundle     = \"self-contained\"", "bundle     = \"thin\""),
            ("custodians = []", "custodians = [\"origin\"]"),
        ],
    );
    let id = env.repo_id("demo");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let text = format!(
        "{text}\n[custodians.origin]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\n"
    );
    fs::write(&file, text).unwrap();
    let dir = app.to_str().unwrap();
    let r = env.histor(&["keep", "--scope", "demo", "--repo", dir, &f]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rev = format!("git:sha1:{f}");
    let line = |extra: &[&str]| -> Value {
        let args = [
            "--json", "trace", "--scope", "demo", "--repo", &id, "--rev", &rev,
        ];
        let r = env.histor(&[&args[..], extra, &["line:f.txt:1"]].concat());
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.json()
    };
    let bare = line(&[]);
    let codes: Vec<&Value> = bare["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| &g["code"])
        .collect();
    assert!(codes.contains(&&json!("unsupported")), "{bare}");
    let based = line(&["--code-base", dir]);
    let codes: Vec<&Value> = based["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| &g["code"])
        .collect();
    assert!(!codes.contains(&&json!("unsupported")), "{based}");
    assert!(
        based["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["id"] == rev.as_str()),
        "{based}"
    );
}

/// A held revision is an answer even when its lines cannot be blamed: a line
/// query by logical repository id at a thin held `--rev`, with no
/// `--code-base`, seeds that revision, reaches its work and answers
/// `partial` with the resolver row `unsupported`, never `no_record`.
/// §FS-trace.2 item 2 §FS-trace.9 item 8 §FS-trace.10 item 3 §DF-held-blame
#[test]
fn an_unblamed_held_revision_still_answers() {
    use crate::fixture::{commit, git as fgit, has_git, repo};
    if !has_git() {
        return;
    }
    let env = Env::new("line-thin-unblamed");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope(
        "demo",
        &[],
        &[&app],
        &[
            ("bundle     = \"self-contained\"", "bundle     = \"thin\""),
            ("custodians = []", "custodians = [\"origin\"]"),
        ],
    );
    let id = env.repo_id("demo");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let text = format!(
        "{text}\n[custodians.origin]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\n"
    );
    fs::write(&file, text).unwrap();
    let w = env
        .histor_in(&app, &["begin", "--scope", "demo"], &[], b"")
        .out()
        .trim()
        .to_string();
    fgit(&app, &["checkout", "-q", "-b", "feature"]);
    let x = commit(&app, "f.txt", "feature\n", "X");
    let dir = app.to_str().unwrap();
    let r = env.histor(&["keep", "--scope", "demo", "--repo", dir, &x, "--work", &w]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rev = format!("git:sha1:{x}");
    let ask = ["--json", "trace", "--scope", "demo", "--repo", &id];
    let r = env.histor(&[&ask[..], &["--rev", &rev, "line:f.txt:1"]].concat());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "partial", "{v}");
    assert_eq!(v["query"]["revision"], rev.as_str(), "{v}");
    let codes: Vec<&Value> = v["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| &g["code"])
        .collect();
    assert!(codes.contains(&&json!("unsupported")), "{v}");
    assert!(!codes.contains(&&json!("cause_unknown")), "{v}");
    let ids: Vec<&Value> = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| &n["id"])
        .collect();
    assert!(ids.contains(&&json!(rev)), "{v}");
    assert!(ids.contains(&&json!(w)), "{v}");
}

/// `--repo DIR` may be any readable checkout, enrolled or not: a checkout the
/// scope does not enroll is blamed, never refused, and its revisions, which
/// nothing held matches, answer `no_record`, exit 0.
/// §FS-identifiers.5 item 1 §FS-trace.10 item 3 §FS-trace.2 item 2
/// §DF-any-checkout
#[test]
fn a_line_query_blames_a_checkout_the_scope_does_not_enroll() {
    use crate::fixture::{commit, git};
    if !has_git() {
        return;
    }
    let env = Env::new("line-unenrolled");
    let enrolled = repo(&env.dir.join("enrolled"), "sha1");
    let r = env.histor(&["init", "demo", "--repo", enrolled.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let other = env.dir.join("other");
    fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q", "-b", "main"]);
    let oid = commit(&other, "g", "x\n", "unrelated");
    let r = env.histor(&[
        "trace",
        "--scope",
        "demo",
        "--repo",
        other.to_str().unwrap(),
        "line:g:1",
        "--json",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "no_record", "{v}");
    assert_eq!(v["query"]["repository"], Value::Null, "{v}");
    assert_eq!(
        v["query"]["lines"]["blame"],
        json!([{"start": 1, "end": 1, "revision": format!("git:sha1:{oid}")}]),
        "{v}"
    );
}

/// A thin bundle's prerequisite that a self-contained bundle of the same
/// revision carries resolves from that bundle: restore needs no code base,
/// applies both bundles and reports no gap, and verify reports no dependency
/// on it. §FS-restore.5 §FS-restore.1 item 3 §FS-verify.2 item 3
/// §DF-bundle-carries
#[test]
fn a_prerequisite_another_held_bundle_carries_needs_no_code_base() {
    use crate::fixture::{commit, git as fgit, has_git, repo};
    if !has_git() {
        return;
    }
    let env = Env::new("restore-carried-base");
    let app = repo(&env.dir.join("app"), "sha1");
    let base = fgit(&app, &["rev-parse", "HEAD"]);
    fgit(&app, &["checkout", "-q", "-b", "feature"]);
    let f = commit(&app, "f.txt", "feature\n", "F");
    let thin = ("bundle     = \"self-contained\"", "bundle     = \"thin\"");
    env.scope(
        "demo",
        &[],
        &[&app],
        &[thin, ("custodians = []", "custodians = [\"origin\"]")],
    );
    let id = env.repo_id("demo");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let text = format!(
        "{text}\n[custodians.origin]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\n"
    );
    fs::write(&file, &text).unwrap();
    let dir = app.to_str().unwrap();
    let keep = |status: &str| {
        let r = env.histor(&["--json", "keep", "--scope", "demo", "--repo", dir, &f]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(r.json()["status"], status);
    };
    keep("held_dependent");
    fs::write(&file, text.replace(thin.1, thin.0)).unwrap();
    keep("held");

    let rev = format!("git:sha1:{f}");
    let r = env.histor(&["--json", "restore", "--scope", "demo", &rev, "--to", "out"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let out = env.dir.join("out");
    let manifest: Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["gaps"], json!([]), "{manifest}");
    let rows = manifest["repositories"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{manifest}");
    assert_eq!(
        rows[0]["bundles"].as_array().unwrap().len(),
        2,
        "{manifest}"
    );
    assert_eq!(rows[0]["materialized"], true, "{manifest}");
    let key = rows[0]["repo_key"].as_str().unwrap();
    let restored = out.join("repo").join(key);
    let tags = fgit(
        &restored,
        &["for-each-ref", "--format=%(refname)", "refs/bundles/"],
    );
    let tags: std::collections::BTreeSet<&str> =
        tags.lines().filter_map(|r| r.split('/').nth(2)).collect();
    assert_eq!(tags.len(), 2, "both bundles applied");
    fgit(
        &restored,
        &["cat-file", "-e", &format!("{base}^{{commit}}")],
    );
    fgit(&restored, &["cat-file", "-e", &format!("{f}^{{commit}}")]);

    // Verify reads the base as restore does: no external dependency, and a
    // code base that lacks it is not missing it. §FS-verify.2 item 3
    let r = env.histor(&["--json", "verify", "--scope", "demo"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["findings"], json!([]), "{}", r.json());
    let empty = env.dir.join("empty");
    fs::create_dir_all(&empty).unwrap();
    fgit(&empty, &["init", "-q"]);
    let cb = empty.to_str().unwrap();
    let r = env.histor(&["--json", "verify", "--scope", "demo", "--code-base", cb]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "ok", "{}", r.json());
}

/// §FS-witness.4: the verifier is pinned by absolute path, so the program
/// that runs is the file whose bytes matched the pin. A bare name is never
/// looked up in the working directory or `PATH`; it leaves the state
/// `unavailable`, and an unpinned program on `PATH` cannot authenticate.
#[test]
fn a_verifier_named_without_an_absolute_path_never_authenticates() {
    let fx = fixture("witness-path");
    let cp = checkpoint(&fx);
    let cp = cp.to_str().unwrap();
    let write = |p: &Path, exit: u8| {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        executable(p, &format!("#!/bin/sh\nexit {exit}\n"));
    };
    let pinned = fx.env.dir.join("vf");
    write(&pinned, 3);
    let other = fx.env.dir.join("other");
    write(&other.join("vf"), 0);
    let pin = sha256(&fs::read(&pinned).unwrap());
    let file = fx.env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap().replace(
        "[witness]\n",
        &format!("[witness]\nverifier = \"vf@sha256:{pin}\"\n"),
    );
    fs::write(&file, text).unwrap();
    let path = format!(
        "{}:{}",
        other.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let verify = |extra: &[&str]| {
        let mut a = vec![
            "verify",
            "--scope",
            "demo",
            "--format",
            "json",
            "--witness-file",
            cp,
        ];
        a.extend_from_slice(extra);
        fx.env.histor_with(&a, &[("PATH", &path)])
    };
    let r = verify(&[]);
    let w = r.json()["witness"].clone();
    assert_eq!(
        (r.code, w["state"].clone(), w["authenticated"].clone()),
        (0, json!("unavailable"), json!(false)),
        "{}",
        r.out()
    );
    let r = verify(&["--require-witness"]);
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (1, json!("witness_failed")),
        "{}",
        r.out()
    );
}

/// §FS-witness.4 §DF-verifier-not-run: a pinned verifier that cannot be
/// started never ran, so it neither rejected nor authenticated the
/// checkpoint: the state stays `unavailable`, with no
/// `witness_invalid_signature` finding.
#[test]
fn a_verifier_that_cannot_be_started_leaves_the_witness_unavailable() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture("witness-not-run");
    let cp = checkpoint(&fx);
    // Pinned, and exits 0 when run, but lacks the execute bit.
    verifier(&fx, "plain", 0, None);
    let p = fx.env.dir.join("plain");
    fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
    let r = fx.env.histor(&[
        "verify",
        "--scope",
        "demo",
        "--format",
        "json",
        "--witness-file",
        cp.to_str().unwrap(),
    ]);
    let doc = r.json();
    let w = &doc["witness"];
    assert_eq!(
        (r.code, w["state"].clone(), w["authenticated"].clone()),
        (0, json!("unavailable"), json!(false)),
        "{}",
        r.out()
    );
    let codes: Vec<_> = doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].clone())
        .collect();
    assert!(
        !codes.contains(&json!("witness_invalid_signature")),
        "{codes:?}"
    );
}

/// §FS-witness.4 §DF-verifier-not-run: a verifier that never ran costs only
/// authentication. A checkpoint naming another record at `HEAD`'s `seq` is
/// `conflict`, with its finding and exit 1, whether the pinned program lacks
/// the execute bit, is not an absolute path, or no longer matches its pin.
#[test]
fn a_verifier_that_never_ran_does_not_hide_a_conflict() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture("witness-not-run-conflict");
    let cp = checkpoint(&fx);
    let mut line: Value = serde_json::from_slice(&fs::read(&cp).unwrap()).unwrap();
    line["head"] = json!(format!("record:{}", "0".repeat(64)));
    fs::write(&cp, canonical(&line)).unwrap();
    let file = fx.env.scope_file("demo");
    let base = fs::read_to_string(&file).unwrap();
    let verify = || {
        let r = fx.env.histor(&[
            "verify",
            "--scope",
            "demo",
            "--format",
            "json",
            "--witness-file",
            cp.to_str().unwrap(),
        ]);
        let doc = r.json();
        let codes: Vec<_> = doc["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["code"].clone())
            .collect();
        let w = &doc["witness"];
        assert_eq!(
            (r.code, w["state"].clone(), w["authenticated"].clone()),
            (1, json!("conflict"), json!(false)),
            "{}",
            r.out()
        );
        assert!(codes.contains(&json!("witness_conflict")), "{codes:?}");
    };
    // Pinned, exits 0 when run, but lacks the execute bit.
    verifier(&fx, "plain", 0, None);
    fs::set_permissions(fx.env.dir.join("plain"), fs::Permissions::from_mode(0o644)).unwrap();
    verify();
    // Pinned to other bytes, as after an upgrade.
    fs::write(&file, &base).unwrap();
    verifier(&fx, "upgraded", 0, Some(&"0".repeat(64)));
    verify();
    // Not an absolute path.
    fs::write(&file, &base).unwrap();
    let pin = sha256(b"#!/bin/sh\nexit 0\n");
    let text = base.replace(
        "[witness]\n",
        &format!("[witness]\nverifier = \"vf@sha256:{pin}\"\n"),
    );
    fs::write(&file, text).unwrap();
    verify();
}
