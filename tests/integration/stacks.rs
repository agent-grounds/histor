//! Which pull requests a commit's or a work's answer enters: a pull request
//! reaches its commits and the works its block names, never the reverse.
//! Synthetic data only.

use std::path::Path;

use serde_json::Value;

use crate::claims::observe;
use crate::common::*;
use crate::fixture::{git, has_git, repo};
use crate::works::{gaps, gate, run, scope, signed, works};

/// Commits `name` under work `w` and keeps it reviewed under `review`.
fn reviewed(env: &Env, app: &Path, name: &str, w: &str, review: &str) -> String {
    let head = signed(app, name, w);
    let dir = app.to_str().unwrap();
    let as_reviewed = ["--as", "reviewed", "--review", review, "--work", w];
    run(
        env,
        &[&["keep", &head, "--repo", dir][..], &as_reviewed[..]].concat(),
    );
    head
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// §FS-trace.9 item 1 §FS-revisions.8 item 6 §DF-pr-commit-is-entered-from-the-pr:
/// pull request #2 is stacked on #1, its branch grown from #1's and both
/// based on main, so #1's head A1 is a commit of #2 too. Each is kept under
/// its own work. #1 and a query of A1 answer for W_A alone, complete, while
/// #2 answers for both works it carries.
#[test]
fn stacked_pull_requests_sharing_a_commit_keep_their_own_works() {
    if !has_git() {
        return;
    }
    let env = Env::new("stacks-shared");
    let app = repo(&env.dir.join("app"), "sha1");
    scope(&env, &app, &env.dir.join("plans"), r#"["reviewed-code"]"#);
    let dir = app.to_str().unwrap();
    let (wa, wb) = (
        run(&env, &["begin", "--repo", dir]),
        run(&env, &["begin", "--repo", dir]),
    );
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "a"]);
    let a1 = reviewed(&env, &app, "a1", &wa, "o/r/t/1");
    git(&app, &["checkout", "-q", "-b", "b"]);
    let b1 = reviewed(&env, &app, "b1", &wb, "o/r/t/2");
    let (p1, p2) = ("pr:forge.example/acme/app#1", "pr:forge.example/acme/app#2");
    assert_eq!(observe(&env, p1, &wa, [&base, &a1], ""), "held");
    assert_eq!(observe(&env, p2, &wb, [&base, &b1], ""), "held");

    for q in [p1, &a1] {
        let (code, t) = gate(&env, q);
        assert_eq!((code, works(&t)), (0, vec![wa.clone()]), "{q}: {t}");
    }
    let (code, t) = gate(&env, p2);
    assert_eq!((code, works(&t)), (0, sorted(vec![wa, wb])), "{t}");
}

/// §FS-trace.9 item 1 §DF-pr-commit-is-entered-from-the-pr: pull request #5
/// carries W_B's commit between two of W_A's and is kept under W_A. Its
/// answer names both works, while a query of either commit below its head
/// names that commit's own work alone.
#[test]
fn a_commit_query_names_its_own_work_not_its_pull_requests() {
    if !has_git() {
        return;
    }
    let env = Env::new("stacks-commit-query");
    let app = repo(&env.dir.join("app"), "sha1");
    scope(&env, &app, &env.dir.join("plans"), r#"["reviewed-code"]"#);
    let dir = app.to_str().unwrap();
    let (wa, wb) = (
        run(&env, &["begin", "--repo", dir]),
        run(&env, &["begin", "--repo", dir]),
    );
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let (a1, cb) = (signed(&app, "a1", &wa), signed(&app, "b1", &wb));
    run(&env, &["keep", &a1, "--repo", dir, "--work", &wa]);
    run(&env, &["keep", &cb, "--repo", dir, "--work", &wb]);
    let a2 = reviewed(&env, &app, "a2", &wa, "o/r/t/1");
    let pr = "pr:forge.example/acme/app#5";
    assert_eq!(observe(&env, pr, &wa, [&base, &a2], ""), "held");

    let (_, t) = gate(&env, pr);
    assert_eq!(works(&t), sorted(vec![wa.clone(), wb.clone()]), "{t}");
    for (q, w) in [(&a1, &wa), (&cb, &wb)] {
        let (_, t) = gate(&env, q);
        assert_eq!(works(&t), vec![w.clone()], "{q}: {t}");
    }
}

/// A query's gate exit, status, node ids, gaps and PR block.
fn seen(env: &Env, q: &str) -> (i32, Value, Vec<String>, Value, String) {
    let (code, t) = gate(env, q);
    let nodes = t["nodes"].as_array().unwrap().iter();
    let ids = nodes.map(|n| n["id"].as_str().unwrap().to_string());
    let block = run(env, &["trace", q, "--format", "pr"]);
    (
        code,
        t["status"].clone(),
        sorted(ids.collect()),
        t["gaps"].clone(),
        block,
    )
}

/// §FS-trace.9 item 1 §FS-revisions.8 item 5 §DF-a-block-join-is-entered-from-the-pr:
/// #2 is stacked on #1 as above, with W_B's commit B1 not yet reviewed. #2 is
/// kept again with its own `--format pr` block spliced into its body, as the
/// wiring's final keeps it, and that block names W_A, which A1 ties to #2.
/// #2 still answers for both works, but #1's answer and block, and W_A's, are
/// what they were: neither #2, B1 nor W_B enters them, so B1's missing review
/// never holds #1.
#[test]
fn a_stacked_pull_requests_block_never_enters_the_one_below() {
    if !has_git() {
        return;
    }
    let env = Env::new("stacks-block");
    let app = repo(&env.dir.join("app"), "sha1");
    scope(&env, &app, &env.dir.join("plans"), r#"["reviewed-code"]"#);
    let dir = app.to_str().unwrap();
    let (wa, wb) = (
        run(&env, &["begin", "--repo", dir]),
        run(&env, &["begin", "--repo", dir]),
    );
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "a"]);
    let a1 = reviewed(&env, &app, "a1", &wa, "o/r/t/1");
    git(&app, &["checkout", "-q", "-b", "b"]);
    let b1 = signed(&app, "b1", &wb);
    run(&env, &["keep", &b1, "--repo", dir, "--work", &wb]);
    let (p1, p2) = ("pr:forge.example/acme/app#1", "pr:forge.example/acme/app#2");
    assert_eq!(observe(&env, p1, &wa, [&base, &a1], ""), "held");
    assert_eq!(observe(&env, p2, &wb, [&base, &b1], ""), "held");
    let before = [seen(&env, p1), seen(&env, &wa)];
    assert_eq!(before[0].0, 0, "{:?}", before[0]);

    let block = run(&env, &["trace", p2, "--format", "pr"]);
    assert!(block.contains(&format!("Histor-Work: {wa}")), "{block}");
    let body = format!("Stacked on #1\n\n{block}\n");
    assert_eq!(observe(&env, p2, &wb, [&base, &b1], &body), "held");

    assert_eq!([seen(&env, p1), seen(&env, &wa)], before);
    let (code, t) = gate(&env, p2);
    assert_eq!(code, 3, "B1 is unreviewed: {t}");
    assert_eq!(works(&t), sorted(vec![wa, wb]), "{t}");
    assert!(gaps(&t, p2).is_empty(), "A1 ties W_A to #2: {t}");
}
