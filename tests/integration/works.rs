//! Which works a keep may name and a pull request's answer grades.
//! Synthetic data only.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::common::*;
use crate::fixture::{commit, git, has_git, repo, rhei_root};

/// A well-formed work no record of any scope names, as a trailer copied from
/// another vault's commit carries one.
pub const UNRECORDED: &str = "histor:v1:0badc0de0badc0de0badc0de0badc0de";

/// §FS-keep.3 item 5 §DF-keep-work-is-recorded: `keep --work` of a well-formed
/// work no record names holds its target and records the work on first use,
/// as phase 1 always has, for targets and for a disposal alike, so a later
/// `begin --work` joins it; a malformed id stays `selector_invalid`.
#[test]
fn keep_records_a_work_on_first_use() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-first-use");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    env.scope("demo", &[], &[&app], &[]);
    let dir = app.to_str().unwrap();
    let c = commit(&app, "b.txt", "b\n", "A change");
    let target = format!("git:{c}");
    let keep = |work: &str| {
        env.histor(&[
            "--json", "keep", "--scope", "demo", &target, "--repo", dir, "--as", "produced",
            "--work", work,
        ])
    };
    let r = keep("histor:v1:0bad");
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (2, json!("selector_invalid"))
    );
    let begin = |w: &str| env.histor(&["begin", "--scope", "demo", "--repo", dir, "--work", w]);
    assert_eq!(begin(UNRECORDED).code, 2, "nothing recorded it yet");

    let r = keep(UNRECORDED);
    assert_eq!((r.code, r.json()["status"].clone()), (0, json!("held")));
    let record = read_record(&env.vault("demo"), &head(&env.vault("demo")));
    assert_eq!(record["work"], json!([UNRECORDED]), "{record}");
    let b = begin(UNRECORDED);
    assert_eq!(b.code, 0, "{}", String::from_utf8_lossy(&b.stderr));
    assert_eq!(b.out().trim(), UNRECORDED);

    let other = "histor:v1:0123456789abcdef0123456789abcdee";
    let wt = fs::canonicalize(&wt).unwrap();
    let args = ["keep", "--scope", "demo", "--dispose", wt.to_str().unwrap()];
    let d = env.histor(&[&args[..], &["--work", other]].concat());
    assert_eq!(d.code, 0, "{}", String::from_utf8_lossy(&d.stderr));
    let record = read_record(&env.vault("demo"), &head(&env.vault("demo")));
    assert_eq!(record["work"], json!([other]), "{record}");
}

/// Break 0 of the attribution attack. §FS-keep.3 item 5 §FS-trace.9 item 6
/// §DF-keep-work-is-recorded §DF-each-work-is-graded-on-its-own: a commit whose
/// trailer was copied from another vault's commit, kept under that foreign
/// work as a wiring that honours its trailer keeps it, records the work on
/// first use. The pull request it reaches answers for the phantom work, which
/// has no root, launch or session of its own, so the answer is `partial` with
/// that work's own gap, never `complete` behind the shipping work's rows.
#[test]
fn a_copied_trailers_work_kept_under_its_own_id_leaves_its_pull_request_partial() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-phantom");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(&plans.join("a"), "s-a", &env.dir.join("sessions/s-a.jsonl"));
    scope(
        &env,
        &app,
        &plans,
        r#"["workspace", "reviewed-code", "produced-code"]"#,
    );
    let (dir, rd) = (app.to_str().unwrap(), root.to_str().unwrap());
    let w = run(&env, &["begin", "--rhei", rd, "--repo", dir]);
    run(&env, &["keep", rd, "--work", &w]);
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let copied = signed(&app, "copied", UNRECORDED);
    let head = signed(&app, "own", &w);
    run(
        &env,
        &["keep", &copied, "--repo", dir, "--work", UNRECORDED],
    );
    let review = ["--as", "reviewed", "--review", "o/r/t/1", "--work", &w];
    run(
        &env,
        &[&["keep", &head, "--repo", dir][..], &review[..]].concat(),
    );
    let body = run(&env, &["trace", &w, "--format", "pr"]);
    keep_pr(&env, &w, &base, &head, &body);

    let (code, t) = gate(&env, PR);
    assert_eq!((code, t["status"].as_str()), (3, Some("partial")), "{t}");
    let mut want = vec![w.clone(), UNRECORDED.to_string()];
    want.sort();
    assert_eq!(works(&t), want, "{t}");
    let phantom = gaps(&t, UNRECORDED);
    assert_eq!(
        phantom,
        ["missing_required required source workspace is gap"],
        "{t}"
    );
    let all = t["gaps"].as_array().unwrap();
    assert_eq!(all.len(), phantom.len(), "only the phantom work's: {t}");
    let block = run(&env, &["trace", PR, "--format", "pr"]);
    assert!(
        block.contains(&format!("Histor-Work: {UNRECORDED}")),
        "{block}"
    );
    let (code, alone) = gate(&env, UNRECORDED);
    assert_eq!((code, gaps(&alone, UNRECORDED)), (3, phantom), "{alone}");
}

pub const PR: &str = "pr:forge.example/acme/app#5";

/// A scope over `app`, under the forge alias `forge.example/acme/app`, with
/// plan roots under `plans` and the given required sources.
pub fn scope(env: &Env, app: &Path, plans: &Path, require: &str) {
    env.scope(
        "demo",
        &[plans],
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
            true => format!("require = {require}\n"),
            false => format!("{l}\n"),
        })
        .collect();
    fs::write(&file, text).unwrap();
}

#[track_caller]
pub fn run(env: &Env, args: &[&str]) -> String {
    let r = env.histor(&[&["--scope", "demo"][..], args].concat());
    assert_eq!(
        r.code,
        0,
        "{args:?}: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    r.out().trim().to_string()
}

/// Commits `name` on the current branch with the trailer of work `w`.
pub fn signed(app: &Path, name: &str, w: &str) -> String {
    let c = commit(app, name, "x\n", &format!("{name}\n\nHistor-Work: {w}"));
    format!("git:{c}")
}

/// Keeps [`PR`] open at `head` over `base`, under `--work w`, its body `body`.
pub fn keep_pr(env: &Env, w: &str, base: &str, head: &str, body: &str) {
    let pr = json!({
        "state": "OPEN", "body": body, "baseRefName": "main", "baseRefOid": base,
        "headRefName": "f", "headRefOid": head.trim_start_matches("git:"),
    });
    let file = env.dir.join("pull.json");
    fs::write(&file, pr.to_string()).unwrap();
    run(
        env,
        &[
            "keep",
            PR,
            "--work",
            w,
            "--from-json",
            file.to_str().unwrap(),
        ],
    );
}

/// `trace PR --require-complete --json`: its exit code and answer.
pub fn gate(env: &Env, q: &str) -> (i32, Value) {
    let r = env.histor(&[
        "--json",
        "trace",
        "--scope",
        "demo",
        q,
        "--require-complete",
    ]);
    (r.code, r.json())
}

pub fn works(t: &Value) -> Vec<String> {
    let nodes = t["nodes"].as_array().unwrap().iter();
    let works = nodes.filter(|n| n["kind"] == "work");
    works
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect()
}

pub fn gaps(t: &Value, subject: &str) -> Vec<String> {
    let rows = t["gaps"].as_array().unwrap().iter();
    let mine = rows.filter(|g| g["subject"] == subject);
    mine.map(|g| {
        format!(
            "{} {}",
            g["code"].as_str().unwrap(),
            g["detail"].as_str().unwrap()
        )
    })
    .collect()
}

/// §FS-revisions.8 item 6 §FS-trace.9 item 6 §DF-pr-commits-are-part-of-it
/// §DF-each-work-is-graded-on-its-own: a sibling member's commit, under its own
/// work W_B, sits between two commits of the shipping work W_A. The pull
/// request is kept under W_A alone, with W_A's root, commits and reviewed head
/// held. Its answer names W_B, through the commit, and W_B's missing root is
/// a gap of W_B's own that W_A's root does not hide, so it is not complete;
/// once W_B's root is kept it is, through the head's review, with both works
/// in the block.
#[test]
fn a_pull_request_answers_for_the_work_of_each_of_its_commits() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-pr-commits");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = |n: &str| {
        let s = env.dir.join(format!("sessions/s-{n}.jsonl"));
        rhei_root(&plans.join(n), &format!("s-{n}"), &s)
    };
    let (ra, rb) = (root("a"), root("b"));
    scope(
        &env,
        &app,
        &plans,
        r#"["workspace", "reviewed-code", "produced-code"]"#,
    );
    let dir = app.to_str().unwrap();
    let begin = |r: &Path| {
        run(
            &env,
            &["begin", "--rhei", r.to_str().unwrap(), "--repo", dir],
        )
    };
    let (wa, wb) = (begin(&ra), begin(&rb));
    run(&env, &["keep", ra.to_str().unwrap(), "--work", &wa]);
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let (c1, c2, c3) = (
        signed(&app, "a1", &wa),
        signed(&app, "b1", &wb),
        signed(&app, "a2", &wa),
    );
    let produced = |c: &str, w: &str| run(&env, &["keep", c, "--repo", dir, "--work", w]);
    produced(&c1, &wa);
    produced(&c2, &wb);
    let review = ["--as", "reviewed", "--review", "o/r/t/1", "--work", &wa];
    run(
        &env,
        &[&["keep", &c3, "--repo", dir][..], &review[..]].concat(),
    );
    let body = run(&env, &["trace", &wa, "--format", "pr"]);
    keep_pr(&env, &wa, &base, &c3, &body);

    let (code, t) = gate(&env, PR);
    assert_eq!(code, 3, "{t}");
    let mut want = vec![wa.clone(), wb.clone()];
    want.sort();
    assert_eq!(works(&t), want, "{t}");
    let own = gaps(&t, &wb);
    assert_eq!(
        own,
        ["missing_required required source workspace is gap"],
        "{t}"
    );
    assert!(gaps(&t, &c2).is_empty(), "the head's review covers it: {t}");

    run(&env, &["keep", rb.to_str().unwrap(), "--work", &wb]);
    let (code, t) = gate(&env, PR);
    assert_eq!((code, t["status"].as_str()), (0, Some("complete")), "{t}");
    let block = run(&env, &["trace", PR, "--format", "pr"]);
    for w in [&wa, &wb] {
        assert!(block.contains(&format!("Histor-Work: {w}")), "{block}");
    }
}

/// A scope over a fresh `app` whose pull request [`PR`] is kept under a begun
/// work W, at a reviewed head of W above a commit whose trailer names
/// [`UNRECORDED`], held under W as the wiring holds it. Returns W.
pub fn unrecorded_trailer(env: &Env) -> String {
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    scope(env, &app, &plans, r#"["reviewed-code", "produced-code"]"#);
    let dir = app.to_str().unwrap();
    let w = run(env, &["begin", "--repo", dir]);
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let copied = signed(&app, "copied", UNRECORDED);
    let head = signed(&app, "own", &w);
    run(env, &["keep", &copied, "--repo", dir, "--work", &w]);
    let review = ["--as", "reviewed", "--review", "o/r/t/1", "--work", &w];
    run(
        env,
        &[&["keep", &head, "--repo", dir][..], &review[..]].concat(),
    );
    let body = run(env, &["trace", &w, "--format", "pr"]);
    keep_pr(env, &w, &base, &head, &body);
    w
}

/// §FS-trace.9 items 6-7 §DF-each-work-is-graded-on-its-own: a commit whose
/// trailer names a work this scope never bound, held under the shipping work
/// as the wiring holds it, puts that work into the pull request's answer with
/// a `work_unrecorded` gap, never a silent `complete`; traced alone, the work
/// has the same gap.
#[test]
fn a_commit_naming_an_unrecorded_work_leaves_its_pull_request_partial() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-unrecorded-trailer");
    unrecorded_trailer(&env);

    let (code, t) = gate(&env, PR);
    assert_eq!(code, 3, "{t}");
    let g = gaps(&t, UNRECORDED);
    assert_eq!(g.len(), 1, "{t}");
    assert!(g[0].starts_with("work_unrecorded "), "{t}");
    let (code, alone) = gate(&env, UNRECORDED);
    assert_eq!((code, gaps(&alone, UNRECORDED)), (3, g), "{alone}");
}
