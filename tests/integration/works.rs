//! Which works a keep may name. Synthetic data only.

use crate::common::*;
use crate::fixture::{commit, git, has_git, repo};

/// A well-formed work no record of any scope names, as a trailer copied from
/// another vault's commit carries one.
const UNRECORDED: &str = "histor:v1:0badc0de0badc0de0badc0de0badc0de";

/// §FS-keep.3 item 5 §DF-keep-work-is-recorded: `keep --work` of a work no
/// record names refuses `work_unrecorded`, exit 2, and appends nothing, for
/// targets and for a disposal alike; a begun work is kept, and a malformed id
/// stays `selector_invalid`.
#[test]
fn keep_refuses_a_work_the_scope_never_recorded() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-unrecorded");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    env.scope("demo", &[], &[&app], &[]);
    let dir = app.to_str().unwrap();
    let c = commit(
        &app,
        "b.txt",
        "b\n",
        &format!("Copy a change\n\nHistor-Work: {UNRECORDED}"),
    );
    let target = format!("git:{c}");
    let vault = env.vault("demo");
    let before = head(&vault);
    let keep = |work: &str| {
        env.histor(&[
            "--json", "keep", "--scope", "demo", &target, "--repo", dir, "--as", "produced",
            "--work", work,
        ])
    };
    let refused = |r: &Run| (r.code, r.error()["code"].clone());

    let r = keep(UNRECORDED);
    assert_eq!(refused(&r), (2, "work_unrecorded".into()), "{}", r.out());
    let detail = r.error()["detail"].as_str().unwrap().to_string();
    assert!(detail.contains("recorded no such work"), "{detail}");
    let wt = std::fs::canonicalize(&wt).unwrap();
    let args = ["keep", "--scope", "demo", "--dispose", wt.to_str().unwrap()];
    let d = env.histor(&[&args[..], &["--work", UNRECORDED]].concat());
    assert_eq!(refused(&d), (2, "work_unrecorded".into()));
    assert_eq!(head(&vault), before, "a refused keep appends nothing");
    assert_eq!(
        refused(&keep("histor:v1:0bad")),
        (2, "selector_invalid".into())
    );

    let b = env.histor(&["begin", "--scope", "demo", "--repo", dir]);
    assert_eq!(b.code, 0, "{}", String::from_utf8_lossy(&b.stderr));
    let begun = b.out().trim().to_string();
    let r = keep(&begun);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "held");
}
