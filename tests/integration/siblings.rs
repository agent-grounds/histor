//! A work's policy grades its own subjects; a sibling work's are graded under
//! the sibling's policy alone. Synthetic data only.

use std::fs;

use crate::common::*;
use crate::fixture::{commit, git, has_git, repo};
use crate::works::{gaps, gate, keep_pr, run, scope, works, PR};

/// Two works a keep records on first use, the first in sort order.
const W1: &str = "histor:v1:00000000000000000000000000000001";
const W2: &str = "histor:v1:ffffffffffffffffffffffffffffff02";

/// §FS-trace.9 item 6 §DF-each-work-is-graded-on-its-own: a pull request of
/// W2 carries a commit of W1, kept while the policy required review. W2's
/// commits are kept after the scope dropped `reviewed-code`, so W2's policy
/// never asks for a review of its head. The answer names both works; W1's
/// unreviewed commit is W1's gap, under W1's policy, and W2's head is graded
/// under W2's policy alone, so W1's policy never adds a review gap to it.
#[test]
fn a_siblings_policy_never_grades_a_works_head() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-siblings");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    scope(&env, &app, &plans, r#"["reviewed-code", "produced-code"]"#);
    let dir = app.to_str().unwrap();
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let (c1, c2) = (
        commit(&app, "one", "1\n", "One"),
        commit(&app, "two", "2\n", "Two"),
    );
    let held = run(&env, &["--json", "keep", &c1, "--repo", dir, "--work", W1]);
    let p1 = serde_json::from_str::<serde_json::Value>(&held).unwrap()["record"].clone();
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let require = r#"require = ["reviewed-code", "produced-code"]"#;
    assert!(text.contains(require), "{text}");
    fs::write(
        &file,
        text.replace(require, r#"require = ["produced-code"]"#),
    )
    .unwrap();
    run(&env, &["keep", &c2, "--repo", dir, "--work", W2]);
    keep_pr(&env, W2, &base, &c2, "");
    let (c1, c2) = (format!("git:sha1:{c1}"), format!("git:sha1:{c2}"));

    let (code, t) = gate(&env, PR);
    assert_eq!(code, 3, "{t}");
    assert_eq!(works(&t), [W1, W2], "{t}");
    assert_eq!(gaps(&t, &c2), Vec::<String>::new(), "{t}");
    let review = "review_absent required source reviewed-code is gap";
    assert_eq!(gaps(&t, &c1), [review], "{t}");
    let cited = t["gaps"].as_array().unwrap().iter();
    let mut cited = cited.filter(|g| g["subject"] == c1.as_str());
    assert_eq!(cited.next().unwrap()["evidence"]["record"], p1, "{t}");
}
