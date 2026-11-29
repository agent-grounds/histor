//! Regressions found by the phase-1 review: each test failed on the merged
//! phase 1 before its fix. Synthetic data only.

use std::collections::BTreeSet;
use std::fs;
use std::process::Command;

use serde_json::{json, Value};

use crate::common::*;
use crate::fixture::{commit, git, has_git, repo};

/// §FS-begin.5 item 2 §FS-canonical-json.3: the report's `child_exit` is an
/// exit value, so a JSON integer, never a decimal string.
#[test]
fn the_begin_report_writes_the_child_exit_as_an_integer() {
    if !has_git() {
        return;
    }
    let env = Env::new("rv-report");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let report = env.dir.join("report.json");
    let r = env.histor_in(
        &app,
        &[
            "begin",
            "--report",
            report.to_str().unwrap(),
            "--",
            "sh",
            "-c",
            "exit 5",
        ],
        &[],
        b"",
    );
    assert_eq!(r.code, 5, "{}", String::from_utf8_lossy(&r.stderr));
    let v: Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(v["child_exit"], json!(5), "{v}");
}

/// §FS-identifiers.7 item 1 §FS-trace.10 item 2: a selector ambiguous in the
/// one scope that matches is exit 2 with its candidates, whether or not other
/// scopes are authorized; it never turns into `no_record`.
#[test]
fn an_ambiguous_selector_refuses_when_several_scopes_are_authorized() {
    let env = Env::new("rv-ambiguous");
    let vault = env.init("demo");
    env.init("other");
    let none = json!({"record": null, "object": null, "locator": null});
    let body = event(
        json!([
            {"from": "pr:github.com/o/a#7", "type": "part-of", "to": WORK_A,
             "basis": "declared", "evidence": none},
            {"from": "pr:github.com/o/b#7", "type": "part-of", "to": WORK_A,
             "basis": "declared", "evidence": none},
        ]),
        json!({}),
    );
    append(&vault, &[WORK_A], Some(&canonical(&body)));

    let scoped = env.histor(&["trace", "--scope", "demo", "pr:#7", "--format", "json"]);
    assert_eq!(scoped.code, 2, "{}", scoped.out());
    assert_eq!(scoped.error()["code"], "selector_ambiguous");

    let r = env.histor(&["trace", "pr:#7", "--format", "json"]);
    assert_eq!(r.code, 2, "{}", r.out());
    let e = r.error();
    assert_eq!(e["code"], "selector_ambiguous");
    assert_eq!(
        e["candidates"],
        json!(["pr:github.com/o/a#7", "pr:github.com/o/b#7"])
    );
    assert!(r.stdout.is_empty());
}

/// §FS-identifiers.7 item 1 §FS-output.5: a selector that matches in several
/// authorized scopes is exit 2 and lists those scopes as candidates, the names
/// `--scope` takes, as keep's `identity_conflict` does; never an empty list.
#[test]
fn a_selector_matching_in_several_scopes_lists_the_scopes() {
    let env = Env::new("rv-cross-scope");
    let none = json!({"record": null, "object": null, "locator": null});
    let body = event(
        json!([{"from": "pr:github.com/o/a#7", "type": "part-of", "to": WORK_A,
                "basis": "declared", "evidence": none}]),
        json!({}),
    );
    for s in ["kb", "ka", "kc"] {
        let vault = env.init(s);
        if s != "kc" {
            append(&vault, &[WORK_A], Some(&canonical(&body)));
        }
    }

    let r = env.histor(&["trace", "pr:github.com/o/a#7", "--format", "json"]);
    assert_eq!(r.code, 2, "{}", r.out());
    let e = r.error();
    assert_eq!(e["code"], "selector_ambiguous");
    assert_eq!(e["candidates"], json!(["ka", "kb"]));
    assert!(r.stdout.is_empty());
}

/// §FS-trace.3 §FS-identifiers.7 item 3 §FS-show item 4: an unqualified read
/// whose `--at` names no record of any authorized chain is refused as it is
/// under `--scope`, `selector_invalid` exit 2, never `no_record` or
/// `bytes_missing`; an `--at` one chain holds answers from that chain alone.
#[test]
fn an_unqualified_at_no_authorized_chain_holds_is_refused() {
    let env = Env::new("rv-cross-at");
    let none = json!({"record": null, "object": null, "locator": null});
    let body = event(
        json!([{"from": "pr:github.com/o/a#7", "type": "part-of", "to": WORK_A,
                "basis": "declared", "evidence": none}]),
        json!({}),
    );
    let mut held = Vec::new();
    for s in ["ka", "kb"] {
        held.push(append(&env.init(s), &[WORK_A], Some(&canonical(&body))));
    }
    let sel = "pr:github.com/o/a#7";
    let bad = "record:000000000000";

    for args in [
        vec!["trace", "--scope", "ka", sel, "--at", bad, "--json"],
        vec!["trace", sel, "--at", bad, "--json"],
        vec!["show", sel, "--at", bad, "--json"],
    ] {
        let r = env.histor(&args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.out());
        let e = r.error();
        assert_eq!(e["code"], "selector_invalid", "{args:?}: {e}");
        assert_eq!(e["detail"], "--at names no record of the chain");
        assert!(r.stdout.is_empty());
    }

    let at = &held[1][.."record:".len() + 12];
    let r = env.histor(&["trace", sel, "--at", at, "--json"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let v: Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(v["head"], json!(held[1]), "{v}");
}

/// Whether a partial clone holds `oid` locally, asked without a lazy fetch.
fn has_locally(dir: &std::path::Path, oid: &str) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["cat-file", "-e", oid])
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap()
        .status
        .success()
}

/// §FS-cli.2 item 3 §FS-revisions.3: histor never fetches from git. In a
/// partial clone, a revision whose blobs were never fetched is not held: the
/// keep refuses rather than pull the blobs from the promisor remote.
#[test]
fn a_partial_clone_is_never_fetched_from() {
    if !has_git() {
        return;
    }
    let env = Env::new("rv-lazy");
    let src = repo(&env.dir.join("src"), "sha1");
    commit(&src, "b.txt", "a synthetic blob\n", "second");
    git(&src, &["config", "uploadpack.allowFilter", "true"]);
    git(&src, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    let blob = git(&src, &["rev-parse", "HEAD:b.txt"]);
    let url = format!("file://{}", src.display());
    git(
        &env.dir,
        &[
            "clone",
            "-q",
            "--no-local",
            "--no-checkout",
            "--filter=blob:none",
            &url,
            "clone",
        ],
    );
    let clone = fs::canonicalize(env.dir.join("clone")).unwrap();
    assert!(
        !has_locally(&clone, &blob),
        "the clone starts without the blob"
    );
    env.scope("demo", &[], &[&clone], &[]);

    let r = env.histor(&["--json", "keep", "--repo", clone.to_str().unwrap(), "HEAD"]);
    assert!(
        !has_locally(&clone, &blob),
        "histor fetched the blob from the promisor remote"
    );
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "custody_refused");
}

/// §FS-keep.6 item 2: `--digest` is the evidence-manifest digest, never the
/// tar's own hash. Passing the tar's hash fails with `native_verify_failed`
/// even when no native verifier is installed to reject it.
#[test]
fn an_archive_keep_refuses_the_tars_own_hash_without_a_verifier() {
    let env = Env::new("rv-digest");
    env.init("demo");
    let tar = env.dir.join("run.tar");
    let bytes = b"synthetic archive bytes\n";
    fs::write(&tar, bytes).unwrap();
    let empty = env.dir.join("no-tools");
    fs::create_dir_all(&empty).unwrap();
    let r = env.histor_with(
        &[
            "--json",
            "keep",
            "--archive",
            tar.to_str().unwrap(),
            "--run",
            "r1",
            "--digest",
            &sha256(bytes),
        ],
        &[("PATH", empty.to_str().unwrap())],
    );
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "native_verify_failed");
    assert!(r.stdout.is_empty(), "nothing was appended");
}

/// §FS-revisions.1 item 4: a review id names one commit. Binding it to a
/// second, different commit, here through a `HEAD` that drifted, refuses with
/// `identity_conflict` and changes nothing; repeating the binding is a noop
/// and one call cannot bind it to two commits either.
#[test]
fn a_review_id_bound_to_one_commit_refuses_another() {
    if !has_git() {
        return;
    }
    let env = Env::new("rv-rebind");
    let app = repo(&env.dir.join("app"), "sha1");
    let a = commit(&app, "r.txt", "reviewed\n", "A");
    env.scope("demo", &[], &[&app], &[]);
    let dir = app.to_str().unwrap();
    let review = |target: &[&str]| {
        let mut args = vec!["--json", "keep", "--repo", dir];
        args.extend_from_slice(target);
        args.extend_from_slice(&["--as", "reviewed", "--review", "o/r/t/1"]);
        env.histor(&args)
    };
    let first = review(&[&a]);
    assert_eq!(first.code, 0, "{}", first.out());
    let vault = env.vault("demo");
    let before = head(&vault);

    let b = commit(&app, "b.txt", "two\n", "drift");
    let drift = review(&["HEAD"]);
    assert_eq!(drift.code, 2, "{}", drift.out());
    assert_eq!(drift.error()["code"], "identity_conflict");
    assert!(drift.stdout.is_empty());
    let both = review(&[&a, &b]);
    assert_eq!(both.code, 2, "{}", both.out());
    assert_eq!(both.error()["code"], "identity_conflict");
    assert_eq!(head(&vault), before, "a refused binding appended nothing");

    let again = review(&[&a]);
    assert_eq!(again.code, 0, "{}", again.out());
    let t = env
        .histor(&["--json", "trace", "rhei:o/r/review/t/1"])
        .json();
    let reviewed: Vec<&Value> = t["relations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == "reviews")
        .map(|r| &r["to"])
        .collect();
    assert_eq!(reviewed, [&json!(format!("git:sha1:{a}"))]);
}

/// §FS-revisions.1 item 2 §FS-trace.9 item 6: approval of A never transfers
/// to its successor. With `reviewed-code` required, a produced head C kept as
/// superseding a reviewed A is graded on its own review: the trace of C names
/// `review_absent` with C as subject and is `partial` until a review of C is
/// recorded; the superseded A needs no further review.
#[test]
fn a_produced_head_needs_its_own_review() {
    if !has_git() {
        return;
    }
    let env = Env::new("rv-head");
    let app = repo(&env.dir.join("app"), "sha1");
    let a = commit(&app, "r.txt", "reviewed\n", "A");
    let c = commit(&app, "r.txt", "shipped\n", "C");
    let plans = env.dir.join("plans");
    let root = plans.join("p");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("x.rhei.md"), "P\n").unwrap();
    env.scope("demo", &[&plans], &[&app], &[]);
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
    let (dir, rt) = (app.to_str().unwrap(), root.to_str().unwrap());
    let r = env.histor(&["begin", "--scope", "demo", "--rhei", rt, "--repo", dir]);
    assert_eq!(r.code, 0, "{}", r.out());
    let w = String::from_utf8(r.stdout).unwrap().trim().to_string();
    let (ga, gc) = (format!("git:{a}"), format!("git:{c}"));
    let keep = |extra: &[&str]| {
        let mut args = vec!["keep", "--scope", "demo", "--repo", dir, "--work", &w];
        args.extend_from_slice(extra);
        let r = env.histor(&args);
        assert_eq!(r.code, 0, "{}", r.out());
    };
    keep(&[&ga, "--as", "produced"]);
    keep(&[&ga, "--as", "reviewed", "--review", "o/r/t/1"]);
    keep(&[&gc, "--as", "produced", "--supersedes", &ga]);

    let absent = |t: &Value| -> Vec<String> {
        t["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["code"] == "review_absent")
            .map(|g| g["subject"].as_str().unwrap().to_string())
            .collect()
    };
    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &gc])
        .json();
    assert_eq!(t["status"], "partial", "{t}");
    assert_eq!(absent(&t), [format!("git:sha1:{c}")]);
    let gated = env.histor(&["trace", "--scope", "demo", &gc, "--require-complete"]);
    assert_eq!(gated.code, 3, "{}", gated.out());

    keep(&[&gc, "--as", "reviewed", "--review", "o/r/t/2"]);
    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &gc])
        .json();
    assert_eq!(t["status"], "complete", "{t}");
    assert!(absent(&t).is_empty());
}

/// §FS-trace.9 item 6 §FS-keep.7 item 1 §DF-landed-copy-is-graded-through-its-head:
/// a rebase merge lands a copy L of the pull request's head A, and `keep --all`
/// holds L as `produced` because the copy keeps A's trailer. L is graded
/// through A, the head its pull request merged from: `review_absent` while A
/// is unreviewed, `complete` once A's review is recorded, so the reconcile adds
/// custody without making the answer worse.
#[test]
fn a_landed_copy_is_graded_through_its_pull_requests_head() {
    if !has_git() {
        return;
    }
    let env = Env::new("rv-landed");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope(
        "demo",
        &[],
        &[&app],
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
    let dir = app.to_str().unwrap();
    let r = env.histor(&["begin", "--scope", "demo", "--repo", dir]);
    assert_eq!(r.code, 0, "{}", r.out());
    let w = String::from_utf8(r.stdout).unwrap().trim().to_string();
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let a = commit(&app, "f.txt", "f\n", &format!("A\n\nHistor-Work: {w}"));
    let ga = format!("git:{a}");
    let keep = |args: &[&str]| {
        let mut all = vec!["keep", "--scope", "demo"];
        all.extend_from_slice(args);
        let r = env.histor(&all);
        assert_eq!(r.code, 0, "{}", r.out());
    };
    keep(&["--repo", dir, &ga, "--as", "produced", "--work", &w]);

    // The forge replays A onto a moved main: L is a copy carrying A's trailer.
    git(&app, &["checkout", "-q", "main"]);
    commit(&app, "b.txt", "b\n", "main moves");
    git(&app, &["cherry-pick", &a]);
    let l = git(&app, &["rev-parse", "HEAD"]);
    let block = env.histor(&["trace", "--scope", "demo", &w, "--format", "pr"]);
    assert_eq!(block.code, 0, "{}", block.out());
    let pr = json!({
        "state": "MERGED", "body": String::from_utf8(block.stdout).unwrap(),
        "baseRefName": "main", "baseRefOid": base, "headRefName": "f",
        "headRefOid": a, "mergeCommit": {"oid": l},
    });
    let pull = env.dir.join("pull.json");
    fs::write(&pull, pr.to_string()).unwrap();
    keep(&[
        "pr:forge.example/acme/app#3",
        "--from-json",
        pull.to_str().unwrap(),
    ]);
    keep(&["--all"]);

    let gl = format!("git:sha1:{l}");
    let trace = || {
        env.histor(&["--json", "trace", "--scope", "demo", &gl])
            .json()
    };
    let absent = |t: &Value| -> Vec<String> {
        let mut v: Vec<String> = t["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["code"] == "review_absent")
            .map(|g| g["subject"].as_str().unwrap().to_string())
            .collect();
        v.sort();
        v
    };
    let t = trace();
    let produced = t["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["source"] == "produced-code" && r["subject"] == gl.as_str());
    assert!(produced, "keep --all holds the landed copy: {t}");
    let mut want = vec![format!("git:sha1:{a}"), gl.clone()];
    want.sort();
    assert_eq!(t["status"], "partial", "{t}");
    assert_eq!(absent(&t), want, "{t}");

    keep(&[
        "--repo", dir, &ga, "--as", "reviewed", "--review", "o/r/t/1", "--work", &w,
    ]);
    let t = trace();
    assert_eq!(t["status"], "complete", "{t}");
    assert!(absent(&t).is_empty(), "{t}");
}

/// §FS-trace.9 item 6 §FS-keep.7 item 1 §DF-carried-commit-is-graded-through-its-head:
/// a branch carries a work in two trailered commits P1 and P2. `keep --all`
/// holds both as `produced`, and P1 is graded through P2, whose bundle
/// carries it: `review_absent` for both while P2 is unreviewed, `complete`
/// once P2's review is recorded, so the reconcile never makes a reviewed
/// change's answer worse.
#[test]
fn an_intermediate_commit_is_graded_through_the_head_that_carries_it() {
    if !has_git() {
        return;
    }
    let env = Env::new("rv-carried");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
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
    let dir = app.to_str().unwrap();
    let r = env.histor(&["begin", "--scope", "demo", "--repo", dir]);
    assert_eq!(r.code, 0, "{}", r.out());
    let w = String::from_utf8(r.stdout).unwrap().trim().to_string();
    git(&app, &["checkout", "-q", "-b", "f"]);
    let p1 = commit(&app, "f.txt", "one\n", &format!("P1\n\nHistor-Work: {w}"));
    let p2 = commit(&app, "f.txt", "two\n", &format!("P2\n\nHistor-Work: {w}"));
    let g2 = format!("git:{p2}");
    let keep = |args: &[&str]| {
        let mut all = vec!["keep", "--scope", "demo"];
        all.extend_from_slice(args);
        let r = env.histor(&all);
        assert_eq!(r.code, 0, "{}", r.out());
    };
    keep(&["--repo", dir, &g2, "--as", "produced", "--work", &w]);
    keep(&["--all"]);

    let trace = || {
        env.histor(&["--json", "trace", "--scope", "demo", &w])
            .json()
    };
    let absent = |t: &Value| -> Vec<String> {
        let mut v: Vec<String> = t["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["code"] == "review_absent")
            .map(|g| g["subject"].as_str().unwrap().to_string())
            .collect();
        v.sort();
        v
    };
    let (s1, s2) = (format!("git:sha1:{p1}"), format!("git:sha1:{p2}"));
    let t = trace();
    let produced = t["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["source"] == "produced-code" && r["subject"] == s1.as_str());
    assert!(produced, "keep --all holds the intermediate commit: {t}");
    let mut want = vec![s1.clone(), s2.clone()];
    want.sort();
    assert_eq!(t["status"], "partial", "{t}");
    assert_eq!(absent(&t), want, "{t}");

    keep(&[
        "--repo", dir, &g2, "--as", "reviewed", "--review", "o/r/t/1", "--work", &w,
    ]);
    let t = trace();
    assert_eq!(t["status"], "complete", "{t}");
    assert!(absent(&t).is_empty(), "{t}");
    keep(&["--all"]);
    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &s1])
        .json();
    assert_eq!(t["status"], "complete", "{t}");
}

/// §FS-trace.9 item 6 §FS-restore.7 §DF-work-landing-is-graded-through-its-heads:
/// with no forge, a squash SQ of a reviewed head H is declared by
/// `link SQ W --as lands`. Holding SQ, which a keep of the base branch does,
/// grades it through W's heads: `complete` while every head of W is reviewed,
/// so holding the copy never makes the answer worse, and `review_absent` for
/// SQ once W has a head no review covers.
#[test]
fn a_copy_that_lands_a_work_is_graded_through_its_heads() {
    if !has_git() {
        return;
    }
    let env = Env::new("rv-work-landing");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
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
    let dir = app.to_str().unwrap();
    let run = |args: &[&str]| {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let r = env.histor(&all);
        assert_eq!(r.code, 0, "{}", r.out());
        r
    };
    let r = env.histor(&["begin", "--scope", "demo", "--repo", dir]);
    assert_eq!(r.code, 0, "{}", r.out());
    let w = String::from_utf8(r.stdout).unwrap().trim().to_string();
    git(&app, &["checkout", "-q", "-b", "f"]);
    let h = commit(&app, "f.txt", "one\n", "P1");
    let gh = format!("git:{h}");
    run(&["keep", "--scope", "demo", "--repo", dir, &gh, "--work", &w]);
    run(&[
        "keep", "--scope", "demo", "--repo", dir, &gh, "--as", "reviewed", "--review", "o/r/t/1",
        "--work", &w,
    ]);
    git(&app, &["checkout", "-q", "main"]);
    git(&app, &["merge", "-q", "--squash", "f"]);
    git(&app, &["commit", "-qm", "squash"]);
    let sq = String::from_utf8(
        Command::new("git")
            .args(["-C", dir, "rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();
    let gsq = format!("git:{sq}");
    run(&[
        "link", "--scope", "demo", "--repo", dir, &gsq, &w, "--as", "lands",
    ]);
    let trace = |q: &str| run(&["trace", "--scope", "demo", "--repo", dir, q]).json();
    assert_eq!(trace(&gsq)["status"], "complete");

    // The FS-restore.7 recovery step holds SQ as a produced revision.
    run(&["keep", "--scope", "demo", "--repo", dir, "main"]);
    let t = trace(&gsq);
    let held = t["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["source"] == "produced-code" && r["subject"] == format!("git:sha1:{sq}"));
    assert!(held, "the keep of main holds SQ: {t}");
    assert_eq!(t["status"], "complete", "{t}");
    assert_eq!(trace(&w)["status"], "complete");

    // A second head of W that no review covers leaves SQ uncovered too.
    git(&app, &["checkout", "-q", "f"]);
    let h2 = commit(&app, "g.txt", "two\n", "P2");
    let gh2 = format!("git:{h2}");
    run(&["keep", "--scope", "demo", "--repo", dir, &gh2, "--work", &w]);
    let t = trace(&gsq);
    let absent: BTreeSet<&str> = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["code"] == "review_absent")
        .filter_map(|g| g["subject"].as_str())
        .collect();
    let want = format!("git:sha1:{sq}");
    assert!(absent.contains(want.as_str()), "{t}");
}

/// §FS-revisions.1 item 2 §FS-trace.5 §DF-role-is-not-a-verdict: a review
/// recorded by role alone is listed with a `null` verdict, so the answer shows
/// the review happened without reading as approval; `reviewed-code` still
/// grades custody of the reviewed commit.
#[test]
fn a_review_recorded_by_role_has_no_verdict() {
    if !has_git() {
        return;
    }
    let env = Env::new("rv-verdict");
    let app = repo(&env.dir.join("app"), "sha1");
    let a = commit(&app, "r.txt", "reviewed\n", "A");
    let other = commit(&app, "r.txt", "other\n", "B");
    env.scope("demo", &[], &[&app], &[]);
    let dir = app.to_str().unwrap();
    let r = env.histor(&["begin", "--scope", "demo", "--repo", dir]);
    assert_eq!(r.code, 0, "{}", r.out());
    let w = String::from_utf8(r.stdout).unwrap().trim().to_string();
    let ga = format!("git:{a}");
    for extra in [
        &["--as", "produced"][..],
        &["--as", "reviewed", "--review", "o/r/t/1"],
    ] {
        let mut args = vec!["keep", "--scope", "demo", "--repo", dir, "--work", &w, &ga];
        args.extend_from_slice(extra);
        let r = env.histor(&args);
        assert_eq!(r.code, 0, "{}", r.out());
    }
    // Kept in its own call with no work, B is outside A's answer.
    let gb = format!("git:{other}");
    let r = env.histor(&[
        "keep", "--scope", "demo", "--repo", dir, &gb, "--as", "reviewed", "--review", "o/r/t/2",
    ]);
    assert_eq!(r.code, 0, "{}", r.out());

    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &w])
        .json();
    assert_eq!(
        t["reviews"],
        json!([{
            "review_id": "rhei:o/r/review/t/1",
            "reviewed_oid": format!("git:sha1:{a}"),
            "verdict": null,
            "landed_oid": null,
            "evidence": t["reviews"][0]["evidence"],
        }]),
        "{t}"
    );
    let text = env.histor(&["trace", "--scope", "demo", &w]);
    let line = format!("review rhei:o/r/review/t/1 null git:sha1:{}", &a[..12]);
    assert!(
        String::from_utf8_lossy(&text.stdout)
            .lines()
            .any(|l| l == line),
        "{}",
        text.out()
    );
}
