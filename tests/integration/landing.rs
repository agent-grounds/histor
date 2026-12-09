//! How a merged pull request landed, read from the checkout whatever its
//! base did meanwhile: a rebase's copies, a squash, a merge commit, and a
//! landing histor cannot tell, which stays a gap. §FS-revisions.7 item 1
//! §DF-rebase-copies

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::common::Env;
use crate::fixture::{body, commit, git, has_git, repo};

/// Runs git as a forge does when it lands a pull request: its own committer
/// a day later, so every copy is a new commit, the author left to the commit
/// a copy is made from.
fn forge(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "A")
        .env("GIT_AUTHOR_EMAIL", "a@example.invalid")
        .env("GIT_COMMITTER_NAME", "GitHub")
        .env("GIT_COMMITTER_EMAIL", "noreply@github.com")
        .env("GIT_COMMITTER_DATE", "2026-01-02T00:00:00Z")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {err}");
    git(dir, &["rev-parse", "HEAD"])
}

/// The forge's rebase merge: one copy per commit, in order, kept even when
/// it comes out empty, as the mock forge of the attribution E2E lands them.
fn rebase(dir: &Path, commits: &[&str]) -> Vec<String> {
    let pick = ["cherry-pick", "--allow-empty", "--empty=keep"];
    let copies = commits
        .iter()
        .map(|c| forge(dir, &[&pick[..], &[c]].concat()));
    copies.collect()
}

/// The lines 1..=12, each `(line, text)` of `edits` replacing that line.
fn lines(edits: &[(usize, &str)]) -> String {
    (1..=12)
        .map(|n| match edits.iter().find(|(l, _)| *l == n) {
            Some((_, w)) => format!("{w}\n"),
            None => format!("{n}\n"),
        })
        .collect()
}

/// The stable patch-id of a commit's change, with git's default context.
fn patch_id(dir: &Path, oid: &str) -> String {
    let diff = git(dir, &["diff-tree", "-p", "--root", "--no-commit-id", oid]);
    let mut c = Command::new("git")
        .args(["patch-id", "--stable"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut c.stdin.take().unwrap(), format!("{diff}\n").as_bytes())
        .unwrap();
    let out = String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap();
    out.split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string()
}

struct Kept {
    style: Value,
    lands: Vec<String>,
    findings: Value,
}

fn setup(env: &Env) -> PathBuf {
    let app = repo(&env.dir.join("app"), "sha1");
    let alias = (
        "aliases       = []",
        "aliases       = [\"forge.example/acme/app\"]",
    );
    env.scope("demo", &[], &[&app], &[alias]);
    app
}

/// Keeps pull request `n` merged at `merge` from `head`, the base branch's
/// oid `base` as the forge reports it once it merged.
fn keep_pr(env: &Env, n: u32, base: &str, head: &str, merge: &str) -> Kept {
    let pr = json!({
        "state": "MERGED", "body": "", "baseRefName": "main", "baseRefOid": base,
        "headRefName": format!("f{n}"), "headRefOid": head, "mergeCommit": {"oid": merge},
    });
    let file = env.dir.join(format!("pull{n}.json"));
    fs::write(&file, pr.to_string()).unwrap();
    let target = format!("pr:forge.example/acme/app#{n}");
    let r = env.histor(&[
        "--json",
        "keep",
        &target,
        "--from-json",
        file.to_str().unwrap(),
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let b = body(env, "demo", v["record"].as_str().unwrap());
    let rel = b["relations"].as_array().unwrap().iter();
    let lands = rel.filter(|r| r["type"] == "lands");
    let mut lands: Vec<String> = lands
        .map(|r| r["from"].as_str().unwrap()["git:sha1:".len()..].to_string())
        .collect();
    lands.sort();
    let style = b["details"]["items"][0]["merge_style"].clone();
    Kept {
        style,
        lands,
        findings: v["findings"].clone(),
    }
}

/// The codes of the gaps `trace` reports on pull request `n`, and its node's
/// `merge_style`.
fn traced(env: &Env, n: u32) -> (Vec<String>, Value) {
    let target = format!("pr:forge.example/acme/app#{n}");
    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &target])
        .json();
    let gaps = t["gaps"].as_array().unwrap().iter();
    let gaps = gaps.filter(|g| g["subject"] == target.as_str());
    let codes = gaps
        .map(|g| g["code"].as_str().unwrap().to_string())
        .collect();
    let nodes = t["nodes"].as_array().unwrap().iter();
    let node = nodes
        .clone()
        .find(|n| n["id"] == target.as_str())
        .expect("the pr node");
    (codes, node["attributes"]["merge_style"].clone())
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// §FS-revisions.7 item 1 (rebase row), §DF-rebase-copies: a rebase merge
/// lands every copy, whether its base stood still, moved with an edit beside
/// the pull request's lines, which changes every copy's patch-id, or already
/// made the pull request's change, which leaves every copy empty - the
/// attribution E2E's two plans landing the same lines one after the other.
#[test]
fn a_rebase_merge_lands_every_copy_whatever_its_base_did() {
    if !has_git() {
        return;
    }
    let env = Env::new("ld-rebase");
    let app = setup(&env);
    commit(&app, "f.txt", &lines(&[]), "twelve lines");

    // The base stood still.
    git(&app, &["checkout", "-q", "-b", "f1"]);
    let p1 = commit(&app, "f.txt", &lines(&[(4, "four")]), "p1");
    let p2 = commit(&app, "f.txt", &lines(&[(4, "four"), (8, "eight")]), "p2");
    git(&app, &["checkout", "-q", "main"]);
    let r = rebase(&app, &[&p1, &p2]);
    let k = keep_pr(&env, 1, &r[1], &p2, &r[1]);
    assert_eq!((k.style, k.lands), (json!("rebase"), sorted(r.clone())));
    assert_eq!(k.findings, json!([]));

    // The base moved with an edit within the copies' context lines.
    let (four, eight) = ((4, "four"), (8, "eight"));
    git(&app, &["checkout", "-q", "-b", "f2"]);
    let q1 = commit(&app, "f.txt", &lines(&[(1, "one"), four, eight]), "q1");
    let both = lines(&[(1, "one"), four, eight, (12, "twelve")]);
    let q2 = commit(&app, "f.txt", &both, "q2");
    git(&app, &["checkout", "-q", "main"]);
    let moved = lines(&[(3, "three"), four, eight, (10, "ten")]);
    commit(&app, "f.txt", &moved, "main moves beside them");
    let s = rebase(&app, &[&q1, &q2]);
    assert_ne!(
        patch_id(&app, &q1),
        patch_id(&app, &s[0]),
        "the context moved"
    );
    assert_ne!(
        patch_id(&app, &q2),
        patch_id(&app, &s[1]),
        "the context moved"
    );
    let k = keep_pr(&env, 2, &s[1], &q2, &s[1]);
    assert_eq!((k.style, k.lands), (json!("rebase"), sorted(s.clone())));
    assert_eq!(k.findings, json!([]));

    // Two pull requests make the same change; #6 squash-merges first, so
    // #7's rebase copies come out empty.
    let fork = git(&app, &["rev-parse", "HEAD"]);
    let mut heads = Vec::new();
    for n in [6, 7] {
        git(&app, &["checkout", "-q", "-b", &format!("f{n}"), &fork]);
        let t1 = commit(&app, "SPEC.md", "spec\n", &format!("Specify for #{n}"));
        let t2 = commit(&app, "calc.sh", "answer\n", &format!("Answer for #{n}"));
        heads.push((t1, t2));
    }
    git(&app, &["checkout", "-q", "main"]);
    git(&app, &["merge", "-q", "--squash", "f6"]);
    git(&app, &["commit", "-q", "-m", "Fix (#6)"]);
    let sq = git(&app, &["rev-parse", "HEAD"]);
    let e = rebase(&app, &[&heads[1].0, &heads[1].1]);
    for c in &e {
        let (tree, parent) = (format!("{c}^{{tree}}"), format!("{c}~1^{{tree}}"));
        let changes = git(&app, &["rev-parse", &tree]) != git(&app, &["rev-parse", &parent]);
        assert!(!changes, "the copy {c} changes nothing");
    }
    let k = keep_pr(&env, 6, &e[1], &heads[0].1, &sq);
    assert_eq!((k.style, k.lands), (json!("squash"), vec![sq]));
    let k = keep_pr(&env, 7, &e[1], &heads[1].1, &e[1]);
    assert_eq!((k.style, k.lands), (json!("rebase"), sorted(e)));
    assert_eq!(k.findings, json!([]));
    let (gaps, style) = traced(&env, 7);
    assert!(
        !gaps.contains(&"no_landing_observed".to_string()),
        "{gaps:?}"
    );
    assert_eq!(style, "rebase");
}

/// §FS-revisions.7 item 1 (squash and merge rows), §DF-rebase-copies: onto a
/// moved base a squash lands its one commit and a merge commit lands with
/// the branch it brought. A base that already holds a twin of the squashed
/// pull request's first commit, a backport rebase-merged first, never turns
/// the squash into a rebase that lands the twin.
#[test]
fn a_squash_or_a_merge_commit_onto_a_moved_base_keeps_its_style() {
    if !has_git() {
        return;
    }
    let env = Env::new("ld-squash");
    let app = setup(&env);
    commit(&app, "f.txt", &lines(&[]), "twelve lines");

    // A squash, the base moved with an edit beside its lines.
    git(&app, &["checkout", "-q", "-b", "f3"]);
    commit(&app, "f.txt", &lines(&[(2, "two")]), "k1");
    let k2 = commit(&app, "f.txt", &lines(&[(2, "two"), (6, "six")]), "k2");
    git(&app, &["checkout", "-q", "main"]);
    commit(
        &app,
        "f.txt",
        &lines(&[(4, "four")]),
        "main moves beside them",
    );
    git(&app, &["merge", "-q", "--squash", "f3"]);
    git(&app, &["commit", "-q", "-m", "Squash k (#3)"]);
    let sq = git(&app, &["rev-parse", "HEAD"]);
    let k = keep_pr(&env, 3, &sq, &k2, &sq);
    assert_eq!((k.style, k.lands), (json!("squash"), vec![sq]));
    assert_eq!(k.findings, json!([]));

    // #5 squash-merges after #4, a backport of its first commit, landed.
    git(&app, &["checkout", "-q", "-b", "f5"]);
    let m1 = commit(&app, "m1.txt", "m1\n", "m1");
    let m2 = commit(&app, "m2.txt", "m2\n", "m2");
    git(&app, &["checkout", "-q", "main"]);
    commit(&app, "z.txt", "z\n", "main moves");
    let twin = rebase(&app, &[&m1]);
    git(&app, &["merge", "-q", "--squash", "f5"]);
    git(&app, &["commit", "-q", "-m", "Squash m (#5)"]);
    let sq = git(&app, &["rev-parse", "HEAD"]);
    let k = keep_pr(&env, 4, &sq, &m1, &twin[0]);
    assert_eq!((k.style, k.lands), (json!("rebase"), twin.clone()));
    let k = keep_pr(&env, 5, &sq, &m2, &sq);
    assert_eq!((k.style, k.lands), (json!("squash"), vec![sq]));
    assert_eq!(k.findings, json!([]));

    // A merge commit, the base moved.
    git(&app, &["checkout", "-q", "-b", "f6"]);
    let n1 = commit(&app, "n.txt", "n\n", "n1");
    git(&app, &["checkout", "-q", "main"]);
    commit(&app, "y.txt", "y\n", "main moves again");
    git(&app, &["merge", "-q", "--no-ff", "-m", "Merge #6", "f6"]);
    let m = git(&app, &["rev-parse", "HEAD"]);
    let k = keep_pr(&env, 6, &m, &n1, &m);
    assert_eq!((k.style, k.lands), (json!("merge"), sorted(vec![m, n1])));
}

/// §FS-revisions.7 item 1, §DF-rebase-copies: a rebase copy that keeps its
/// commit's author and message but makes another change, as a conflict
/// resolved in the rebase leaves it, and a merge commit that is neither a
/// rebase of the pull request's commits nor a squash of them, leave the
/// landing undetermined: `merge_style` is null, only the merge commit lands,
/// keep names the cause and trace the gap, never a complete squash.
#[test]
fn a_landing_neither_a_rebase_nor_a_squash_proves_is_a_gap() {
    if !has_git() {
        return;
    }
    let env = Env::new("ld-conflict");
    let app = setup(&env);
    commit(&app, "f.txt", &lines(&[]), "twelve lines");

    git(&app, &["checkout", "-q", "-b", "f7"]);
    let c1 = commit(&app, "f.txt", &lines(&[(5, "five")]), "c1");
    let c2 = commit(&app, "f.txt", &lines(&[(5, "five"), (11, "eleven")]), "c2");
    git(&app, &["checkout", "-q", "main"]);
    commit(
        &app,
        "f.txt",
        &lines(&[(5, "FIVE")]),
        "main edits the same line",
    );
    // The conflict resolved by hand, the copy keeping c1's author and message.
    fs::write(app.join("f.txt"), lines(&[(5, "five and FIVE")])).unwrap();
    git(&app, &["add", "f.txt"]);
    let r1 = forge(&app, &["commit", "-q", "-C", &c1]);
    let r2 = rebase(&app, &[&c2]).remove(0);
    let k = keep_pr(&env, 7, &r2, &c2, &r2);
    assert_eq!((k.style, k.lands), (Value::Null, vec![r2.clone()]));
    let f = k.findings.as_array().unwrap();
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["code"], "no_landing_observed");
    let detail = f[0]["detail"].as_str().unwrap();
    for part in [&r1, &c1] {
        assert!(detail.contains(part.as_str()), "{detail:?} names {part}");
    }
    let (gaps, style) = traced(&env, 7);
    assert!(
        gaps.contains(&"no_landing_observed".to_string()),
        "{gaps:?}"
    );
    assert_eq!(style, Value::Null);

    // One commit that makes another change than the pull request's.
    git(&app, &["checkout", "-q", "-b", "f8"]);
    let d1 = commit(&app, "d.txt", "d\n", "d1");
    git(&app, &["checkout", "-q", "main"]);
    let x = commit(&app, "d.txt", "something else\n", "Land #8");
    let k = keep_pr(&env, 8, &x, &d1, &x);
    assert_eq!((k.style, k.lands), (Value::Null, vec![x.clone()]));
    let detail = k.findings[0]["detail"].as_str().unwrap();
    assert!(detail.contains("neither"), "{detail:?}");
    assert_eq!(traced(&env, 8).1, Value::Null);
}
