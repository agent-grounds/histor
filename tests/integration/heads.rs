//! A pull request's head is a head of every work it is part of, whether or
//! not any keep bound it. Synthetic data only.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::common::*;
use crate::fixture::{commit, git, has_git, repo};

const PR: &str = "pr:forge.example/acme/app#3";

/// A scope over `app` that requires reviewed code, the forge alias
/// `forge.example/acme/app` naming it, and a work begun there.
fn setup(env: &Env, app: &Path) -> String {
    env.scope(
        "demo",
        &[],
        &[app],
        &[(
            "aliases       = []",
            "aliases       = [\"forge.example/acme/app\"]",
        )],
    );
    let file = env.scope_file("demo");
    let text: String = fs::read_to_string(&file)
        .unwrap()
        .lines()
        .map(|l| match l.starts_with("require ") {
            true => "require = [\"reviewed-code\", \"produced-code\"]\n".to_string(),
            false => format!("{l}\n"),
        })
        .collect();
    fs::write(&file, text).unwrap();
    let r = env.histor(&["begin", "--scope", "demo", "--repo", app.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.out());
    String::from_utf8(r.stdout).unwrap().trim().to_string()
}

#[track_caller]
fn keep(env: &Env, args: &[&str]) {
    let mut all = vec!["keep", "--scope", "demo"];
    all.extend_from_slice(args);
    let r = env.histor(&all);
    assert_eq!(
        r.code,
        0,
        "{args:?}: {}",
        String::from_utf8_lossy(&r.stderr)
    );
}

/// Observes the pull request as the forge reports it, its body the block of
/// work `w`.
fn observe(env: &Env, w: &str, state: &str, base: &str, head: &str, merge: Option<&str>) {
    let block = env.histor(&["trace", "--scope", "demo", w, "--format", "pr"]);
    assert_eq!(block.code, 0, "{}", block.out());
    let pr = json!({
        "state": state, "body": String::from_utf8(block.stdout).unwrap(),
        "baseRefName": "main", "baseRefOid": base, "headRefName": "f",
        "headRefOid": head, "mergeCommit": merge.map(|m| json!({"oid": m})),
    });
    let pull = env.dir.join("pull.json");
    fs::write(&pull, pr.to_string()).unwrap();
    keep(env, &[PR, "--from-json", pull.to_str().unwrap()]);
}

fn trace(env: &Env, q: &str) -> Value {
    env.histor(&["--json", "trace", "--scope", "demo", q])
        .json()
}

/// The subjects of the answer's `review_absent` gaps, sorted.
fn absent(t: &Value) -> Vec<String> {
    let mut v: Vec<String> = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["code"] == "review_absent")
        .map(|g| g["subject"].as_str().unwrap().to_string())
        .collect();
    v.sort();
    v
}

fn reason(t: &Value, subject: &str) -> Value {
    let rows = t["coverage"].as_array().unwrap().iter();
    let mut rows = rows.filter(|r| r["source"] == "reviewed-code" && r["subject"] == subject);
    rows.next().map(|r| r["reason"].clone()).unwrap_or_default()
}

/// §FS-trace.9 item 6 §DF-pr-head-is-a-head: a reviewed, held commit A is
/// followed by B, committed with no trailer and kept by nobody, as a
/// `--no-verify` commit is, and the pull request squash-merges at B. The
/// squash copy carries no trailer either, so nothing held named B, and the
/// work answered `complete`. B is now graded as the pull request's head:
/// `review_absent` for B and for the landed copy, then `complete` once B's
/// review is recorded.
#[test]
fn an_unbound_pull_request_head_is_a_gap_not_a_false_complete() {
    if !has_git() {
        return;
    }
    let env = Env::new("hd-squash");
    let app = repo(&env.dir.join("app"), "sha1");
    let w = setup(&env, &app);
    let dir = app.to_str().unwrap();
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let a = commit(&app, "f.txt", "f\n", &format!("A\n\nHistor-Work: {w}"));
    let ga = format!("git:{a}");
    keep(
        &env,
        &["--repo", dir, &ga, "--as", "produced", "--work", &w],
    );
    let review = ["--as", "reviewed", "--review", "o/r/t/1", "--work", &w];
    keep(&env, &[&["--repo", dir, &ga][..], &review].concat());
    let b = commit(&app, "g.txt", "g\n", "B, with no trailer");
    git(&app, &["checkout", "-q", "main"]);
    git(&app, &["merge", "-q", "--squash", "f"]);
    git(&app, &["commit", "-qm", "squash"]);
    let sq = git(&app, &["rev-parse", "HEAD"]);
    observe(&env, &w, "MERGED", &base, &b, Some(&sq));
    keep(&env, &["--all"]);

    let gb = format!("git:sha1:{b}");
    let t = trace(&env, &w);
    assert_eq!(t["status"], "partial", "{t}");
    assert_eq!(absent(&t), std::slice::from_ref(&gb), "{t}");
    assert_eq!(
        reason(&t, &gb),
        "no retained review of this pull request head"
    );
    assert_eq!(trace(&env, PR)["status"], "partial");

    // Holding the squash copy grades it through B too.
    keep(&env, &["--repo", dir, "main"]);
    let gsq = format!("git:sha1:{sq}");
    let mut want = vec![gb.clone(), gsq];
    want.sort();
    assert_eq!(absent(&trace(&env, &w)), want);

    let review = ["--as", "reviewed", "--review", "o/r/t/2", "--work", &w];
    keep(&env, &[&["--repo", dir, &gb][..], &review].concat());
    let t = trace(&env, &w);
    assert_eq!(t["status"], "complete", "{t}");
    assert!(absent(&t).is_empty(), "{t}");
}

/// §FS-trace.9 item 6 §DF-pr-head-is-a-head: the head the pull request's
/// newest observation names is the one graded. An open pull request at an
/// unbound head B is a gap; a keep that supersedes B with a reviewed C leaves
/// B out even before the forge is observed again; the forge's "Update
/// branch" then moves the head to an unbound D, which is a gap of its own.
#[test]
fn the_newest_unsuperseded_pull_request_head_is_graded() {
    if !has_git() {
        return;
    }
    let env = Env::new("hd-open");
    let app = repo(&env.dir.join("app"), "sha1");
    let w = setup(&env, &app);
    let dir = app.to_str().unwrap();
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let b = commit(&app, "f.txt", "f\n", "B, with no trailer");
    observe(&env, &w, "OPEN", &base, &b, None);
    let gb = format!("git:sha1:{b}");
    assert_eq!(absent(&trace(&env, &w)), std::slice::from_ref(&gb));

    git(
        &app,
        &[
            "commit",
            "-q",
            "--amend",
            "-m",
            &format!("C\n\nHistor-Work: {w}"),
        ],
    );
    let gc = format!("git:sha1:{}", git(&app, &["rev-parse", "HEAD"]));
    let sup = ["--as", "produced", "--supersedes", &gb, "--work", &w];
    keep(&env, &[&["--repo", dir, &gc][..], &sup].concat());
    let review = ["--as", "reviewed", "--review", "o/r/t/2", "--work", &w];
    keep(&env, &[&["--repo", dir, &gc][..], &review].concat());
    let t = trace(&env, &w);
    assert_eq!(t["status"], "complete", "{t}");

    git(&app, &["checkout", "-q", "main"]);
    let moved = commit(&app, "b.txt", "b\n", "main moves");
    git(&app, &["checkout", "-q", "f"]);
    git(&app, &["merge", "-q", "--no-edit", "main"]);
    let d = git(&app, &["rev-parse", "HEAD"]);
    observe(&env, &w, "OPEN", &moved, &d, None);
    let gd = format!("git:sha1:{d}");
    let t = trace(&env, &w);
    assert_eq!(t["status"], "partial", "{t}");
    assert_eq!(absent(&t), [gd], "{t}");
}

/// §FS-trace.9 item 6 §DF-pr-head-is-a-head: a supersession only retires a
/// pull request head the forge named before it. A keep declares B
/// superseded by a reviewed C, as a caller does before it force-pushes, but
/// the push never lands and the forge squash-merges at B: its newer
/// observation names B, so B is graded and `review_absent`, as it is after
/// B is kept as produced again, rather than a false `complete`.
#[test]
fn a_head_the_forge_names_after_its_supersession_is_graded() {
    if !has_git() {
        return;
    }
    let env = Env::new("hd-sup");
    let app = repo(&env.dir.join("app"), "sha1");
    let w = setup(&env, &app);
    let dir = app.to_str().unwrap();
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let a = commit(&app, "f.txt", "f\n", &format!("A\n\nHistor-Work: {w}"));
    let ga = format!("git:{a}");
    keep(
        &env,
        &["--repo", dir, &ga, "--as", "produced", "--work", &w],
    );
    let review = ["--as", "reviewed", "--review", "o/r/t/1", "--work", &w];
    keep(&env, &[&["--repo", dir, &ga][..], &review].concat());
    let b = commit(&app, "g.txt", "g\n", "B, with no trailer");
    git(&app, &["branch", "shipped"]);
    observe(&env, &w, "OPEN", &base, &b, None);
    let gb = format!("git:sha1:{b}");
    let msg = format!("C\n\nHistor-Work: {w}");
    git(&app, &["commit", "-q", "--amend", "-m", &msg]);
    let gc = format!("git:sha1:{}", git(&app, &["rev-parse", "HEAD"]));
    let sup = ["--as", "produced", "--supersedes", &gb, "--work", &w];
    keep(&env, &[&["--repo", dir, &gc][..], &sup].concat());
    let review = ["--as", "reviewed", "--review", "o/r/t/2", "--work", &w];
    keep(&env, &[&["--repo", dir, &gc][..], &review].concat());
    assert_eq!(trace(&env, &w)["status"], "complete");

    git(&app, &["checkout", "-q", "main"]);
    git(&app, &["merge", "-q", "--squash", "shipped"]);
    git(&app, &["commit", "-qm", "squash"]);
    let sq = git(&app, &["rev-parse", "HEAD"]);
    observe(&env, &w, "MERGED", &base, &b, Some(&sq));
    let t = trace(&env, &w);
    assert_eq!(t["status"], "partial", "{t}");
    assert_eq!(absent(&t), std::slice::from_ref(&gb), "{t}");

    keep(
        &env,
        &["--repo", dir, &gb, "--as", "produced", "--work", &w],
    );
    keep(&env, &["--all"]);
    for q in [w.as_str(), PR] {
        let t = trace(&env, q);
        assert_eq!(t["status"], "partial", "{q}: {t}");
        assert_eq!(absent(&t), std::slice::from_ref(&gb), "{q}: {t}");
    }
    let r = env.histor(&["trace", "--scope", "demo", PR, "--require-complete"]);
    assert_eq!(r.code, 3, "{}", r.out());
}
