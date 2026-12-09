//! The PR block's revision lines under `pr_models`: every revision that
//! lands is named, whatever the merge style. §FS-trace.7 item 2
//! §DF-every-landed-revision-is-named

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::common::Env;
use crate::fixture::{commit, git, has_git, repo};

const START: &str = "<!-- histor:v1:start -->\n";
const END: &str = "<!-- histor:v1:end -->\n";

/// A checkout under the forge alias, in a scope whose `[links]` add the
/// model and revision lines.
fn setup(env: &Env) -> PathBuf {
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope(
        "demo",
        &[],
        &[&app],
        &[
            (
                "aliases       = []",
                "aliases       = [\"forge.example/acme/app\"]",
            ),
            ("pr_models      = false", "pr_models      = true"),
        ],
    );
    app
}

fn keep(env: &Env, args: &[&str]) {
    let mut all = vec!["keep", "--scope", "demo"];
    all.extend_from_slice(args);
    let r = env.histor(&all);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
}

fn block(env: &Env, w: &str) -> String {
    let r = env.histor(&["trace", "--scope", "demo", w, "--format", "pr"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    r.out()
}

/// Begins a work and makes two commits on branch `f` carrying it: the first
/// kept `produced`, the head kept `reviewed`. Returns the work, the two
/// commits and the block a caller splices into the pull request.
fn reviewed_pair(env: &Env, app: &Path) -> (String, [String; 2], String) {
    let dir = app.to_str().unwrap();
    let r = env.histor(&["begin", "--scope", "demo", "--repo", dir]);
    assert_eq!(r.code, 0, "{}", r.out());
    let w = r.out().trim().to_string();
    git(app, &["checkout", "-q", "-b", "f"]);
    let trailer = |s: &str| format!("{s}\n\nHistor-Work: {w}");
    let a1 = commit(app, "f.txt", "f\n", &trailer("A1"));
    let a2 = commit(app, "g.txt", "g\n", &trailer("A2"));
    let g1 = format!("git:{a1}");
    let g2 = format!("git:{a2}");
    keep(env, &["--repo", dir, &g1, "--as", "produced", "--work", &w]);
    let review = ["--as", "reviewed", "--review", "o/r/t/1", "--work", &w];
    keep(env, &[&["--repo", dir, &g2][..], &review[..]].concat());
    let b = block(env, &w);
    git(app, &["checkout", "-q", "main"]);
    commit(app, "b.txt", "b\n", "main moves");
    (w, [a1, a2], b)
}

/// Keeps pull request #4 merged at `merge` under `--work w`, as the wiring
/// keeps it, its body the work's block: the block alone never leads a query
/// of the work into the pull request. §DF-a-block-join-is-entered-from-the-pr
fn keep_merged(env: &Env, w: &str, body: &str, head: &str, merge: &str) {
    let pr = json!({
        "state": "MERGED", "body": body, "baseRefName": "main", "baseRefOid": merge,
        "headRefName": "f", "headRefOid": head, "mergeCommit": {"oid": merge},
    });
    let file = env.dir.join("pull.json");
    fs::write(&file, pr.to_string()).unwrap();
    keep(
        env,
        &[
            "pr:forge.example/acme/app#4",
            "--work",
            w,
            "--from-json",
            file.to_str().unwrap(),
        ],
    );
}

/// §FS-trace.7 item 2 §DF-every-landed-revision-is-named: a rebase merge of
/// two commits lands two copies; no review row pairs either, and the block
/// names both after the review line, in selector order.
#[test]
fn a_rebase_merge_names_every_copy_it_lands() {
    if !has_git() {
        return;
    }
    let env = Env::new("prb-rebase");
    let app = setup(&env);
    let (w, [a1, a2], body) = reviewed_pair(&env, &app);
    git(&app, &["cherry-pick", &a1]);
    let c1 = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["cherry-pick", &a2]);
    let c2 = git(&app, &["rev-parse", "HEAD"]);
    keep_merged(&env, &w, &body, &a2, &c2);
    let mut landed = [format!("git:sha1:{c1}"), format!("git:sha1:{c2}")];
    landed.sort();
    let want = format!(
        "{START}Histor-Work: {w}\nHistor-Reviewed: git:sha1:{a2}\n\
         Histor-Landed: {}\nHistor-Landed: {}\n{END}",
        landed[0], landed[1]
    );
    assert_eq!(block(&env, &w), want);
}

/// §FS-trace.7 item 2 §DF-every-landed-revision-is-named: a squash lands one
/// revision, which the review row pairs, so the block is the one it was.
#[test]
fn a_squash_keeps_its_one_landed_line_beside_the_review() {
    if !has_git() {
        return;
    }
    let env = Env::new("prb-squash");
    let app = setup(&env);
    let (w, [_, a2], body) = reviewed_pair(&env, &app);
    git(&app, &["merge", "-q", "--squash", "f"]);
    git(&app, &["commit", "-q", "-m", "Squash (#4)"]);
    let sq = git(&app, &["rev-parse", "HEAD"]);
    keep_merged(&env, &w, &body, &a2, &sq);
    let want = format!(
        "{START}Histor-Work: {w}\nHistor-Reviewed: git:sha1:{a2}\n\
         Histor-Landed: git:sha1:{sq}\n{END}"
    );
    assert_eq!(block(&env, &w), want);
}
