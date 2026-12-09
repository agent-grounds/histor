//! A session no rhei accounting names, kept for the work a commit's ledger
//! says it is part of: held as any session, graded as any session, and
//! answering for the work and its pull request with the models that served
//! it, as `unrecorded`. Every byte is made up here. §FS-keep.2 item 2
//! §FS-sources.3 §FS-sources.8 item 5 §DF-unrecorded-session-is-kept-for-its-work

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::common::Env;
use crate::fixture::{commit, git, has_git, repo};
use crate::unkept::{gaps, transcripts};

const ID: &str = "5d1e8c2a-7b3f-4a6e-9c0d-1e2f3a4b5c6d";
const SEL: &str = "session:local/claude-code/5d1e8c2a-7b3f-4a6e-9c0d-1e2f3a4b5c6d";
const OPUS: &str = "claude-opus-5-5";
const HAIKU: &str = "claude-haiku-4-5";

fn line(kind: &str, model: Option<&str>) -> String {
    let mut v = json!({"type": kind, "sessionId": ID});
    if let Some(m) = model {
        v["message"] = json!({"model": m});
    }
    format!("{v}\n")
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A scope over an empty plan root and a checkout under a forge alias, whose
/// policy requires only `accounting-transcripts` and adds the model lines to
/// the PR block; the work begun in the checkout, and the session's
/// transcript, served by [`OPUS`], with a subagent served by [`HAIKU`].
fn setup(env: &Env) -> (std::path::PathBuf, String) {
    let app = repo(&env.dir.join("app"), "sha1");
    let edits = [
        (
            "aliases       = []",
            "aliases       = [\"forge.example/acme/app\"]",
        ),
        ("pr_models      = false", "pr_models      = true"),
    ];
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &edits);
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
    let r = env.histor(&["begin", "--scope", "demo", "--repo", app.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.out());
    let work = r.out().trim().to_string();
    let dir = env.dir.join("home/.claude1/projects/-srv-elsewhere");
    let own = format!("{}{}", line("user", None), line("assistant", Some(OPUS)));
    write(&dir.join(format!("{ID}.jsonl")), &own);
    let sub = line("assistant", Some(HAIKU));
    write(&dir.join(format!("{ID}/subagents/agent-a1.jsonl")), &sub);
    (app, work)
}

fn rows(t: &Value) -> Vec<String> {
    let rows = t["models"].as_array().unwrap();
    let f = |m: &Value, k: &str| m[k].as_str().unwrap_or("null").to_string();
    let mut v: Vec<String> = rows
        .iter()
        .map(|m| {
            let keys = [
                "subject",
                "role",
                "model",
                "harness",
                "source_unit",
                "invocations",
            ];
            let mut s: Vec<String> = keys.iter().map(|k| f(m, k)).collect();
            s.push(f(m, "unknown_count"));
            s.join(" ")
        })
        .collect();
    v.sort();
    v
}

/// §FS-keep.2 item 2 §FS-sources.3 §FS-sources.8 item 5
/// §DF-unrecorded-session-is-kept-for-its-work: a session no accounting names
/// is refused alone and kept with `--work W`; W's answer grades it `present`,
/// is `complete`, and names a row per model that served it, `unrecorded`,
/// each of unknown cost; a pull request kept part of W carries them in its
/// block.
#[test]
fn a_session_kept_for_its_work_answers_for_it_as_unrecorded() {
    if !has_git() {
        return;
    }
    let env = Env::new("unrecorded-kept");
    let (app, work) = setup(&env);
    let alone = env.histor(&["--json", "keep", "--scope", "demo", SEL]);
    assert_eq!(alone.code, 1, "{}", alone.out());
    assert_eq!(alone.error()["code"], "custody_refused");
    let r = env.histor(&["--json", "keep", "--scope", "demo", SEL, "--work", &work]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let args = [
        "--json",
        "trace",
        "--scope",
        "demo",
        &work,
        "--require-complete",
    ];
    let t = env.histor(&args);
    let t = (t.code, t.json());
    assert_eq!(t.0, 0, "{}", t.1);
    assert_eq!(gaps(&t.1), []);
    assert_eq!(transcripts(&t.1, SEL)["state"], "present");
    let want = [
        format!("{SEL} unrecorded {HAIKU} claude-code transcript 1 1"),
        format!("{SEL} unrecorded {OPUS} claude-code transcript 1 1"),
    ];
    assert_eq!(rows(&t.1), want);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let head = commit(&app, "f.txt", "f\n", "F");
    let pr = json!({"state": "OPEN", "body": "", "baseRefName": "main",
                    "headRefName": "f", "headRefOid": head});
    let file = env.dir.join("pull.json");
    fs::write(&file, pr.to_string()).unwrap();
    let keep = [
        "keep",
        "--scope",
        "demo",
        "pr:forge.example/acme/app#4",
        "--work",
        &work,
    ];
    let r = env.histor(&[&keep[..], &["--from-json", file.to_str().unwrap()]].concat());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let block = env.histor(&[
        "trace",
        "--scope",
        "demo",
        "pr:forge.example/acme/app#4",
        "--format",
        "pr",
    ]);
    let block = block.out();
    for m in [HAIKU, OPUS] {
        let line = format!("Histor-Model: unrecorded {m} claude-code 1 transcript\n");
        assert!(block.contains(&line), "{block}");
    }
}

/// §FS-sources.3 §DF-unrecorded-session-is-kept-for-its-work: a session of
/// an origin the scope does not declare is refused even with `--work`.
#[test]
fn a_session_of_an_undeclared_origin_is_refused_for_a_work_too() {
    if !has_git() {
        return;
    }
    let env = Env::new("unrecorded-origin");
    let (_, work) = setup(&env);
    let other = SEL.replace("session:local/", "session:elsewhere/");
    let r = env.histor(&["--json", "keep", "--scope", "demo", &other, "--work", &work]);
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "custody_refused");
}
