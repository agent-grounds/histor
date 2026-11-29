//! The checks of binding, rewrites, topologies and disposal, on repositories
//! and roots the checks make up with fixed identities and dates.
//! §FS-acceptance.6 §FS-begin §FS-hook §FS-revisions §FS-workspace

use std::fs;

use crate::harness::{Ctx, FIXED_TIME};
use crate::packs::{keep, W_NATIVE};

pub const W1: &str = "histor:v1:b1d0b1d0b1d0b1d0b1d0b1d0b1d0b101";
pub const W2: &str = "histor:v1:b1d0b1d0b1d0b1d0b1d0b1d0b1d0b102";

/// A new repository in `dir` with one commit on `main`; returns its oid.
pub fn repo(c: &mut Ctx, dir: &str, format: &str) -> String {
    fs::create_dir_all(c.p(dir)).unwrap();
    c.git(
        dir,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={format}"),
        ],
    );
    let oid = commit(c, dir, "a.txt", "one\n", "first");
    c.note(&format!("{dir}: a {format} repository, main at {oid}"));
    oid
}

/// Writes `file`, commits it and returns the new oid.
pub fn commit(c: &mut Ctx, dir: &str, file: &str, text: &str, msg: &str) -> String {
    fs::write(c.p(dir).join(file), text).unwrap();
    c.git(dir, &["add", "--", file]);
    c.git(dir, &["commit", "-q", "-m", msg]);
    c.git(dir, &["rev-parse", "HEAD"])
}

fn hook_push(c: &mut Ctx, dir: &str, scope: &str, stdin: &str, bound: bool) -> crate::harness::Out {
    let tree = c.s(dir);
    let env: Vec<(&str, &str)> = if bound {
        vec![("HISTOR_WORK", W1), ("HISTOR_WORKTREE", &tree)]
    } else {
        Vec::new()
    };
    let args = [
        "--json",
        "--scope",
        scope,
        "hook",
        "pre-push",
        "origin",
        "https://forge.example/acme/app",
    ];
    c.histor_env(dir, &args, &env, stdin.as_bytes())
}

/// Binding, launches and hooks: a minted and a given work, the child's exit
/// first, one work per root, the commit trailer only under a matching
/// binding, multi-ref and deletion pre-push for SHA-1 and SHA-256.
/// §FS-acceptance.6 §FS-begin.4 §FS-begin.6 §FS-hook.1 §FS-hook.2
pub fn binding_launches_hooks(c: &mut Ctx) {
    c.unpack("native");
    repo(c, "app", "sha1");
    repo(c, "app256", "sha256");
    c.init("bind", &["native/plans"], &["app", "app256"]);
    let minted = c.histor("app", &["--scope", "bind", "begin"]);
    c.check(
        minted.code == 0 && minted.text().starts_with("histor:v1:"),
        "bind only mints and prints a work",
    );
    // A join names a work the scope recorded, here the one just minted. §FS-begin.2
    let joined = minted.text();
    let seven = c.histor(
        "app",
        &[
            "--scope", "bind", "begin", "--work", &joined, "--", "sh", "-c", "exit 7",
        ],
    );
    c.check(seven.code == 7, "the child's exit takes precedence");
    let echo = c.histor(
        "app",
        &[
            "--scope",
            "bind",
            "begin",
            "--work",
            &joined,
            "--",
            "sh",
            "-c",
            "echo \"$HISTOR_WORK\"",
        ],
    );
    c.check(echo.text() == joined, "the child runs under HISTOR_WORK");
    let root = c.s("native/plans/native-7");
    let first = c.histor("app", &["--scope", "bind", "begin", "--rhei", &root]);
    let second = c.histor("app", &["--scope", "bind", "begin", "--rhei", &root]);
    c.check(
        first.code == 0 && first.text() == second.text(),
        "a reused root keeps its one work",
    );
    let clash = c.histor(
        "app",
        &[
            "--scope", "bind", "begin", "--rhei", &root, "--work", W_NATIVE,
        ],
    );
    c.check(clash.code != 0, "a root bound to one work refuses another");

    fs::write(c.p("MSG"), "Subject\n\nBody.\n").unwrap();
    let msg = c.s("MSG");
    let tree = c.s("app");
    let bound = [("HISTOR_WORK", W1), ("HISTOR_WORKTREE", tree.as_str())];
    let t = c.histor_env(
        "app",
        &["--scope", "bind", "hook", "commit-msg", &msg],
        &bound,
        b"",
    );
    c.check(
        t.text().ends_with(&format!("Histor-Work: {W1}")),
        "commit-msg adds the trailer under a matching binding",
    );
    let other = c.s("app256");
    let wrong = [("HISTOR_WORK", W1), ("HISTOR_WORKTREE", other.as_str())];
    let u = c.histor_env(
        "app",
        &["--scope", "bind", "hook", "commit-msg", &msg],
        &wrong,
        b"",
    );
    c.check(
        u.text() == "Subject\n\nBody.",
        "another tree's binding adds nothing",
    );

    for (dir, format) in [("app", "sha1"), ("app256", "sha256")] {
        let old = c.git(dir, &["rev-parse", "HEAD"]);
        let gone = commit(c, dir, "g.txt", "gone\n", "deleted branch");
        c.git(dir, &["reset", "-q", "--hard", &old]);
        fs::write(c.p(dir).join("n.txt"), "new\n").unwrap();
        c.git(dir, &["add", "--", "n.txt"]);
        c.git(dir, &["commit", "-q", "--amend", "-m", "rewrite"]);
        let new = c.git(dir, &["rev-parse", "HEAD"]);
        let zero = "0".repeat(old.len());
        let stdin = format!(
            "refs/heads/main {new} refs/heads/main {old}\n(delete) {zero} refs/heads/gone {gone}\nrefs/heads/x {new} refs/heads/x {zero}\n"
        );
        let r = hook_push(c, dir, "bind", &stdin, true);
        let v = r.json();
        let mut targets: Vec<String> = v["items"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|i| i["target"].as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        targets.sort();
        let mut want = vec![
            format!("git:{format}:{old}"),
            format!("git:{format}:{gone}"),
        ];
        want.sort();
        c.check(
            r.code == 0 && targets == want,
            &format!("{format}: pre-push keeps the replaced and the deleted head, once each"),
        );
    }
}

/// Rewrites: review-start custody, a completion about A after HEAD drifted,
/// the successor in one append with its predecessor, OLD equal to B, and an
/// atomic successor whose predecessor is missing publishing nothing.
/// §FS-acceptance.6 §FS-revisions.2 §FS-revisions.3 §DF-review-start-custody
pub fn rewrites(c: &mut Ctx) {
    repo(c, "app", "sha1");
    let a = commit(c, "app", "b.txt", "two\n", "A");
    c.init("rw", &[], &["app"]);
    let app = c.s("app");
    let start = keep(
        c,
        "rw",
        &["--repo", &app, &a, "--as", "produced", "--work", W1],
    );
    c.check(
        start.json()["status"] == "held",
        "review start holds A before the reviewer runs",
    );
    let b = commit(c, "app", "c.txt", "three\n", "B");
    let done = keep(
        c,
        "rw",
        &[
            "--repo",
            &app,
            &a,
            "--as",
            "reviewed",
            "--review",
            "local/r1/t.1/1",
            "--work",
            W1,
        ],
    );
    c.check(
        done.code == 0 && done.json()["items"][0]["target"] == format!("git:sha1:{a}"),
        "the completion is about A although HEAD drifted to B",
    );
    c.git("app", &["commit", "-q", "--amend", "-m", "C"]);
    let cc = c.git("app", &["rev-parse", "HEAD"]);
    let rw = keep(
        c,
        "rw",
        &["--repo", &app, &cc, "--supersedes", &b, "--work", W1],
    );
    let n = rw.json()["items"].as_array().map_or(0, Vec::len);
    c.check(
        rw.code == 0 && n == 2,
        "C and its predecessor B are held in one append",
    );
    let old = keep(
        c,
        "rw",
        &["--repo", &app, &b, "--as", "superseded", "--work", W1],
    );
    // B is already held superseded by the rewrite's record. §FS-keep.4
    c.check(
        old.json()["status"] == "noop" && old.json()["receipt"] == rw.json()["record"],
        "OLD equal to B is still captured",
    );
    let before = c.head("rw");
    let missing = "1".repeat(40);
    let atomic = keep(c, "rw", &["--repo", &app, &cc, "--supersedes", &missing]);
    c.check(
        atomic.code == 1 && atomic.err_code() == "custody_refused" && c.head("rw") == before,
        "a missing predecessor stops the successor and publishes nothing",
    );
    let unknown = format!("refs/heads/main {cc} refs/heads/main {missing}\n");
    let push = hook_push(c, "app", "rw", &unknown, false);
    c.check(
        push.code == 1,
        "a replaced head that cannot be held stops the push",
    );
}

/// Topologies: self-contained and custodian-dependent bundles, the
/// zero-distance receipt, the orphan fallback, a missing base refused and
/// supplied, a merge commit, and a squash landing observed from the forge.
/// §FS-acceptance.6 §FS-revisions.4 §FS-revisions.5 §FS-revisions.7
pub fn topologies(c: &mut Ctx) {
    let m = repo(c, "app", "sha1");
    c.git("app", &["checkout", "-q", "-b", "feature"]);
    let f = commit(c, "app", "f.txt", "feature\n", "F");
    c.git("app", &["checkout", "-q", "--orphan", "lonely"]);
    let o = commit(c, "app", "o.txt", "orphan\n", "O");
    c.git("app", &["checkout", "-q", "main"]);
    c.init("topo", &[], &["app"]);
    c.edit_scope(
        "topo",
        "aliases       = []",
        "aliases       = [\"forge.example/acme/app\"]",
    );
    let app = c.s("app");
    let own = keep(c, "topo", &["--repo", &app, &f, "--work", W1]);
    c.check(own.json()["status"] == "held", "self-contained by default");
    let id = c.repo_id("topo");
    c.edit_scope(
        "topo",
        "bundle     = \"self-contained\"",
        "bundle     = \"thin\"",
    );
    c.edit_scope("topo", "custodians = []", "custodians = [\"origin\"]");
    let file = c.scope_file("topo");
    let text = fs::read_to_string(&file).unwrap();
    let extra = format!(
        "\n[custodians.origin]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\n"
    );
    fs::write(&file, text + &extra).unwrap();
    c.note("scope topo: the custodian origin retains main");
    c.git("app", &["checkout", "-q", "feature"]);
    let g = commit(c, "app", "g.txt", "more\n", "G");
    let dep = keep(c, "topo", &["--repo", &app, &g, "--work", W2]);
    c.check(
        dep.json()["status"] == "held_dependent"
            && dep.json()["items"][0]["dependencies"][0]["base"] == format!("git:sha1:{m}"),
        "under thin bundles a branch depends on the custodian's base",
    );
    let zero = keep(c, "topo", &["--repo", &app, &m]);
    c.check(
        zero.json()["status"] == "held_dependent" && zero.json()["items"][0]["tree"].is_null(),
        "a zero-distance receipt holds no bundle",
    );
    let orphan = keep(c, "topo", &["--repo", &app, &o]);
    c.check(
        orphan.json()["status"] == "held",
        "an orphan falls back to self-contained",
    );
    let refused = c.histor(
        ".",
        &["--json", "restore", "--scope", "topo", W2, "--to", "r1"],
    );
    c.check(refused.code == 1, "a missing base refuses the restore");
    let with = c.histor(
        ".",
        &[
            "--json",
            "restore",
            "--scope",
            "topo",
            W2,
            "--to",
            "r2",
            "--code-base",
            &app,
        ],
    );
    c.check(
        with.code == 0,
        "the custodian's repository supplies the base",
    );

    c.git("app", &["checkout", "-q", "main"]);
    c.git(
        "app",
        &["merge", "-q", "--no-ff", "-m", "Merge feature", "feature"],
    );
    let merge = c.git("app", &["rev-parse", "HEAD"]);
    let mk = keep(c, "topo", &["--repo", &app, &merge]);
    c.check(mk.code == 0, "a merge commit with two parents is held");
    c.git("app", &["checkout", "-q", "-b", "squashed", &m]);
    c.git("app", &["merge", "-q", "--squash", "feature"]);
    c.git("app", &["commit", "-q", "-m", "Squash feature (#9)"]);
    let s = c.git("app", &["rev-parse", "HEAD"]);
    let pr = format!(
        "{{\"baseRefName\":\"main\",\"body\":\"Squashed.\",\"headRefName\":\"feature\",\"headRefOid\":\"{g}\",\"mergeCommit\":{{\"oid\":\"{s}\"}},\"mergedAt\":\"{FIXED_TIME}\",\"number\":9,\"state\":\"MERGED\"}}"
    );
    fs::write(c.p("pr-9.json"), pr).unwrap();
    let pj = c.s("pr-9.json");
    keep(
        c,
        "topo",
        &[
            "pr:forge.example/acme/app#9",
            "--from-json",
            &pj,
            "--work",
            W2,
        ],
    );
    let t = crate::packs::trace(c, "topo", &["pr:forge.example/acme/app#9", "--json"]);
    let lands = t.json()["relations"].as_array().is_some_and(|a| {
        a.iter()
            .any(|r| r["type"] == "lands" && r["from"] == format!("git:sha1:{s}"))
    });
    c.check(
        lands,
        "the squash commit observed by the forge lands the pull request",
    );
}

/// Disposal: two roots and an uncommitted output held as one boundary with
/// nothing deleted, an unowned boundary refused, a durable loss recorded, and
/// histor's own deletion sites frozen. §FS-acceptance.6 §FS-workspace.2
/// §FS-workspace.3 §FS-workspace.5
pub fn disposal(c: &mut Ctx) {
    repo(c, "app", "sha1");
    commit(c, "app", ".gitignore", "target/\n", "ignore");
    let wt = c.s("wt");
    c.git("app", &["worktree", "add", "-q", &wt, "-b", "w"]);
    for name in ["p", "q"] {
        let r = format!("wt/panta/{name}");
        fs::create_dir_all(c.p(&format!("{r}/tasks"))).unwrap();
        fs::write(
            c.p(&format!("{r}/{name}.rhei.md")),
            format!("# Plan {name}\n"),
        )
        .unwrap();
        fs::write(c.p(&format!("{r}/tasks/{name}.1.md")), "task\n").unwrap();
    }
    fs::write(c.p("wt/out.txt"), "an uncommitted output\n").unwrap();
    fs::create_dir_all(c.p("wt/target/debug")).unwrap();
    fs::write(c.p("wt/target/debug/x"), "cache\n").unwrap();
    c.init("disp", &["wt/panta"], &["app"]);
    let r = keep(c, "disp", &["--dispose", &wt, "--require-held"]);
    let targets: Vec<String> = r.json()["items"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| i["target"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    let roots = targets.iter().filter(|t| t.starts_with("rhei:")).count();
    let ws = targets.iter().any(|t| t.starts_with("workspace:"));
    c.check(
        r.code == 0 && roots == 2 && ws,
        "two roots and the workspace are held as one boundary",
    );
    let all = [
        "wt/out.txt",
        "wt/target/debug/x",
        "wt/panta/p/p.rhei.md",
        "wt/panta/q/q.rhei.md",
    ];
    c.check(
        all.iter().all(|p| c.p(p).exists()),
        "disposal custody deletes nothing",
    );
    let before = c.head("disp");
    fs::create_dir_all(c.p("stray")).unwrap();
    let stray = c.s("stray");
    let unowned = keep(c, "disp", &["--dispose", &stray]);
    c.check(
        unowned.code == 1 && unowned.err_code() == "ownership_unknown" && c.head("disp") == before,
        "an unowned boundary is refused and nothing is appended",
    );
    let app = c.s("app");
    let missing = "2".repeat(40);
    let loss = keep(
        c,
        "disp",
        &[
            "--repo",
            &app,
            &missing,
            "--allow-loss",
            "the branch is gone",
        ],
    );
    c.check(
        loss.json()["status"] == "loss" && loss.json()["receipt"].is_null(),
        "bytes that cannot be held are a durable loss without a receipt",
    );
    deletion_sites(c);
}

/// Every call in histor's sources that can delete a file or a directory,
/// frozen in the golden: nothing in histor deletes a source or an archive, so
/// a new site is a reviewed change. §FS-workspace.5
fn deletion_sites(c: &mut Ctx) {
    let src = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sites = Vec::new();
    for f in crate::harness::files_under(&src) {
        let text = fs::read_to_string(src.join(&f)).unwrap_or_default();
        for line in text.lines() {
            if ["remove_file(", "remove_dir(", "remove_dir_all("]
                .iter()
                .any(|k| line.contains(k))
            {
                sites.push(format!("src/{f}: {}", line.trim()));
            }
        }
    }
    c.note(&format!("deletion sites in histor ({}):", sites.len()));
    for s in &sites {
        c.note(&format!("  {s}"));
    }
}
