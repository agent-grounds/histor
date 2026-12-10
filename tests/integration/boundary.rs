//! What a scope's plan roots and a disposal's boundary hold, whatever the
//! names of the directories in them. §FS-workspace.1 §FS-workspace.2

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::common::{head, Env, Run};
use crate::fixture::{git, has_git, repo};

fn keep(env: &Env, args: &[&str]) -> Run {
    let mut a = vec!["--json", "keep"];
    a.extend_from_slice(args);
    env.histor(&a)
}

/// The sorted `rhei:` targets of a keep's result.
fn roots(r: &Run) -> Vec<String> {
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v: Value = r.json();
    let mut out: Vec<String> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["target"].as_str())
        .filter(|t| t.starts_with("rhei:"))
        .map(String::from)
        .collect();
    out.sort();
    out
}

fn plan(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("demo.rhei.md"), "# Plan\n").unwrap();
}

/// §FS-workspace.1 §FS-keep.7 item 1: the search enters a hidden directory
/// and one named `runtime`, `target` or `node_modules` like any other, so
/// `keep --all` and a disposal of their parent hold every root a keep by
/// path holds as a root of the scope.
#[test]
fn every_root_a_keep_by_path_holds_is_found_whatever_its_directory() {
    let env = Env::new("hidden-roots");
    let plans = env.dir.join("plans");
    let dirs = [
        ".agents/r1",
        "runtime/r2",
        "target/r3",
        "node_modules/r4",
        "r5",
    ];
    for d in dirs {
        plan(&plans.join("proj").join(d));
    }
    env.scope("demo", &[&plans], &[], &[]);
    let mut by_path: Vec<String> = dirs
        .iter()
        .flat_map(|d| roots(&keep(&env, &[plans.join("proj").join(d).to_str().unwrap()])))
        .collect();
    by_path.sort();
    assert_eq!(by_path.len(), dirs.len(), "{by_path:?}");
    assert_eq!(roots(&keep(&env, &["--all"])), by_path);
    let proj = plans.join("proj");
    assert_eq!(
        roots(&keep(&env, &["--dispose", proj.to_str().unwrap()])),
        by_path
    );
}

/// §FS-workspace.2 item 2 §FS-privacy.2 §DF-dispose-refuses-mixed-ownership:
/// a root another scope enrolls in a hidden directory of the boundary
/// refuses the disposal with `scope_forbidden`, as one in a visible
/// directory does, and nothing of it enters the disposing scope's vault.
#[test]
fn a_foreign_root_in_a_hidden_directory_refuses_the_disposal() {
    if !has_git() {
        return;
    }
    let env = Env::new("hidden-foreign-root");
    let app = repo(&env.dir.join("app"), "sha1");
    let root = app.join(".agents/r1");
    plan(&root);
    fs::write(root.join("notes.md"), "theirs\n").unwrap();
    env.scope("mine", &[], &[&app], &[]);
    env.scope("theirs", &[&app.join(".agents")], &[], &[]);
    let before = head(&env.vault("mine"));
    let r = keep(
        &env,
        &["--scope", "mine", "--dispose", app.to_str().unwrap()],
    );
    assert_eq!(r.code, 2, "{}", r.out());
    let e = r.error();
    assert_eq!(e["code"], "scope_forbidden", "{e}");
    let detail = e["detail"].as_str().unwrap();
    assert!(
        detail.contains(&format!("{} (theirs)", root.display())),
        "{detail}"
    );
    assert_eq!(head(&env.vault("mine")), before, "nothing appended");
}

/// §FS-workspace.2 item 2 §DF-dispose-refuses-nested-repositories: a nested
/// repository in a directory that also holds tracked files, which git never
/// lists as a repository, refuses the disposal with `ownership_unknown` as an
/// untracked one does, so its commits never go with a removal that answered
/// held for its files.
#[test]
fn dispose_refuses_a_nested_repository_in_a_tracked_directory() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-nested-tracked");
    let app = repo(&env.dir.join("app"), "sha1");
    let sub = app.join("sub");
    fs::create_dir(&sub).unwrap();
    crate::fixture::commit(&app, "sub/t.txt", "tracked\n", "tracked");
    git(&sub, &["init", "-q", "-b", "main"]);
    crate::fixture::commit(&sub, "n.txt", "only here\n", "nested");
    // Git lists the nested files as the worktree's, never the repository.
    let status = git(&app, &["status", "--porcelain", "--ignored"]);
    assert!(
        !status.contains("sub/\n") && !status.ends_with("sub/"),
        "{status}"
    );
    env.scope("demo", &[], &[&app], &[]);
    let before = head(&env.vault("demo"));
    let args = ["--dispose", app.to_str().unwrap(), "--require-held"];
    let r = keep(&env, &args);
    assert_eq!(r.code, 1, "{}", r.out());
    let e = r.error();
    assert_eq!(e["code"], "ownership_unknown", "{e}");
    let detail = e["detail"].as_str().unwrap();
    assert!(
        detail.starts_with(&format!("{} is a nested repository", sub.display())),
        "{detail}"
    );
    assert_eq!(head(&env.vault("demo")), before, "nothing appended");
}
