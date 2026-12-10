//! Revision custody: self-contained and thin bundles, roles, review-start
//! custody and atomic successors, idempotency, loss and pull requests.
//! §FS-keep §FS-revisions §DF-review-start-custody §DF-capture-identity

use std::fs;
use std::path::Path;

use crate::common::{head, read_record, Env};
use crate::fixture::{body, commit, git, has_git, object, repo, tree};

fn keep(env: &Env, args: &[&str]) -> crate::common::Run {
    let mut a = vec!["--json", "keep"];
    a.extend_from_slice(args);
    env.histor(&a)
}

/// Fetches a held bundle into a fresh repository and returns the tip it
/// names, proving the bytes alone restore the revision.
fn unbundle(env: &Env, bytes: &[u8], format: &str, prerequisites_from: Option<&Path>) -> String {
    let dir = env
        .dir
        .join(format!("unbundle-{}", crate::common::sha256(bytes)));
    let b = env.dir.join("x.bundle");
    fs::write(&b, bytes).unwrap();
    git(
        &env.dir,
        &[
            "init",
            "-q",
            "--bare",
            &format!("--object-format={format}"),
            dir.to_str().unwrap(),
        ],
    );
    if let Some(src) = prerequisites_from {
        git(
            &dir,
            &["fetch", "-q", src.to_str().unwrap(), "main:refs/heads/base"],
        );
    }
    git(
        &dir,
        &[
            "fetch",
            "-q",
            b.to_str().unwrap(),
            "refs/histor/revision:refs/got",
        ],
    );
    git(&dir, &["rev-parse", "refs/got"])
}

/// §FS-cli.2 item 2 §FS-keep.2 item 5: a relative `--store` resolves against
/// the current directory, so a revision kept from inside the checkout through
/// a relative vault path is held, not refused over the bundle's alternates.
#[test]
fn a_relative_store_resolves_against_the_current_directory() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-rel-store");
    let app = repo(&env.dir.join("app"), "sha1");
    let a = commit(&app, "b.txt", "two\n", "second");
    env.scope("demo", &[], &[&app], &[]);
    let r = env.histor_in(
        &app,
        &[
            "--json",
            "keep",
            "--scope",
            "demo",
            "--store",
            "../data/histor/demo",
            "--repo",
            ".",
            &a,
        ],
        &[],
        b"",
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stdout));
    let v = r.json();
    assert_eq!(v["status"], "held");
    let rec = v["record"].as_str().unwrap();
    assert_eq!(head(&env.vault("demo")), rec);
    assert_eq!(
        body(&env, "demo", rec)["details"]["items"][0]["oid"],
        a.as_str()
    );
}

/// §FS-cli.2 item 2 §FS-privacy.2 item 2: `--store` naming another scope's
/// vault is `scope_mismatch`, exit 1, and appends nothing, so a mistyped
/// replica path never mixes two scopes; the scope's own vault through
/// `--store` still holds.
#[test]
fn a_store_of_another_scope_is_scope_mismatch_and_appends_nothing() {
    let env = Env::new("cap-store-mismatch");
    let (ra, rb) = (env.dir.join("ra"), env.dir.join("rb"));
    fs::create_dir_all(&ra).unwrap();
    fs::create_dir_all(&rb).unwrap();
    fs::write(ra.join("a.rhei.md"), "A\n").unwrap();
    fs::write(rb.join("b.rhei.md"), "B\n").unwrap();
    env.scope("sa", &[&ra], &[], &[]);
    env.scope("sb", &[&rb], &[], &[]);
    let vb = env.vault("sb");
    let before = head(&vb);
    let store = vb.to_str().unwrap();
    let keep = |scope: &str, root: &Path| {
        let root = root.to_str().unwrap();
        env.histor(&[
            "--offline",
            "--json",
            "keep",
            "--scope",
            scope,
            "--store",
            store,
            root,
        ])
    };

    let r = keep("sa", &ra);
    assert_eq!(r.code, 1, "{}", String::from_utf8_lossy(&r.stdout));
    assert_eq!(r.error()["code"], "scope_mismatch");
    assert!(r.stdout.is_empty());
    assert_eq!(head(&vb), before);

    let r = keep("sb", &rb);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "held");
}

/// §FS-keep.4 §FS-keep.9 §FS-revisions.6 §FS-append.3: a produced revision is
/// held self-contained, the source repository is untouched, and a repeat is
/// `noop` with the same receipt.
#[test]
fn a_revision_is_held_self_contained_and_a_repeat_is_noop() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-self");
    let app = repo(&env.dir.join("app"), "sha1");
    let a = commit(&app, "b.txt", "two\n", "second");
    env.scope("demo", &[], &[&app], &[]);
    let refs_before = git(&app, &["for-each-ref"]);
    let r = keep(&env, &["--repo", app.to_str().unwrap(), "HEAD"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held");
    assert_eq!(v["receipt"], v["record"]);
    let target = format!("git:sha1:{a}");
    assert_eq!(v["items"][0]["target"], target.as_str());
    assert_eq!(v["items"][0]["dependencies"], serde_json::json!([]));
    assert_eq!(
        git(&app, &["for-each-ref"]),
        refs_before,
        "source refs untouched"
    );
    let rec = v["record"].as_str().unwrap();
    assert_eq!(read_record(&env.vault("demo"), rec)["kind"], "capture");
    let t = tree(&env, "demo", rec);
    assert_eq!(t.len(), 1);
    let key = env.repo_id("demo").replace(':', "-");
    assert_eq!(t[0].0, format!("{target}/{key}/bundle"));
    let bytes = object(&env, "demo", t[0].2.as_deref().unwrap());
    assert_eq!(unbundle(&env, &bytes, "sha1", None), a);
    let b = body(&env, "demo", rec);
    let item = &b["details"]["items"][0];
    assert_eq!(item["role"], "produced");
    assert_eq!(item["oid"], a.as_str());
    assert_eq!(item["prerequisites"], serde_json::json!([]));

    // The same question, by the same ref. §FS-revisions.7 item 2
    let again = keep(&env, &["--repo", app.to_str().unwrap(), "HEAD"]);
    assert_eq!(again.code, 0);
    let w = again.json();
    assert_eq!(w["status"], "noop");
    assert_eq!(w["record"], v["record"]);
    assert_eq!(w["receipt"], v["receipt"]);
    assert_eq!(head(&env.vault("demo")), rec);

    // Restore places the bundle by its repo-key and materializes the
    // revision from it. §FS-keep.9 item 3 §FS-restore.2
    let w = format!("histor:v1:{}", "c".repeat(32));
    let app_dir = app.to_str().unwrap();
    let worked = keep(&env, &["--repo", app_dir, &a, "--work", &w]);
    assert_eq!(
        worked.code,
        0,
        "{}",
        String::from_utf8_lossy(&worked.stderr)
    );
    let out = env.histor(&["restore", "--scope", "demo", &w, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
    let key = env.repo_id("demo").replace(':', "-");
    let dir = env.dir.join("out");
    let listing = fs::read_to_string(dir.join("manifest.json")).unwrap_or_default();
    assert!(dir.join(format!("bundles/{key}")).is_dir(), "{listing}");
    let restored = dir.join(format!("repo/{key}"));
    assert_eq!(git(&restored, &["cat-file", "-t", &a]), "commit");
}

/// §FS-keep.3: role options are checked before anything is read.
#[test]
fn role_options_are_usage_errors_when_misused() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-opts");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let repo = app.to_str().unwrap();
    for args in [
        &["--repo", repo, "HEAD", "--review", "o/r/t/1"][..],
        &[
            "--repo", repo, "HEAD", "--as", "reviewed", "--review", "o/r/t",
        ],
        &["--repo", repo, "HEAD", "HEAD~0", "--supersedes", "HEAD"],
        &[
            "--repo",
            repo,
            "HEAD",
            "--as",
            "reviewed",
            "--supersedes",
            "HEAD",
        ],
        &["HEAD"],
        &[
            "--repo",
            repo,
            "HEAD",
            "--require-held",
            "--allow-loss",
            "x",
        ],
        &["--all", "--dispose", repo],
        &["--all", "--dry-run", "--publish-witness"],
        &[
            "--publish-witness",
            "--work",
            "histor:v1:0123456789abcdef0123456789abcdef",
        ],
    ] {
        let r = keep(&env, args);
        assert_eq!(
            r.code,
            2,
            "{args:?}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert!(r.stdout.is_empty());
    }
}

/// §DF-review-start-custody: A is held as produced at review start, the
/// review is recorded for A after `HEAD` drifted, the rewrite C is kept with
/// its predecessor B in one append, and OLD equal to B is still captured as
/// superseded.
#[test]
fn review_start_drift_rewrite_and_old_equal_to_b() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-r2");
    let app = repo(&env.dir.join("app"), "sha1");
    let a = commit(&app, "b.txt", "two\n", "A");
    env.scope("demo", &[], &[&app], &[]);
    let repo = app.to_str().unwrap();
    let start = keep(&env, &["--repo", repo, &a, "--as", "produced"]);
    assert_eq!(start.json()["status"], "held");
    let b = commit(&app, "c.txt", "three\n", "B");
    let done = keep(
        &env,
        &[
            "--repo",
            repo,
            &a,
            "--as",
            "reviewed",
            "--review",
            "local/r1/t.1/1",
        ],
    );
    assert_eq!(done.code, 0, "{}", String::from_utf8_lossy(&done.stderr));
    let v = done.json();
    assert_eq!(v["items"][0]["target"], format!("git:sha1:{a}").as_str());
    let body_v = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(body_v["details"]["items"][0]["role"], "reviewed");
    assert_eq!(body_v["relations"][0]["type"], "reviews");
    assert_eq!(body_v["relations"][0]["from"], "rhei:local/r1/review/t.1/1");

    git(&app, &["commit", "-q", "--amend", "-m", "C"]);
    let c = git(&app, &["rev-parse", "HEAD"]);
    let rw = keep(&env, &["--repo", repo, &c, "--supersedes", &b]);
    assert_eq!(rw.code, 0, "{}", String::from_utf8_lossy(&rw.stderr));
    let v = rw.json();
    let targets: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    let mut want = vec![format!("git:sha1:{b}"), format!("git:sha1:{c}")];
    want.sort();
    assert_eq!(targets, want);
    let bv = body(&env, "demo", v["record"].as_str().unwrap());
    let rel = &bv["relations"][0];
    assert_eq!(rel["type"], "supersedes");
    assert_eq!(rel["from"], format!("git:sha1:{c}").as_str());
    assert_eq!(rel["to"], format!("git:sha1:{b}").as_str());

    let old = keep(&env, &["--repo", repo, &b, "--as", "superseded"]);
    assert_eq!(old.code, 0);
    let ov = old.json();
    // OLD equal to B is held superseded by the rewrite's record. §FS-keep.4
    assert_eq!(ov["status"], "noop", "OLD equal to B is still captured");
    assert_eq!(ov["receipt"], v["record"]);
    assert_eq!(ov["items"][0]["target"], format!("git:sha1:{b}").as_str());
}

/// §FS-keep.3 item 3 §FS-revisions.2 §DF-noop-rewrite-supersedes-nothing: a
/// revision never supersedes itself. When the rewrite was a no-op (a branch
/// already on its base, so C is B), `--supersedes` resolving to the target's
/// own commit, by any spelling, is the target's plain produced keep: exit 0,
/// no `superseded` item and no `supersedes` relation, so the review sequence
/// goes on to push.
#[test]
fn a_noop_rewrite_supersedes_nothing() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-self-sup");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let repo = app.to_str().unwrap();
    let c = git(&app, &["rev-parse", "HEAD"]);
    let full = format!("git:{c}");

    // C was never held: the keep holds it as produced, and nothing else.
    let first = keep(&env, &["--repo", repo, &full, "--supersedes", "HEAD"]);
    assert_eq!(first.code, 0, "{}", String::from_utf8_lossy(&first.stderr));
    let v = first.json();
    assert_eq!(v["status"], "held");
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    assert_eq!(v["items"][0]["target"], format!("git:sha1:{c}").as_str());
    let bv = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(bv["details"]["items"][0]["role"], "produced");
    let rels = bv["relations"].as_array().cloned().unwrap_or_default();
    assert!(
        rels.iter().all(|r| r["type"] != "supersedes"),
        "a revision does not supersede itself: {rels:?}"
    );

    // B was held as produced before the rebase: C = B is a noop.
    let before = head(&env.vault("demo"));
    let again = keep(&env, &["--repo", repo, &full, "--supersedes", &full]);
    assert_eq!(again.code, 0, "{}", String::from_utf8_lossy(&again.stderr));
    assert_eq!(again.json()["status"], "noop");
    assert_eq!(again.json()["receipt"], v["record"]);
    assert_eq!(head(&env.vault("demo")), before, "nothing was appended");
}

/// §DF-review-start-custody §FS-keep.5: a successor whose predecessor cannot
/// be held publishes nothing under `refuse`; under `warn` the revision is a
/// durable unheld observation with no receipt.
#[test]
fn an_atomic_successor_failure_publishes_nothing() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-atomic");
    let app = repo(&env.dir.join("app"), "sha1");
    let c = commit(&app, "b.txt", "two\n", "C");
    env.scope("demo", &[], &[&app], &[]);
    let repo = app.to_str().unwrap();
    let before = head(&env.vault("demo"));
    let missing = "1".repeat(40);
    let r = keep(&env, &["--repo", repo, &c, "--supersedes", &missing]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.is_empty());
    assert_eq!(r.error()["code"], "custody_refused");
    assert_eq!(head(&env.vault("demo")), before, "nothing was published");

    let loss = keep(&env, &["--repo", repo, &missing, "--allow-loss", "gone"]);
    assert_eq!(loss.code, 0, "{}", String::from_utf8_lossy(&loss.stderr));
    let v = loss.json();
    assert_eq!(v["status"], "loss");
    assert_eq!(v["receipt"], serde_json::Value::Null);
    let rec = read_record(&env.vault("demo"), v["record"].as_str().unwrap());
    assert_eq!(rec["kind"], "loss");

    let warn = Env::new("cap-warn");
    let app2 = crate::fixture::repo(&warn.dir.join("app"), "sha1");
    warn.scope(
        "demo",
        &[],
        &[&app2],
        &[("on_failure = \"refuse\"", "on_failure = \"warn\"")],
    );
    let r = keep(&warn, &["--repo", app2.to_str().unwrap(), &missing]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "unheld");
    assert_eq!(v["receipt"], serde_json::Value::Null);
    assert!(v["record"].is_string(), "a durable unheld observation");
    let strict = keep(
        &warn,
        &["--repo", app2.to_str().unwrap(), &missing, "--require-held"],
    );
    assert_eq!(strict.code, 1);
}

/// §FS-keep.5 §FS-keep.3 §FS-workspace.3: an explicit `--allow-loss`
/// replaces the scope's `warn` for that call, so a revision that cannot be
/// held is a `loss` record carrying the reason, as under `refuse`.
#[test]
fn allow_loss_overrides_warn() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-warn-loss");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope(
        "demo",
        &[],
        &[&app],
        &[("on_failure = \"refuse\"", "on_failure = \"warn\"")],
    );
    let missing = "1".repeat(40);
    let r = keep(
        &env,
        &[
            "--repo",
            app.to_str().unwrap(),
            &missing,
            "--allow-loss",
            "gone",
        ],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "loss");
    assert_eq!(v["receipt"], serde_json::Value::Null);
    let rec = v["record"].as_str().unwrap();
    assert_eq!(read_record(&env.vault("demo"), rec)["kind"], "loss");
    assert_eq!(body(&env, "demo", rec)["details"]["reason"], "gone");
}

/// §FS-keep.3 item 6 §FS-workspace.3 §DF-loss-is-a-gap: the `--allow-loss`
/// reason is the loss gap's detail, so an empty or whitespace-only REASON is
/// refused, exit 2, and nothing is appended.
#[test]
fn allow_loss_needs_a_reason() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-loss-reason");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let before = head(&env.vault("demo"));
    let missing = "1".repeat(40);
    let repo = app.to_str().unwrap();
    for reason in ["", "  "] {
        let r = keep(&env, &["--repo", repo, &missing, "--allow-loss", reason]);
        assert_eq!(r.code, 2, "{reason:?}");
        assert!(r.stdout.is_empty());
        assert_eq!(r.error()["code"], "usage");
        let dir = env.dir.to_str().unwrap();
        let d = keep(&env, &["--dispose", dir, "--allow-loss", reason]);
        assert_eq!(d.code, 2, "{reason:?}");
        assert_eq!(d.error()["code"], "usage");
    }
    assert_eq!(head(&env.vault("demo")), before, "nothing was appended");
}

/// §FS-hook.2 item 3, §FS-trace.9 items 2 and 8, §DF-unheld-is-reached: the
/// durable unheld observation `warn` records for a pushed-over head whose
/// objects are missing is reached through its item's target, so trace of
/// that head answers `partial`, showing its refs and the gap row, never
/// `no_record`. The same holds for a direct keep under `warn`.
#[test]
fn an_unheld_observation_answers_for_its_target() {
    if !has_git() {
        return;
    }
    let env = Env::new("unheld-reached");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope(
        "demo",
        &[],
        &[&app],
        &[("on_failure = \"refuse\"", "on_failure = \"warn\"")],
    );
    let local = git(&app, &["rev-parse", "HEAD"]);
    let trace = |sel: &str| {
        let t = env.histor(&["trace", "--scope", "demo", sel, "--json"]);
        assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
        t.json()
    };

    // A forced push over a remote head this clone never fetched.
    let theirs = "1".repeat(40);
    let stdin = format!("refs/heads/main {local} refs/heads/main {theirs}\n");
    let r = env.histor_in(
        &app,
        &["--json", "hook", "pre-push", "origin", "u"],
        &[],
        stdin.as_bytes(),
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "unheld");
    let sel = format!("git:sha1:{theirs}");
    let a = trace(&sel);
    assert_eq!(a["status"], "partial", "{a}");
    let node = a["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == sel);
    let refs = &node.expect("the revision node")["attributes"]["observed_on"];
    assert_eq!(refs, &serde_json::json!(["refs/heads/main"]), "{a}");
    let row = a["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["subject"] == sel && c["source"] == "superseded-code");
    let row = row.expect("the superseded-code row");
    assert_eq!(row["state"], "gap");
    assert_eq!(
        row["reason"],
        format!("the repository does not have {theirs}")
    );
    let codes: Vec<&str> = a["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|g| g["code"].as_str())
        .collect();
    assert_eq!(codes, ["work_unknown"], "{a}");

    // A direct keep of a revision the repository lacks, under warn.
    let lacked = "2".repeat(40);
    let r = keep(&env, &["--repo", app.to_str().unwrap(), &lacked]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "unheld");
    let a = trace(&format!("git:sha1:{lacked}"));
    assert_eq!(a["status"], "partial", "{a}");

    // Nothing held matches a third oid: that alone is no_record.
    let a = trace(&format!("git:sha1:{}", "3".repeat(40)));
    assert_eq!(a["status"], "no_record", "{a}");
}

/// §FS-hook.2 item 3, §FS-output.5: a pre-push refusal over a remote head
/// the repository lacks names the way past it, fetching the remote or
/// setting `on_failure = "warn"`. §FS-trace.9 item 7: the `work_unknown`
/// detail for the unheld observation `warn` then records does not call a
/// record that holds nothing held.
#[test]
fn a_pre_push_refusal_names_the_way_past_it() {
    if !has_git() {
        return;
    }
    let env = Env::new("push-way-past");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let local = git(&app, &["rev-parse", "HEAD"]);
    let theirs = "1".repeat(40);
    let stdin = format!("refs/heads/main {local} refs/heads/main {theirs}\n");
    let push = || {
        let args = ["--json", "hook", "pre-push", "upstream", "u"];
        env.histor_in(&app, &args, &[], stdin.as_bytes())
    };

    let r = push();
    assert_eq!(r.code, 1, "{}", String::from_utf8_lossy(&r.stderr));
    let e = r.error();
    assert_eq!(e["code"], "custody_refused");
    let detail = e["detail"].as_str().unwrap();
    assert!(detail.contains(&theirs), "{detail}");
    assert!(detail.contains("fetch upstream"), "{detail}");
    assert!(detail.contains("on_failure = \"warn\""), "{detail}");

    let file = env.scope_file("demo");
    let text = std::fs::read_to_string(&file).unwrap();
    let warned = text.replace("on_failure = \"refuse\"", "on_failure = \"warn\"");
    std::fs::write(&file, warned).unwrap();
    let r = push();
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "unheld");
    let sel = format!("git:sha1:{theirs}");
    let t = env.histor(&["trace", "--scope", "demo", &sel, "--json"]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
    let a = t.json();
    assert_eq!(a["status"], "partial", "{a}");
    let gap = &a["gaps"].as_array().unwrap()[0];
    assert_eq!(gap["code"], "work_unknown", "{a}");
    let d = gap["detail"].as_str().unwrap();
    assert!(
        !d.contains("held"),
        "an unheld observation is not held: {d}"
    );
}

/// §FS-revisions.4 item 6 §DF-shallow-history-is-missing: a shallow clone
/// lacks the history below its cut, so a revision whose bundle reaches it is
/// missing: refused, naming the cut and `git fetch --unshallow`, and under
/// `warn` a durable unheld observation, by keep and by the pre-push hook,
/// which therefore lets the push through.
#[test]
fn a_revision_below_a_shallow_cut_is_missing() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-cut");
    let app = repo(&env.dir.join("app"), "sha1");
    commit(&app, "b.txt", "two\n", "second");
    commit(&app, "c.txt", "three\n", "third");
    let url = format!("file://{}", app.display());
    let cut = env.dir.join("cut");
    git(
        &env.dir,
        &["clone", "-q", "--depth", "2", &url, cut.to_str().unwrap()],
    );
    let at = git(&cut, &["rev-parse", "HEAD~1"]);
    let tip = git(&cut, &["rev-parse", "HEAD"]);
    env.scope("demo", &[], &[&cut], &[]);
    let repo = cut.to_str().unwrap();
    let before = head(&env.vault("demo"));

    let r = keep(&env, &["--repo", repo, "HEAD"]);
    assert_eq!(r.code, 1, "{}", r.out());
    let e = r.error();
    assert_eq!(e["code"], "custody_refused");
    let detail = e["detail"].as_str().unwrap();
    assert!(detail.contains(&format!("shallow at {at}")), "{detail}");
    assert!(detail.contains("git fetch --unshallow"), "{detail}");
    assert_eq!(head(&env.vault("demo")), before, "nothing was published");

    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let warned = text.replace("on_failure = \"refuse\"", "on_failure = \"warn\"");
    fs::write(&file, warned).unwrap();
    let r = keep(&env, &["--repo", repo, "HEAD"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "unheld", "{v}");
    assert_eq!(v["receipt"], serde_json::Value::Null);

    git(
        &cut,
        &[
            "commit",
            "-q",
            "--amend",
            "--allow-empty",
            "-m",
            "rewritten",
        ],
    );
    let local = git(&cut, &["rev-parse", "HEAD"]);
    let stdin = format!("refs/heads/main {local} refs/heads/main {tip}\n");
    let args = ["--json", "hook", "pre-push", "origin", "u"];
    let r = env.histor_in(&cut, &args, &[], stdin.as_bytes());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "unheld");
}

/// §FS-hook.2 item 5 §DF-push-unreadable-scope: a scope file that cannot be
/// loaded may enroll the repository, so a push that replaces a remote head
/// stops with that scope's refusal, naming the way past, and keeps nothing;
/// a fast-forward still passes, and once the file loads the head is kept.
#[test]
fn a_push_that_replaces_a_head_stops_while_a_scope_file_cannot_be_loaded() {
    if !has_git() {
        return;
    }
    let env = Env::new("push-unreadable");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let vault = env.vault("demo");
    let first = git(&app, &["rev-parse", "HEAD"]);
    let second = commit(&app, "b.txt", "two\n", "second");
    git(&app, &["commit", "-q", "--amend", "-m", "rewritten"]);
    let local = git(&app, &["rev-parse", "HEAD"]);
    let push = |remote: &str| {
        let stdin = format!("refs/heads/main {local} refs/heads/main {remote}\n");
        let args = ["--json", "hook", "pre-push", "origin", "u"];
        env.histor_in(&app, &args, &[], stdin.as_bytes())
    };
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{text}on_failur = \"refuse\"\n")).unwrap();
    let before = head(&vault);

    let r = push(&second);
    assert_eq!(r.code, 2, "{}", r.out());
    assert!(r.stdout.is_empty());
    let e = r.error();
    assert_eq!(
        (e["operation"].as_str(), e["code"].as_str()),
        (Some("hook"), Some("usage"))
    );
    let detail = e["detail"].as_str().unwrap();
    assert!(detail.contains("scope file demo"), "{detail}");
    assert!(detail.contains("push again"), "{detail}");
    assert_eq!(head(&vault), before, "nothing kept");

    let r = push(&first);
    assert_eq!(
        (r.code, r.stdout.len(), r.stderr.len()),
        (0, 0, 0),
        "a fast-forward"
    );

    fs::write(&file, text).unwrap();
    let r = push(&second);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "held");
}

/// §FS-hook.2 item 1, §DF-push-any-object: a remote head that does not peel
/// to a commit, an annotated tag on a blob or a tree, is kept as the object
/// the remote named when the repository has it, never refused as missing.
#[test]
fn a_pushed_head_that_is_no_commit_is_kept_as_itself() {
    if !has_git() {
        return;
    }
    let env = Env::new("push-any-object");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let local = git(&app, &["rev-parse", "HEAD"]);
    let file = env.dir.join("key.txt");
    fs::write(&file, "key\n").unwrap();
    let blob = git(&app, &["hash-object", "-w", file.to_str().unwrap()]);
    git(&app, &["tag", "-a", "key", "-m", "key", &blob]);
    let tag = git(&app, &["rev-parse", "refs/tags/key"]);
    let tree = git(&app, &["rev-parse", "HEAD^{tree}"]);
    let zero = "0".repeat(40);
    let stdin = format!(
        "(delete) {zero} refs/tags/key {tag}\n\
         refs/heads/main {local} refs/heads/snapshot {tree}\n"
    );
    let r = env.histor_in(
        &app,
        &["--json", "hook", "pre-push", "origin", "u"],
        &[],
        stdin.as_bytes(),
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held", "{v}");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    for (oid, on) in [(&tag, "refs/tags/key"), (&tree, "refs/heads/snapshot")] {
        let sel = format!("git:sha1:{oid}");
        let items = v["items"].as_array().unwrap();
        assert!(items.iter().any(|i| i["target"] == sel.as_str()), "{v}");
        let seen = &b["details"]["attributes"][sel.as_str()]["observed_on"];
        assert_eq!(seen, &serde_json::json!([on]), "{b}");
    }
}

/// §FS-revisions.5 §FS-revisions.6: under `bundle = "thin"` a branch depends
/// on the custodian's base, a revision at the custodian's tip holds no
/// bundle unless it is an annotated tag, and a revision with no merge base
/// falls back to self-contained.
#[test]
fn thin_bundles_depend_on_the_custodian_base() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-thin");
    let app = repo(&env.dir.join("app"), "sha1");
    let m = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "feature"]);
    let f = commit(&app, "f.txt", "feature\n", "F");
    git(&app, &["checkout", "-q", "--orphan", "lonely"]);
    let o = commit(&app, "o.txt", "orphan\n", "O");
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace("bundle     = \"self-contained\"", "bundle     = \"thin\"")
        .replace("custodians = []", "custodians = [\"origin\"]");
    let text = format!(
        "{text}\n[custodians.origin]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\n"
    );
    fs::write(&file, text).unwrap();
    let repo = app.to_str().unwrap();

    let r = keep(&env, &["--repo", repo, &f]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held_dependent");
    assert_eq!(v["receipt"], v["record"]);
    let dep = &v["items"][0]["dependencies"][0];
    assert_eq!(dep["custodian"], "origin");
    assert_eq!(dep["repository"], id.as_str());
    assert_eq!(dep["base"], format!("git:sha1:{m}").as_str());
    let rec = v["record"].as_str().unwrap();
    let bv = body(&env, "demo", rec);
    assert_eq!(
        bv["details"]["items"][0]["prerequisites"],
        serde_json::json!([m])
    );
    let t = tree(&env, "demo", rec);
    let bytes = object(&env, "demo", t[0].2.as_deref().unwrap());
    assert_eq!(unbundle(&env, &bytes, "sha1", Some(&app)), f);

    let zero = keep(&env, &["--repo", repo, &m]);
    let z = zero.json();
    assert_eq!(z["status"], "held_dependent");
    assert_eq!(
        z["items"][0]["tree"],
        serde_json::Value::Null,
        "no bundle at zero distance"
    );

    // §FS-revisions.4 item 4: a tag at zero distance is still its own delta.
    git(&app, &["tag", "-a", "t0", "-m", "tagged", &m]);
    let t0 = git(&app, &["rev-parse", "t0"]);
    let tagged = keep(&env, &["--repo", repo, &t0]);
    assert_eq!(
        tagged.code,
        0,
        "{}",
        String::from_utf8_lossy(&tagged.stderr)
    );
    let tv = tagged.json();
    assert_eq!(tv["items"][0]["target"], format!("git:sha1:{t0}").as_str());
    let t = tree(&env, "demo", tv["record"].as_str().unwrap());
    let bytes = object(&env, "demo", t[0].2.as_deref().unwrap());
    assert_eq!(unbundle(&env, &bytes, "sha1", Some(&app)), t0);

    let orphan = keep(&env, &["--repo", repo, &o]);
    let ov = orphan.json();
    assert_eq!(ov["status"], "held", "orphan fallback is self-contained");
    assert_eq!(ov["items"][0]["dependencies"], serde_json::json!([]));
}

/// §FS-revisions.5 item 1 §DF-custodian-tips: a custodian with a `locator`
/// is read there, never in the checkout. A local `main` ahead of the
/// custodian does not become the base, so the custodian alone supplies the
/// prerequisite; an unreachable custodian makes the bundle self-contained.
#[test]
fn custodian_tips_are_read_at_the_locator() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-locator");
    let app = repo(&env.dir.join("app"), "sha1");
    let m = git(&app, &["rev-parse", "HEAD"]);
    let cust = env.dir.join("cust.git");
    git(
        &env.dir,
        &["clone", "-q", "--bare", app.to_str().unwrap(), "cust.git"],
    );
    commit(&app, "u.txt", "unpushed\n", "U");
    git(&app, &["checkout", "-q", "-b", "f"]);
    let f = commit(&app, "f.txt", "feature\n", "F");
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let file = env.scope_file("demo");
    let thin = fs::read_to_string(&file)
        .unwrap()
        .replace("bundle     = \"self-contained\"", "bundle     = \"thin\"")
        .replace("custodians = []", "custodians = [\"m\"]");
    let declare = |locator: &Path| {
        let text = format!(
            "{thin}\n[custodians.m]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\nlocator = \"{}\"\n",
            locator.display()
        );
        fs::write(&file, text).unwrap();
    };
    let repo = app.to_str().unwrap();

    declare(&cust);
    let r = keep(&env, &["--repo", repo, &f]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held_dependent");
    let dep = &v["items"][0]["dependencies"][0];
    assert_eq!(dep["base"], format!("git:sha1:{m}").as_str());
    let rec = v["record"].as_str().unwrap();
    let t = tree(&env, "demo", rec);
    let bytes = object(&env, "demo", t[0].2.as_deref().unwrap());
    assert_eq!(unbundle(&env, &bytes, "sha1", Some(&cust)), f);

    declare(&env.dir.join("gone.git"));
    let g = commit(&app, "g.txt", "more\n", "G");
    let r = keep(&env, &["--repo", repo, &g]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(
        v["status"], "held",
        "an unreachable custodian holds no base"
    );
    assert_eq!(v["items"][0]["dependencies"], serde_json::json!([]));
}

/// §FS-keep.7 item 1: `keep --all` records an observation of each declared
/// custodian ref, even when the custodian is the scope's only target: a
/// record without items, status `unheld` and receipt `null`
/// (§FS-output.3 item 2), that a repeat at the same tips reuses and a moved
/// tip supersedes.
#[test]
fn keep_all_observes_the_custodian_refs() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-all-custodian");
    let app = repo(&env.dir.join("app"), "sha1");
    let m = git(&app, &["rev-parse", "HEAD"]);
    let cust = env.dir.join("cust.git");
    git(
        &env.dir,
        &["clone", "-q", "--bare", app.to_str().unwrap(), "cust.git"],
    );
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace("bundle     = \"self-contained\"", "bundle     = \"thin\"")
        .replace("custodians = []", "custodians = [\"m\"]");
    fs::write(
        &file,
        format!(
            "{text}\n[custodians.m]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\nlocator = \"{}\"\n",
            cust.display()
        ),
    )
    .unwrap();
    let all = || env.histor(&["--json", "--scope", "demo", "keep", "--all"]);

    let r = all();
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "unheld", "a record that holds no bytes: {v}");
    assert_eq!(v["items"], serde_json::json!([]));
    assert_eq!(v["receipt"], serde_json::Value::Null, "no item, no custody");
    let rec = v["record"].as_str().unwrap().to_string();
    let refs = &body(&env, "demo", &rec)["details"]["custodian_refs"];
    assert_eq!(
        refs,
        &serde_json::json!([{
            "custodian": "m", "repository": id, "ref": "refs/heads/main", "oid": m,
        }])
    );

    let v = all().json();
    assert_eq!(
        v["status"], "noop",
        "the same tips are the same observation"
    );
    assert_eq!(v["record"], rec.as_str());

    let n = commit(&app, "n.txt", "next\n", "N");
    git(&app, &["push", "-q", cust.to_str().unwrap(), "HEAD:main"]);
    let v = all().json();
    assert_eq!(v["status"], "unheld");
    let next = v["record"].as_str().unwrap();
    assert_ne!(next, rec, "a moved tip is a new observation");
    assert_eq!(
        body(&env, "demo", next)["details"]["custodian_refs"][0]["oid"],
        n
    );
}

/// §FS-scope-file.5 item 4 §FS-init.1 item 3: init reads no remote, so an
/// enrolled repository whose origin is the forge declares no alias; keeping
/// its pull request refuses, naming the forge repository and the `aliases`
/// key that declares it, and once the alias is declared the same keep holds.
#[test]
fn an_undeclared_forge_repository_is_named_with_its_aliases_key() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-pr-alias");
    let app = repo(&env.dir.join("app"), "sha1");
    git(
        &app,
        &["remote", "add", "origin", "https://forge.example/acme/app"],
    );
    env.scope("demo", &[], &[&app], &[]);
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("aliases       = []"), "{text}");
    let json = env.dir.join("pull.json");
    fs::write(&json, r#"{"state":"OPEN"}"#).unwrap();
    let target = "pr:forge.example/acme/app#1";
    let args = [
        "--scope",
        "demo",
        target,
        "--from-json",
        json.to_str().unwrap(),
    ];
    let r = keep(&env, &args);
    assert_eq!(r.code, 1);
    assert!(r.stdout.is_empty());
    let e = r.error();
    assert_eq!(e["code"], "ownership_unknown");
    assert_eq!(
        e["detail"],
        "no authorized scope declares forge.example/acme/app: add \"forge.example/acme/app\" \
         to the aliases of its [repositories.<name>] block in the scope file"
    );
    assert_eq!(e["candidates"], serde_json::json!([]));
    fs::write(
        &file,
        text.replacen(
            "aliases       = []",
            "aliases       = [\"forge.example/acme/app\"]",
            1,
        ),
    )
    .unwrap();
    let held = keep(&env, &args);
    assert_eq!(held.code, 0, "{}", String::from_utf8_lossy(&held.stderr));
    assert_eq!(held.json()["items"][0]["target"], target);
}

/// §FS-restore.5 §FS-revisions.5 §DF-thin-bundles: a commit held at zero
/// distance has no bundle, so its own oid is the prerequisite. Without a
/// code base restore refuses `bytes_missing`; `--allow-partial` reports the
/// gap and an unmaterialized repository row; a code base supplies the commit
/// into `repo/<repo-key>/`, named `refs/bases/<oid>`.
#[test]
fn a_zero_distance_revision_restores_from_its_code_base() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-zero");
    let app = repo(&env.dir.join("app"), "sha1");
    let m = git(&app, &["rev-parse", "HEAD"]);
    commit(&app, "n.txt", "next\n", "N");
    let cust = env.dir.join("cust.git");
    let app_dir = app.to_str().unwrap();
    git(&env.dir, &["clone", "-q", "--bare", app_dir, "cust.git"]);
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let key = id.replace(':', "-");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace("bundle     = \"self-contained\"", "bundle     = \"thin\"")
        .replace("custodians = []", "custodians = [\"m\"]");
    let text = format!(
        "{text}\n[custodians.m]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\nlocator = \"{}\"\n",
        cust.display()
    );
    fs::write(&file, text).unwrap();
    let w = format!("histor:v1:{}", "d".repeat(32));
    let k = keep(&env, &["--repo", app_dir, &m, "--work", &w]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    assert_eq!(k.json()["items"][0]["tree"], serde_json::Value::Null);

    let restore = |to: &str, extra: &[&str]| {
        let mut a = vec!["--json", "restore", "--scope", "demo", &w, "--to", to];
        a.extend_from_slice(extra);
        env.histor(&a)
    };
    let refused = restore("r1", &[]);
    assert_eq!(
        refused.code,
        1,
        "{}",
        String::from_utf8_lossy(&refused.stdout)
    );
    assert!(!env.dir.join("r1").exists(), "nothing is published");

    let partial = restore("r2", &["--allow-partial"]);
    assert_eq!(
        partial.code,
        0,
        "{}",
        String::from_utf8_lossy(&partial.stderr)
    );
    let mf: serde_json::Value =
        serde_json::from_slice(&fs::read(env.dir.join("r2/manifest.json")).unwrap()).unwrap();
    let target = format!("git:sha1:{m}");
    assert_eq!(mf["gaps"][0]["subject"], target.as_str(), "{mf}");
    assert_eq!(mf["gaps"][0]["code"], "missing_required");
    let row = &mf["repositories"][0];
    assert_eq!(row["repo_key"], key.as_str());
    assert_eq!(row["bundles"], serde_json::json!([]));
    assert_eq!(row["prerequisites"], serde_json::json!([target]));
    assert_eq!(row["materialized"], false);

    let based = restore("r3", &["--code-base", cust.to_str().unwrap()]);
    assert_eq!(based.code, 0, "{}", String::from_utf8_lossy(&based.stderr));
    assert_eq!(based.json()["items"][0]["status"], "held_dependent");
    let restored = env.dir.join(format!("r3/repo/{key}"));
    let named = format!("refs/bases/{m}");
    assert_eq!(git(&restored, &["rev-parse", &named]), m);
}

/// §FS-restore.5 §DF-shallow-code-base: a shallow clone of the custodian
/// that holds a bundle's base supplies it like a full clone. Restore fetches
/// the base into `repo/<repo-key>/`, which is then shallow at that base, and
/// unbundles the thin bundle on top of it.
#[test]
fn a_shallow_code_base_supplies_the_base_it_holds() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-shallow-base");
    let app = repo(&env.dir.join("app"), "sha1");
    commit(&app, "b.txt", "base\n", "B");
    let b = git(&app, &["rev-parse", "HEAD"]);
    let cust = env.dir.join("cust.git");
    let app_dir = app.to_str().unwrap();
    git(&env.dir, &["clone", "-q", "--bare", app_dir, "cust.git"]);
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let key = id.replace(':', "-");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace("bundle     = \"self-contained\"", "bundle     = \"thin\"")
        .replace("custodians = []", "custodians = [\"m\"]");
    let text = format!(
        "{text}\n[custodians.m]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\nlocator = \"{}\"\n",
        cust.display()
    );
    fs::write(&file, text).unwrap();
    git(&app, &["checkout", "-qb", "f"]);
    commit(&app, "b.txt", "branch\n", "X");
    let x = git(&app, &["rev-parse", "HEAD"]);
    let k = keep(&env, &["--scope", "demo", "--repo", app_dir, &x]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    assert_eq!(k.json()["items"][0]["status"], "held_dependent");

    let url = format!("file://{}", cust.display());
    git(
        &env.dir,
        &["clone", "-q", "--bare", "--depth", "1", &url, "shallow.git"],
    );
    let shallow = env.dir.join("shallow.git");
    assert!(shallow.join("shallow").exists(), "the clone is shallow");
    let target = format!("git:sha1:{x}");
    let r = env.histor(&[
        "--json",
        "restore",
        "--scope",
        "demo",
        &target,
        "--to",
        "out",
        "--code-base",
        shallow.to_str().unwrap(),
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stdout));
    let restored = env.dir.join(format!("out/repo/{key}"));
    assert_eq!(
        git(&restored, &["rev-parse", &format!("refs/bases/{b}")]),
        b
    );
    assert_eq!(
        git(&restored, &["rev-parse", &format!("{x}^{{commit}}")]),
        x
    );
    assert_eq!(git(&restored, &["rev-parse", &format!("{x}^")]), b);
}

/// §FS-verify.2 item 3 §FS-verify.3 §FS-restore.5 §FS-revisions.5: a commit
/// held at zero distance has no bundle, so its own oid is a prerequisite that
/// verify checks as restore reads it: unchecked without a code base,
/// `dependency_missing` against an inadequate one, `ok` against one holding
/// it. A selector that verifies `ok` never restores into a missing commit.
#[test]
fn verify_checks_a_zero_distance_commit_against_the_code_base() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-zero-verify");
    let app = repo(&env.dir.join("app"), "sha1");
    let m = git(&app, &["rev-parse", "HEAD"]);
    let cust = env.dir.join("cust.git");
    let app_dir = app.to_str().unwrap();
    git(&env.dir, &["clone", "-q", "--bare", app_dir, "cust.git"]);
    git(&env.dir, &["init", "-q", "--bare", "empty.git"]);
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace("bundle     = \"self-contained\"", "bundle     = \"thin\"")
        .replace("custodians = []", "custodians = [\"m\"]");
    let text = format!(
        "{text}\n[custodians.m]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\nlocator = \"{}\"\n",
        cust.display()
    );
    fs::write(&file, text).unwrap();
    let k = keep(&env, &["--repo", app_dir, "main"]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    assert_eq!(k.json()["status"], "held_dependent");
    assert_eq!(k.json()["items"][0]["tree"], serde_json::Value::Null);

    let target = format!("git:sha1:{m}");
    let empty = env.dir.join("empty.git");
    let verify = |selector: Option<&str>, code_base: Option<&Path>| {
        let mut a = vec!["--json", "verify", "--scope", "demo"];
        a.extend(selector);
        if let Some(cb) = code_base {
            a.extend(["--code-base", cb.to_str().unwrap()]);
        }
        let r = env.histor(&a);
        let doc = r.json();
        let found: Vec<(String, String)> = doc["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f["code"].as_str().unwrap().to_string(),
                    f["detail"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        (r.code, doc["status"].as_str().unwrap().to_string(), found)
    };
    let names = |found: &[(String, String)], code: &str| {
        found
            .iter()
            .any(|(c, d)| c == code && d.starts_with(target.as_str()))
    };

    let (code, status, found) = verify(Some(&target), None);
    assert_eq!((code, status.as_str()), (0, "ok"), "{found:?}");
    assert!(names(&found, "external_dependency_unchecked"), "{found:?}");

    for selector in [Some(target.as_str()), None] {
        let (code, status, found) = verify(selector, Some(&empty));
        assert_eq!((code, status.as_str()), (1, "failed"), "{found:?}");
        assert!(names(&found, "dependency_missing"), "{found:?}");
    }
    let refused = env.histor(&[
        "--json",
        "restore",
        "--scope",
        "demo",
        &target,
        "--to",
        "r1",
        "--code-base",
        empty.to_str().unwrap(),
    ]);
    assert_eq!(refused.code, 1, "verify and restore agree");

    let (code, status, found) = verify(Some(&target), Some(&cust));
    assert_eq!((code, status.as_str()), (0, "ok"), "{found:?}");
    assert!(found.is_empty(), "{found:?}");
}

/// §FS-trace.9 item 2 §FS-log.1 §FS-restore.7 §DF-zero-distance-is-reached:
/// the documented `keep --repo CHECKOUT main` after the merge, with no
/// work, holds the landed commit at zero distance, so its record has no tree
/// entry. Its held item still reaches it: trace answers `partial` with
/// `work_unknown`, log lists the record, and restore with a code base writes
/// the commit into `repo/<repo-key>/` as `refs/bases/<oid>`.
#[test]
fn a_zero_distance_keep_without_a_work_is_reached_through_its_item() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-zero-nowork");
    let app = repo(&env.dir.join("app"), "sha1");
    let m = git(&app, &["rev-parse", "HEAD"]);
    let cust = env.dir.join("cust.git");
    let app_dir = app.to_str().unwrap();
    git(&env.dir, &["clone", "-q", "--bare", app_dir, "cust.git"]);
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let key = id.replace(':', "-");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace("bundle     = \"self-contained\"", "bundle     = \"thin\"")
        .replace("custodians = []", "custodians = [\"m\"]");
    let text = format!(
        "{text}\n[custodians.m]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\nlocator = \"{}\"\n",
        cust.display()
    );
    fs::write(&file, text).unwrap();
    let k = keep(&env, &["--scope", "demo", "--repo", app_dir, "main"]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let k = k.json();
    assert_eq!(k["items"][0]["status"], "held_dependent", "{k}");
    assert_eq!(k["items"][0]["tree"], serde_json::Value::Null, "{k}");
    let rec = k["record"].as_str().unwrap().to_string();
    assert_eq!(k["receipt"], rec.as_str());

    let target = format!("git:sha1:{m}");
    let t = env.histor(&["--json", "trace", "--scope", "demo", &target]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
    let t = t.json();
    assert_eq!(t["status"], "partial", "{t}");
    let codes: Vec<&serde_json::Value> = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| &g["code"])
        .collect();
    assert!(codes.contains(&&serde_json::json!("work_unknown")), "{t}");
    assert!(!codes.contains(&&serde_json::json!("cause_unknown")), "{t}");

    let log = env.histor(&["--json", "log", "--scope", "demo", &target]);
    assert_eq!(log.code, 0, "{}", String::from_utf8_lossy(&log.stderr));
    let rows: Vec<serde_json::Value> = log.json()["records"].as_array().unwrap().clone();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["record"], rec.as_str());

    let r = env.histor(&[
        "--json",
        "restore",
        "--scope",
        "demo",
        &target,
        "--to",
        "out",
        "--code-base",
        cust.to_str().unwrap(),
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stdout));
    assert_eq!(r.json()["items"][0]["status"], "held_dependent");
    let restored = env.dir.join(format!("out/repo/{key}"));
    assert_eq!(
        git(&restored, &["rev-parse", &format!("refs/bases/{m}")]),
        m
    );
}

/// §FS-restore.5 §FS-restore.2 item 5 §DF-thin-bundles: `--allow-partial`
/// exports what is available. A self-contained bundle materializes
/// `repo/<repo-key>/` although another bundle of the same repository lacks
/// a base the self-contained one does not carry; only that bundle has a gap.
#[test]
fn a_restorable_bundle_materializes_beside_one_missing_its_base() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-partial-repo");
    let app = repo(&env.dir.join("app"), "sha1");
    commit(&app, "m.txt", "m\n", "M");
    let cust = env.dir.join("cust.git");
    let app_dir = app.to_str().unwrap();
    git(&env.dir, &["clone", "-q", "--bare", app_dir, "cust.git"]);
    git(&app, &["checkout", "-q", "-b", "f"]);
    let x = commit(&app, "x.txt", "x\n", "X");
    git(&app, &["checkout", "-q", "-b", "g", "main~1"]);
    let y = commit(&app, "y.txt", "y\n", "Y");
    env.scope("demo", &[], &[&app], &[]);
    let id = env.repo_id("demo");
    let key = id.replace(':', "-");
    let file = env.scope_file("demo");
    let thin = fs::read_to_string(&file)
        .unwrap()
        .replace("bundle     = \"self-contained\"", "bundle     = \"thin\"")
        .replace("custodians = []", "custodians = [\"m\"]");
    let declare = |locator: &Path| {
        let text = format!(
            "{thin}\n[custodians.m]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\nlocator = \"{}\"\n",
            locator.display()
        );
        fs::write(&file, text).unwrap();
    };
    let w = format!("histor:v1:{}", "e".repeat(32));
    declare(&cust);
    let kx = keep(&env, &["--repo", app_dir, &x, "--work", &w]);
    assert_eq!(kx.json()["items"][0]["status"], "held_dependent");
    declare(&env.dir.join("gone.git"));
    let ky = keep(&env, &["--repo", app_dir, &y, "--work", &w]);
    assert_eq!(ky.json()["items"][0]["status"], "held");

    let r = env.histor(&[
        "--json",
        "restore",
        "--scope",
        "demo",
        &w,
        "--to",
        "out",
        "--allow-partial",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let mf: serde_json::Value =
        serde_json::from_slice(&fs::read(env.dir.join("out/manifest.json")).unwrap()).unwrap();
    let gaps = mf["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 1, "{mf}");
    assert_eq!(gaps[0]["code"], "missing_required");
    assert_eq!(mf["repositories"][0]["materialized"], true, "{mf}");
    let restored = env.dir.join(format!("out/repo/{key}"));
    let spec = format!("{y}^{{commit}}");
    assert_eq!(git(&restored, &["rev-parse", "--verify", &spec]), y);
    let absent = std::process::Command::new("git")
        .arg("-C")
        .arg(&restored)
        .args(["cat-file", "-e", &format!("{x}^{{commit}}")])
        .status()
        .unwrap();
    assert!(!absent.success(), "X needs the missing base");
}

/// §FS-restore.5 §FS-restore.1 item 3 §FS-output.3 items 2 and 4
/// §DF-unheld-revision-restore: a revision that was only linked is reached,
/// but no record holds its bytes. Restore refuses `bytes_missing`;
/// `--allow-partial` reports a gap with the revision as subject, an `unheld`
/// item and a `null` receipt, never `held`.
#[test]
fn a_linked_but_unheld_revision_is_a_gap_not_a_receipt() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-linked");
    let app = repo(&env.dir.join("app"), "sha1");
    let s = git(&app, &["rev-parse", "HEAD"]);
    env.scope("demo", &[], &[&app], &[]);
    let app_dir = app.to_str().unwrap();
    let b = env.histor_in(&app, &["begin", "--scope", "demo"], &[], b"");
    assert_eq!(b.code, 0, "{}", String::from_utf8_lossy(&b.stderr));
    let w = String::from_utf8(b.stdout).unwrap().trim().to_string();
    let target = format!("git:sha1:{s}");
    let link = env.histor(&[
        "--json", "link", "--scope", "demo", "--repo", app_dir, &target, &w, "--as", "lands",
    ]);
    assert_eq!(link.code, 0, "{}", String::from_utf8_lossy(&link.stderr));
    assert_eq!(link.json()["receipt"], serde_json::Value::Null);

    let restore = |to: &str, extra: &[&str]| {
        let mut a = vec!["--json", "restore", "--scope", "demo", &target, "--to", to];
        a.extend_from_slice(extra);
        env.histor(&a)
    };
    let refused = restore("r1", &[]);
    assert_eq!(
        refused.code,
        1,
        "{}",
        String::from_utf8_lossy(&refused.stdout)
    );
    assert_eq!(refused.error()["code"], "bytes_missing");
    assert!(!env.dir.join("r1").exists(), "nothing is published");

    let partial = restore("r2", &["--allow-partial"]);
    assert_eq!(
        partial.code,
        0,
        "{}",
        String::from_utf8_lossy(&partial.stderr)
    );
    let v = partial.json();
    assert_eq!(v["items"][0]["target"], target.as_str());
    assert_eq!(v["items"][0]["status"], "unheld", "{v}");
    assert_eq!(v["receipt"], serde_json::Value::Null, "{v}");
    let mf: serde_json::Value =
        serde_json::from_slice(&fs::read(env.dir.join("r2/manifest.json")).unwrap()).unwrap();
    assert_eq!(mf["gaps"][0]["subject"], target.as_str(), "{mf}");
    assert_eq!(mf["gaps"][0]["code"], "missing_required");
    assert_eq!(mf["files"], serde_json::json!([]));

    // Once kept, the same question is held and the item names its bytes.
    let k = keep(&env, &["--repo", app_dir, &s]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let held = restore("r3", &[]);
    assert_eq!(held.code, 0, "{}", String::from_utf8_lossy(&held.stderr));
    assert_eq!(held.json()["items"][0]["status"], "held");
    assert_eq!(held.json()["receipt"], held.json()["record"]);
}

/// §FS-keep.2 item 4 §FS-revisions.7: a pull request's JSON is held as
/// `pull.json`; `--offline` without `--from-json` is `source_unavailable`.
#[test]
fn a_pull_request_is_held_from_its_json() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-pr");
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
    let json = env.dir.join("pull.json");
    let pr = format!(
        r#"{{"state":"MERGED","body":"work histor:v1:{}","mergeCommit":{{"oid":"{}"}}}}"#,
        "a".repeat(32),
        "b".repeat(40)
    );
    fs::write(&json, &pr).unwrap();
    let r = keep(
        &env,
        &[
            "pr:forge.example/acme/app#7",
            "--from-json",
            json.to_str().unwrap(),
        ],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["items"][0]["target"], "pr:forge.example/acme/app#7");
    let t = tree(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(t[0].0, "pr:forge.example%2Facme%2Fapp#7/pull.json");
    assert_eq!(
        object(&env, "demo", t[0].2.as_deref().unwrap()),
        pr.as_bytes()
    );
    // The merge lands the pull request; without the merge commit in a checkout
    // the rest of its landing is undetermined. §FS-trace.9 §DF-landing-without-base
    let tr = env.histor(&[
        "trace",
        "--scope",
        "demo",
        "pr:forge.example/acme/app#7",
        "--format",
        "json",
    ]);
    assert_eq!(tr.code, 0, "{}", String::from_utf8_lossy(&tr.stderr));
    let a: serde_json::Value = serde_json::from_slice(&tr.stdout).unwrap();
    let lands = format!("git:sha1:{}", "b".repeat(40));
    assert!(
        a["relations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["type"] == "lands" && r["from"] == lands.as_str()),
        "{a}"
    );
    let missing: Vec<_> = a["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["code"] == "no_landing_observed")
        .map(|g| g["detail"].as_str().unwrap())
        .collect();
    assert_eq!(
        missing,
        ["merge_style is null: the landing of commits other than the merge commit is undetermined"]
    );
    assert!(a["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["kind"] == "forge"));
    let off = env.histor(&["--offline", "keep", "pr:forge.example/acme/app#8"]);
    assert_eq!(off.code, 1);
    assert_eq!(off.error()["code"], "source_unavailable");
    let mail = env.histor(&["keep", "mail:acct/msg"]);
    assert_eq!(mail.code, 1);
}

/// §FS-sources.6 item 3 §DF-pr-json-names-its-target: a pull-request object
/// whose `number` or `url` names another pull request is refused with
/// `identity_conflict`, exit 2, and appends nothing; a `url` that differs from
/// the alias only in case is the same pull request.
#[test]
fn a_pull_request_object_for_another_pull_request_is_refused() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-pr-identity");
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
    let vault = env.vault("demo");
    let keep_one = |name: &str, fields: serde_json::Value| {
        let mut pr = serde_json::json!({"state": "OPEN", "title": "t", "body": ""});
        pr.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let json = env.dir.join(name);
        fs::write(&json, pr.to_string()).unwrap();
        let args = ["pr:forge.example/acme/app#1", "--from-json"];
        keep(&env, &[args[0], args[1], json.to_str().unwrap()])
    };
    let refused = [
        serde_json::json!({"number": 2, "url": "https://forge.example/acme/app/pull/2"}),
        serde_json::json!({"number": 2}),
        serde_json::json!({"number": 1, "url": "https://forge.example/acme/app/pull/2"}),
        serde_json::json!({"number": 1, "url": "https://forge.example/acme/other/pull/1"}),
        serde_json::json!({"url": "https://forge.example/acme/app/issues/1"}),
    ];
    let before = head(&vault);
    for (i, fields) in refused.into_iter().enumerate() {
        let r = keep_one(&format!("p{i}.json"), fields.clone());
        assert_eq!(
            r.code,
            2,
            "{fields}: {}",
            String::from_utf8_lossy(&r.stdout)
        );
        assert_eq!(r.error()["code"], "identity_conflict", "{fields}");
        assert!(r.stdout.is_empty(), "{fields}");
        assert_eq!(head(&vault), before, "{fields}: nothing is appended");
    }
    let detail = keep_one("p2.json", serde_json::json!({"number": 2})).error()["detail"].clone();
    assert!(detail.as_str().unwrap().contains("#2"), "{detail}");

    let held = keep_one(
        "p1.json",
        serde_json::json!({"number": 1, "url": "https://Forge.Example/Acme/App/pull/1"}),
    );
    assert_eq!(held.code, 0, "{}", String::from_utf8_lossy(&held.stderr));
    assert_eq!(held.json()["status"], "held");
}

/// §FS-restore.1 item 3 §FS-restore.2 items 1, 4 and 5 §DF-restore-forge: a
/// held pull request's `pull.json` is exported as `forge/<sha256>.json` with a
/// manifest row, whether restore names the pull request or a commit only the
/// pull request reaches; it is never dropped without a file or an omitted row.
/// The commit itself is held by no record, so that restore needs
/// `--allow-partial` (§FS-restore.5 §DF-unheld-revision-restore).
#[test]
fn a_held_pull_request_restores_its_observation() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-pr-restore");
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
    let json = env.dir.join("pull.json");
    let merge = "b".repeat(40);
    let pr = format!(r#"{{"state":"MERGED","body":"b","mergeCommit":{{"oid":"{merge}"}}}}"#);
    fs::write(&json, &pr).unwrap();
    let target = "pr:forge.example/acme/app#7";
    let r = keep(&env, &[target, "--from-json", json.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let record = r.json()["record"].as_str().unwrap().to_string();
    let hex = crate::common::sha256(pr.as_bytes());
    let path = format!("forge/{hex}.json");
    let landed = format!("git:sha1:{merge}");
    for (sel, to, extra) in [
        (target, "r1", None),
        (&landed, "r2", Some("--allow-partial")),
    ] {
        let mut a = vec!["restore", "--scope", "demo", sel, "--to", to];
        a.extend(extra);
        let out = env.histor(&a);
        assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
        let dir = env.dir.join(to);
        assert_eq!(fs::read(dir.join(&path)).unwrap(), pr.as_bytes(), "{sel}");
        let mf: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        let row = mf["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == path.as_str())
            .unwrap_or_else(|| panic!("{sel}: {mf}"));
        assert_eq!(row["kind"], "forge");
        assert_eq!(row["record"], record.as_str());
        assert_eq!(row["bytes"], pr.len().to_string());
    }
}

/// §FS-restore.5 §FS-restore.2 items 5 and 6 §FS-trace.9 item 7
/// §DF-restore-code-gaps: every code id `BUILD.json` lists is in `repo/` or is
/// a manifest gap `code_unheld`. A landed commit the pull request only names
/// is such a gap, which does not refuse; one inside a held bundle is not; and
/// keeping the base branch after the merge brings it into `repo/`, so the
/// recovery check's `git diff REVIEWED LANDED` runs (§FS-restore.7).
#[test]
fn a_landed_commit_no_record_holds_is_a_code_gap() {
    if !has_git() {
        return;
    }
    let env = Env::new("restore-landed");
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
    let dir = app.to_str().unwrap();
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    git(&app, &["checkout", "-q", "-b", "feature"]);
    let inner = commit(&app, "f.txt", "one\n", "inner");
    let produced = commit(&app, "g.txt", "two\n", "produced");
    let r = keep(
        &env,
        &["--repo", dir, &produced, "--as", "produced", "--work", &w],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    git(&app, &["checkout", "-q", "main"]);
    commit(&app, "h.txt", "main\n", "main moves on");
    git(
        &app,
        &["merge", "-q", "--no-ff", "-m", "Merge #7", "feature"],
    );
    let landed = git(&app, &["rev-parse", "HEAD"]);
    let body = format!("<!-- histor:v1:start -->\r\nHistor-Work: {w}\r\n<!-- histor:v1:end -->");
    let pr = serde_json::json!({
        "number": 7, "state": "MERGED", "body": body, "baseRefName": "main",
        "headRefName": "feature", "headRefOid": produced, "mergeCommit": {"oid": landed},
    });
    let json = env.dir.join("pull.json");
    fs::write(&json, pr.to_string()).unwrap();
    let target = "pr:forge.example/acme/app#7";
    let r = keep(&env, &[target, "--from-json", json.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let restore = |to: &str| {
        let out = env.histor(&["--json", "restore", "--scope", "demo", target, "--to", to]);
        assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
        let doc = |n: &str| -> serde_json::Value {
            serde_json::from_slice(&fs::read(env.dir.join(to).join(n)).unwrap()).unwrap()
        };
        (out.json(), doc("manifest.json"), doc("BUILD.json"))
    };
    let id = |o: &str| format!("git:sha1:{o}");
    let (result, mf, build) = restore("r1");
    for o in [&inner, &produced, &landed] {
        assert!(
            build["code"].as_array().unwrap().contains(&id(o).into()),
            "{build}"
        );
    }
    let unheld: Vec<&str> = mf["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["code"] == "code_unheld")
        .filter_map(|g| g["subject"].as_str())
        .collect();
    assert_eq!(unheld, [id(&landed).as_str()], "{mf}");
    assert_eq!(result["items"][0]["status"], "held", "{result}");
    let key = mf["repositories"][0]["repo_key"]
        .as_str()
        .unwrap()
        .to_string();
    let restored = env.dir.join("r1/repo").join(&key);
    git(
        &restored,
        &["cat-file", "-e", &format!("{inner}^{{commit}}")],
    );

    // Keeping the base branch after the merge holds LANDED. §FS-restore.7
    let r = keep(&env, &["--repo", dir, "main"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let (_, mf, _) = restore("r2");
    assert!(
        !mf["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["code"] == "code_unheld"),
        "{mf}"
    );
    let restored = env.dir.join("r2/repo").join(&key);
    let diff = git(&restored, &["diff", "--name-only", &produced, &landed]);
    assert_eq!(diff, "h.txt");
}

/// §FS-trace.9 item 2 §FS-restore.5 §DF-oldest-holder: a landed commit that a
/// keep of the base branch carries below its tip, because the branch moved on
/// before the keep, is held by that keep. Trace of the pull request reaches
/// the oldest such record and no later one, and restore exports its bundle
/// with no `code_unheld` gap.
#[test]
fn a_landed_commit_a_later_base_keep_carries_is_held() {
    if !has_git() {
        return;
    }
    let env = Env::new("restore-landed-carried");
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
    let dir = app.to_str().unwrap();
    let base = git(&app, &["rev-parse", "HEAD"]);
    let landed = commit(&app, "f.txt", "one\n", "pr");
    let pr = serde_json::json!({
        "number": 1, "state": "MERGED", "body": "", "baseRefName": "main",
        "baseRefOid": base, "headRefName": "f1", "headRefOid": landed,
        "mergeCommit": {"oid": landed}, "mergedAt": "2026-01-01T00:00:00Z",
    });
    let json = env.dir.join("pull.json");
    fs::write(&json, pr.to_string()).unwrap();
    let target = "pr:forge.example/acme/app#1";
    let r = keep(&env, &[target, "--from-json", json.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    for (file, msg) in [("g.txt", "main moves on"), ("h.txt", "and again")] {
        commit(&app, file, "more\n", msg);
        let r = keep(&env, &["--repo", dir, "main"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    }

    let t = env.histor(&["--json", "trace", "--scope", "demo", target]);
    let t = t.json();
    let bundles = |rows: &serde_json::Value| -> usize {
        rows.as_array()
            .unwrap()
            .iter()
            .filter(|a| a["kind"] == "bundle")
            .count()
    };
    assert_eq!(bundles(&t["artifacts"]), 1, "{t}");

    let out = env.histor(&["--json", "restore", "--scope", "demo", target, "--to", "r"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
    let mf: serde_json::Value =
        serde_json::from_slice(&fs::read(env.dir.join("r/manifest.json")).unwrap()).unwrap();
    assert_eq!(mf["gaps"], serde_json::json!([]), "{mf}");
    assert_eq!(bundles(&mf["files"]), 1, "{mf}");
    let key = mf["repositories"][0]["repo_key"].as_str().unwrap();
    let restored = env.dir.join("r/repo").join(key);
    git(
        &restored,
        &["cat-file", "-e", &format!("{landed}^{{commit}}")],
    );
}

/// §FS-revisions.7 item 3 §DF-pr-node: a pull request's node shows when it
/// merged and from which head, in JSON and in the text trace.
#[test]
fn a_pull_requests_node_shows_when_it_merged_and_from_which_head() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-pr-node");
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
    let json = env.dir.join("pull.json");
    let (head, merge) = ("c".repeat(40), "b".repeat(40));
    let pr = format!(
        r#"{{"state":"MERGED","baseRefName":"main","headRefName":"feat","headRefOid":"{head}","mergeCommit":{{"oid":"{merge}"}},"mergedAt":"2026-01-01T00:00:00Z","body":""}}"#
    );
    fs::write(&json, &pr).unwrap();
    let target = "pr:forge.example/acme/app#7";
    let r = keep(&env, &[target, "--from-json", json.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let tr = env.histor(&["trace", "--scope", "demo", target, "--json"]);
    assert_eq!(tr.code, 0, "{}", String::from_utf8_lossy(&tr.stderr));
    let a: serde_json::Value = serde_json::from_slice(&tr.stdout).unwrap();
    let node = a["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == target)
        .unwrap_or_else(|| panic!("{a}"));
    assert_eq!(
        node["attributes"],
        serde_json::json!({
            "base_ref": "main",
            "head_oid": head,
            "head_ref": "feat",
            "merge_oid": merge,
            "merge_style": null,
            "merged_at": "2026-01-01T00:00:00Z",
            "state": "merged",
            "title": null,
        })
    );
    let text = env.histor(&["trace", "--scope", "demo", target]);
    assert_eq!(text.code, 0, "{}", String::from_utf8_lossy(&text.stderr));
    let out = String::from_utf8_lossy(&text.stdout);
    assert!(out.contains("2026-01-01T00:00:00Z"), "{out}");
    // Text rows print an oid abbreviated to twelve digits.
    assert!(out.contains(&format!("head_oid {}", &head[..12])), "{out}");
}

/// §FS-sources.6 §FS-keep.2 item 4 §FS-revisions.7 §DF-forge-query: online, the
/// pull request is asked of the forge's GraphQL API through `gh api`, never
/// through `gh pr view`'s own field list, so a gh whose `pr view` lacks
/// `baseRefOid` (2.45) still holds the observation with its base oid.
#[test]
fn an_online_pull_request_is_held_whatever_gh_pr_view_knows() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("cap-pr-gh");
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
    let base = "a".repeat(40);
    let pull = format!(r#"{{"baseRefName":"main","baseRefOid":"{base}","state":"OPEN"}}"#);
    let bin = env.dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    // A gh that, like 2.45, refuses `baseRefOid` in `pr view --json`.
    let gh = bin.join("gh");
    fs::write(
        &gh,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\n\
             case \"$1 $2\" in\n\
             'pr view') echo 'Unknown JSON field: \"baseRefOid\"' >&2; exit 1;;\n\
             'api graphql') printf '%s\\n' '{pull}';;\n\
             *) exit 1;;\nesac\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let r = env.histor_with(
        &[
            "--json",
            "keep",
            "--scope",
            "demo",
            "pr:forge.example/acme/app#7",
        ],
        &[("PATH", &path)],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stdout));
    let v = r.json();
    let args = fs::read_to_string(bin.join("gh.args")).unwrap();
    let args: Vec<_> = args.lines().collect();
    for a in [
        "--hostname",
        "forge.example",
        "owner=acme",
        "repo=app",
        "number=7",
    ] {
        assert!(args.contains(&a), "{args:?}");
    }
    let t = tree(&env, "demo", v["record"].as_str().unwrap());
    let held = object(&env, "demo", t[0].2.as_deref().unwrap());
    assert_eq!(held, format!("{pull}\n").into_bytes(), "held byte-for-byte");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(b["details"]["items"][0]["base_oid"], base.as_str());
}

/// §FS-sources.6 item 1 §FS-revisions.7 item 3 §DF-pr-title: online, the
/// query asks the forge for the pull request's `title`, and its node names it
/// in JSON and in the text trace, so the answer says what the pull request was.
#[test]
fn a_pull_requests_node_names_its_title() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("cap-pr-title");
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
    let pull = r#"{"state":"OPEN","title":"Fix the widget","body":""}"#;
    let bin = env.dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    // A gh that answers the GraphQL query with whatever the query selected.
    let gh = bin.join("gh");
    fs::write(
        &gh,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\n\
             case \"$1 $2\" in\n\
             'api graphql') printf '%s\\n' '{pull}';;\n\
             *) exit 1;;\nesac\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let target = "pr:forge.example/acme/app#7";
    let r = env.histor_with(&["keep", "--scope", "demo", target], &[("PATH", &path)]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stdout));
    let args = fs::read_to_string(bin.join("gh.args")).unwrap();
    let query = args
        .lines()
        .find_map(|a| a.strip_prefix("query="))
        .unwrap_or_else(|| panic!("{args}"));
    assert!(
        query
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| w == "title"),
        "{query}"
    );
    let tr = env.histor(&["trace", "--scope", "demo", target, "--json"]);
    assert_eq!(tr.code, 0, "{}", String::from_utf8_lossy(&tr.stderr));
    let a: serde_json::Value = serde_json::from_slice(&tr.stdout).unwrap();
    let node = a["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == target)
        .unwrap_or_else(|| panic!("{a}"));
    assert_eq!(node["attributes"]["title"], "Fix the widget", "{node}");
    let text = env.histor(&["trace", "--scope", "demo", target]);
    let out = String::from_utf8_lossy(&text.stdout);
    assert!(out.contains(r#"title "Fix the widget""#), "{out}");
}

/// §FS-revisions.7 (squash row), §FS-revisions.8 item 5, §FS-trace.7 item 1: a kept
/// pull request's block joins it `part-of` each work its held head ties to it,
/// basis `observed`, so the squash commit it lands reaches the work and the PR
/// block lists it; an id in prose outside the block joins nothing.
#[test]
fn a_kept_pull_requests_block_joins_its_squash_commit_to_the_work() {
    if !has_git() {
        return;
    }
    let env = Env::new("pr-join");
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
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    // The branch's head carries the work's trailer and is held, which ties
    // the block's line to the pull request. §FS-revisions.8 item 7
    let dir = app.to_str().unwrap();
    git(&app, &["checkout", "-q", "-b", "feature"]);
    let f = commit(
        &app,
        "f.txt",
        "squashed\n",
        &format!("F\n\nHistor-Work: {w}"),
    );
    let r = keep(&env, &["--repo", dir, &format!("git:{f}")]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    git(&app, &["checkout", "-q", "main"]);
    let s = commit(&app, "f.txt", "squashed\n", "Squash feature (#7)");
    let prose = format!("histor:v1:{}", "d".repeat(32));
    let body = format!(
        "See {prose}.\r\n<!-- histor:v1:start -->\r\nHistor-Work: {w}\r\n<!-- histor:v1:end -->"
    );
    let pr = serde_json::json!({
        "number": 7, "state": "MERGED", "body": body, "baseRefName": "main",
        "headRefName": "feature", "headRefOid": f, "mergeCommit": {"oid": s},
    });
    let json = env.dir.join("pull.json");
    fs::write(&json, pr.to_string()).unwrap();
    let target = "pr:forge.example/acme/app#7";
    let r = keep(&env, &[target, "--from-json", json.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));

    let sel = format!("git:sha1:{s}");
    let t = env.histor(&["trace", "--scope", "demo", &sel, "--json"]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
    let a = t.json();
    assert_ne!(a["status"], "no_record", "{a}");
    let ids: Vec<&str> = a["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "work")
        .filter_map(|n| n["id"].as_str())
        .collect();
    assert_eq!(ids, [w.as_str()], "only the block's work: {a}");
    let join = a["relations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["from"] == target && r["type"] == "part-of")
        .expect("the pull request joins its work");
    assert_eq!(
        (&join["to"], &join["basis"], &join["evidence"]["locator"]),
        (
            &serde_json::json!(w),
            &serde_json::json!("observed"),
            &serde_json::json!("pull.json")
        )
    );

    let block = env.histor(&["trace", "--scope", "demo", target, "--format", "pr"]);
    assert_eq!(block.code, 0, "{}", String::from_utf8_lossy(&block.stderr));
    assert_eq!(
        block.out(),
        format!("<!-- histor:v1:start -->\nHistor-Work: {w}\n<!-- histor:v1:end -->\n")
    );
}

/// §FS-trace.9 item 1, §FS-trace.7 item 1, §DF-works-are-not-crossed: with
/// pull request #7 part-of W1 and W2 and #8 part-of W2 and W3, a work's block
/// lists only the works its own entities name, and a commit only W1 made
/// reaches W1 and its pull request, never W3 through the shared W2.
#[test]
fn multi_work_pull_requests_do_not_merge_works_transitively() {
    if !has_git() {
        return;
    }
    let env = Env::new("pr-multi");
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
    let begin = || {
        let w = env.histor_in(&app, &["begin"], &[], b"").out();
        w.trim().to_string()
    };
    let (w1, w2, w3) = (begin(), begin(), begin());
    let p1 = commit(&app, "f.txt", "one\n", &format!("P1\n\nHistor-Work: {w1}"));
    let sel = format!("git:sha1:{p1}");
    let r = env.histor(&["--json", "keep", "--repo", app.to_str().unwrap(), &sel]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    for (n, a, b) in [(7, &w1, &w2), (8, &w2, &w3)] {
        let body = format!(
            "<!-- histor:v1:start -->\nHistor-Work: {a}\nHistor-Work: {b}\n<!-- histor:v1:end -->"
        );
        let pr = serde_json::json!({
            "number": n, "state": "OPEN", "body": body,
            "headRefName": format!("x{n}"), "headRefOid": null,
        });
        let json = env.dir.join(format!("pr{n}.json"));
        fs::write(&json, pr.to_string()).unwrap();
        // Each work is declared, so the block's lines are tied to it.
        // §FS-revisions.8 item 7
        let target = format!("pr:forge.example/acme/app#{n}");
        for w in [a, b] {
            let args = [&target, "--work", w, "--from-json", json.to_str().unwrap()];
            let r = keep(&env, &args);
            assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        }
    }
    let block = |q: &str| {
        let r = env.histor(&["trace", "--scope", "demo", q, "--format", "pr"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.out()
    };
    let lines = |ws: &[&String]| {
        let mut ws: Vec<&String> = ws.to_vec();
        ws.sort();
        let ls: String = ws.iter().map(|w| format!("Histor-Work: {w}\n")).collect();
        format!("<!-- histor:v1:start -->\n{ls}<!-- histor:v1:end -->\n")
    };
    assert_eq!(block(&w3), lines(&[&w3]), "W3's block names only W3");
    // A multi-work pull request still lists each of its works.
    assert_eq!(block("pr:forge.example/acme/app#8"), lines(&[&w2, &w3]));

    let t = env.histor(&["trace", "--scope", "demo", &sel, "--json"]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
    let a = t.json();
    let mut ids: Vec<&str> = a["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "work" || n["kind"] == "pr")
        .filter_map(|n| n["id"].as_str())
        .collect();
    ids.sort();
    assert_eq!(ids, [w1.as_str(), "pr:forge.example/acme/app#7"], "{a}");
    let dangling = a["relations"].as_array().unwrap().iter().any(|r| {
        let node =
            |e: &serde_json::Value| a["nodes"].as_array().unwrap().iter().any(|n| n["id"] == *e);
        !node(&r["from"]) || !node(&r["to"])
    });
    assert!(!dangling, "every relation joins two nodes: {a}");
}

/// §FS-revisions.7 (abandoned work row), §FS-trace.9 item 7, §DF-abandoned-work:
/// a pull request observed `closed` reads as `no_landing_observed` on its work's
/// trace, until a pull request of the same work lands.
#[test]
fn a_closed_pull_request_reads_as_no_landing_observed() {
    if !has_git() {
        return;
    }
    let env = Env::new("pr-closed");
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
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    let z = commit(&app, "f.txt", "abandoned\n", "Try something");
    let body = format!("<!-- histor:v1:start -->\nHistor-Work: {w}\n<!-- histor:v1:end -->");
    // The base oid makes the fast-forward landing determined, so the merged
    // pull request carries no merge_style gap. §DF-landing-without-base
    let pr = |n: u32, state: &str, head: &str, merge: Option<&str>, base: Option<&str>| {
        let json = env.dir.join(format!("pull{n}.json"));
        let v = serde_json::json!({
            "number": n, "state": state, "body": body, "baseRefName": "main",
            "baseRefOid": base, "headRefName": format!("f{n}"), "headRefOid": head,
            "mergeCommit": merge.map(|m| serde_json::json!({"oid": m})),
        });
        fs::write(&json, v.to_string()).unwrap();
        let target = format!("pr:forge.example/acme/app#{n}");
        let args = [&target, "--work", &w, "--from-json", json.to_str().unwrap()];
        let r = keep(&env, &args);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    };
    let gaps = |w: &str| {
        let t = env.histor(&["trace", "--scope", "demo", w, "--json"]);
        assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
        let a = t.json();
        let g: Vec<(String, String)> = a["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["code"] == "no_landing_observed")
            .map(|g| {
                (
                    g["subject"].as_str().unwrap().to_string(),
                    a["status"].to_string(),
                )
            })
            .collect();
        g
    };

    pr(20, "CLOSED", &z, None, None);
    assert_eq!(
        gaps(&w),
        [(
            "pr:forge.example/acme/app#20".to_string(),
            "\"partial\"".to_string()
        )],
        "the closed pull request landed nothing"
    );

    let s = commit(&app, "f.txt", "landed\n", "Land it (#21)");
    pr(21, "MERGED", &s, Some(&s), Some(&z));
    assert_eq!(
        gaps(&w),
        [],
        "the same work landed through another pull request"
    );
}

/// §FS-revisions.7 item 1 (rebase, merge and squash rows), §DF-merge-styles: a
/// merged pull request kept with its repository enrolled records its merge
/// style, and every commit it landed `lands` it, so a line from any of them
/// reaches the pull request.
#[test]
fn every_commit_a_pull_request_landed_lands_it() {
    if !has_git() {
        return;
    }
    let env = Env::new("pr-landing");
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
    let rev = |spec: &str| git(&app, &["rev-parse", spec]);
    let keep_pr = |n: u32, base: &str, head: &str, merge: &str| {
        let pr = serde_json::json!({
            "state": "MERGED", "body": "", "baseRefName": "main", "baseRefOid": base,
            "headRefName": format!("f{n}"), "headRefOid": head, "mergeCommit": {"oid": merge},
        });
        let json = env.dir.join(format!("pull{n}.json"));
        fs::write(&json, pr.to_string()).unwrap();
        let target = format!("pr:forge.example/acme/app#{n}");
        let r = keep(&env, &[&target, "--from-json", json.to_str().unwrap()]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let v = r.json();
        let b = body(&env, "demo", v["record"].as_str().unwrap());
        let mut lands: Vec<String> = b["relations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["type"] == "lands")
            .map(|r| r["from"].as_str().unwrap()["git:sha1:".len()..].to_string())
            .collect();
        lands.sort();
        (b["details"]["items"][0]["merge_style"].clone(), lands)
    };
    let sorted = |mut v: Vec<String>| {
        v.sort();
        v
    };

    // Rebase: the feature's two commits are replayed onto a moved main.
    git(&app, &["checkout", "-q", "-b", "f1"]);
    let p1 = commit(&app, "f.txt", "one\n", "p1");
    let p2 = commit(&app, "f.txt", "one\ntwo\n", "p2");
    git(&app, &["checkout", "-q", "main"]);
    let moved = commit(&app, "b.txt", "b\n", "main moves");
    git(&app, &["cherry-pick", &p1, &p2]);
    let (r1, r2) = (rev("HEAD~1"), rev("HEAD"));
    assert_ne!((&r1, &r2), (&p1, &p2), "the rebase rewrote both commits");
    let (style, lands) = keep_pr(1, &moved, &p2, &r2);
    assert_eq!(style, "rebase");
    assert_eq!(lands, sorted(vec![r1.clone(), r2.clone()]));

    // The keep that holds the line's commit lets trace reach the pull request
    // from the first rebased commit, not only from the merge oid.
    let k = keep(&env, &["--repo", app.to_str().unwrap(), "HEAD"]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let repo_arg = app.to_str().unwrap();
    let t = env.histor(&[
        "trace",
        "--scope",
        "demo",
        "--repo",
        repo_arg,
        "line:f.txt:1",
        "--json",
    ]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
    let a = t.json();
    let kinds: Vec<&str> = a["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["kind"].as_str())
        .collect();
    assert!(
        kinds.contains(&"pr"),
        "line 1 reaches the pull request: {a}"
    );

    // Merge: the merge commit and the commit behind its second parent land.
    let before = rev("HEAD");
    git(&app, &["checkout", "-q", "-b", "f2"]);
    let q1 = commit(&app, "g.txt", "g\n", "q1");
    git(&app, &["checkout", "-q", "main"]);
    git(&app, &["merge", "-q", "--no-ff", "-m", "Merge f2", "f2"]);
    let m = rev("HEAD");
    let (style, lands) = keep_pr(2, &before, &q1, &m);
    assert_eq!(style, "merge");
    assert_eq!(lands, sorted(vec![m.clone(), q1.clone()]));

    // Squash: two commits become one, so only the merge commit lands.
    let before = rev("HEAD");
    git(&app, &["checkout", "-q", "-b", "f3"]);
    commit(&app, "h.txt", "h\n", "s1");
    let s2 = commit(&app, "h.txt", "h\ni\n", "s2");
    git(&app, &["checkout", "-q", "main"]);
    git(&app, &["merge", "-q", "--squash", "f3"]);
    git(&app, &["commit", "-q", "-m", "Squash f3 (#3)"]);
    let s = rev("HEAD");
    let (style, lands) = keep_pr(3, &before, &s2, &s);
    assert_eq!(style, "squash");
    assert_eq!(lands, vec![s.clone()]);

    // Without the pull request's own commits the style is unknown and the
    // observed merge commit alone lands.
    let (style, lands) = keep_pr(4, &"0".repeat(40), &"e".repeat(40), &s);
    assert_eq!(style, serde_json::Value::Null);
    assert_eq!(lands, vec![s]);
}

/// §FS-revisions.7 item 1, §FS-sources.6 item 2, §DF-landing-without-base: a
/// pull request kept from JSON without `baseRefOid`, which gh 2.45's `pr view`
/// cannot print, still lands every rebased commit its checkout shows. When the
/// merge commit already contains its head the landing is undetermined:
/// `merge_style` is null on the node and trace says so with the gap
/// `no_landing_observed` (§FS-trace.9 item 7), never a silent complete answer.
#[test]
fn a_pull_request_without_its_base_oid_lands_what_its_checkout_shows() {
    if !has_git() {
        return;
    }
    let env = Env::new("pr-no-base");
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
    let rev = |spec: &str| git(&app, &["rev-parse", spec]);
    let keep_pr = |n: u32, head: &str, merge: &str| {
        let pr = serde_json::json!({
            "state": "MERGED", "body": "", "baseRefName": "main",
            "headRefName": format!("f{n}"), "headRefOid": head, "mergeCommit": {"oid": merge},
        });
        let json = env.dir.join(format!("pull{n}.json"));
        fs::write(&json, pr.to_string()).unwrap();
        let target = format!("pr:forge.example/acme/app#{n}");
        let r = keep(&env, &[&target, "--from-json", json.to_str().unwrap()]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let b = body(&env, "demo", r.json()["record"].as_str().unwrap());
        let mut lands: Vec<String> = b["relations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["type"] == "lands")
            .map(|r| r["from"].as_str().unwrap()["git:sha1:".len()..].to_string())
            .collect();
        lands.sort();
        (
            target,
            b["details"]["items"][0]["merge_style"].clone(),
            lands,
        )
    };

    // Rebase: the head's commits the merge commit does not contain pair with
    // the rebased ones, as the base oid would have shown.
    git(&app, &["checkout", "-q", "-b", "f1"]);
    let p1 = commit(&app, "f.txt", "one\n", "p1");
    let p2 = commit(&app, "f.txt", "one\ntwo\n", "p2");
    git(&app, &["checkout", "-q", "main"]);
    commit(&app, "b.txt", "b\n", "main moves");
    git(&app, &["cherry-pick", &p1, &p2]);
    let (r1, r2) = (rev("HEAD~1"), rev("HEAD"));
    let (_, style, lands) = keep_pr(1, &p2, &r2);
    assert_eq!(style, "rebase");
    let mut want = vec![r1, r2];
    want.sort();
    assert_eq!(lands, want);

    // Fast-forward: the merge commit is the head, so without the base oid
    // nothing tells which of its ancestors were the pull request's.
    commit(&app, "g.txt", "g\n", "q1");
    let q2 = commit(&app, "g.txt", "g\nh\n", "q2");
    let (target, style, lands) = keep_pr(2, &q2, &q2);
    assert_eq!(style, serde_json::Value::Null);
    assert_eq!(lands, vec![q2]);
    let t = env.histor(&["trace", "--scope", "demo", &target, "--json"]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
    let a = t.json();
    assert_eq!(a["status"], "partial", "{a}");
    let node = a["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == target.as_str())
        .expect("the pull request's node");
    assert_eq!(
        node["attributes"].get("merge_style"),
        Some(&serde_json::Value::Null),
        "{node}"
    );
    let gaps: Vec<_> = a["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["subject"] == target.as_str())
        .map(|g| g["code"].as_str().unwrap())
        .collect();
    assert!(gaps.contains(&"no_landing_observed"), "{a}");
}

/// §FS-revisions.7 item 1, §DF-landing-names-the-lack: a rebase-merged pull
/// request kept in an ordinary clone, which never fetched the pull request's
/// head, lands only its merge commit, and keep says why: a
/// `no_landing_observed` finding names the head oid the checkout lacks and
/// the ref to fetch it from, the receipt still standing, and so does a
/// `commits_undetermined` finding. Once the head is fetched, a repeat keep
/// lands every rebased commit and reports nothing.
#[test]
fn a_landing_the_checkout_cannot_tell_names_the_head_it_lacks() {
    if !has_git() {
        return;
    }
    let env = Env::new("pr-head-missing");
    let up = repo(&env.dir.join("up"), "sha1");
    git(&up, &["checkout", "-q", "-b", "f5"]);
    let p1 = commit(&up, "f.txt", "one\n", "p1");
    let p2 = commit(&up, "f.txt", "one\ntwo\n", "p2");
    git(&up, &["checkout", "-q", "main"]);
    let base = commit(&up, "b.txt", "b\n", "main moves");
    git(&up, &["cherry-pick", &p1, &p2]);
    let merge = git(&up, &["rev-parse", "HEAD"]);
    let r1 = git(&up, &["rev-parse", "HEAD~1"]);
    let clone = env.dir.join("clone");
    // A file:// clone copies only what main reaches, as a forge clone does.
    let u = format!("file://{}", up.display());
    let c = clone.to_str().unwrap();
    git(
        &env.dir,
        &["clone", "-q", "--single-branch", "--branch", "main", &u, c],
    );
    let clone = fs::canonicalize(&clone).unwrap();
    env.scope(
        "demo",
        &[],
        &[&clone],
        &[(
            "aliases       = []",
            "aliases       = [\"forge.example/acme/app\"]",
        )],
    );
    let pr = serde_json::json!({
        "state": "MERGED", "body": "", "baseRefName": "main", "baseRefOid": base,
        "headRefName": "f5", "headRefOid": p2, "mergeCommit": {"oid": merge},
    });
    let json = env.dir.join("pull5.json");
    fs::write(&json, pr.to_string()).unwrap();
    let target = "pr:forge.example/acme/app#5";
    let keep_pr = || {
        let r = keep(&env, &[target, "--from-json", json.to_str().unwrap()]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.json()
    };

    let v = keep_pr();
    assert_eq!(v["status"], "held", "{v}");
    assert_eq!(v["receipt"], v["record"], "the pull request is held: {v}");
    // §FS-revisions.8 item 6: nor can it list the pull request's commits.
    let findings = v["findings"].as_array().unwrap();
    let codes: Vec<_> = findings.iter().map(|f| f["code"].clone()).collect();
    assert_eq!(
        codes,
        ["commits_undetermined", "no_landing_observed"],
        "{v}"
    );
    for f in findings {
        let detail = f["detail"].as_str().unwrap();
        for part in [target, p2.as_str(), "refs/pull/5/head"] {
            assert!(detail.contains(part), "{detail:?} names {part}");
        }
    }
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(
        b["details"]["items"][0]["merge_style"],
        serde_json::Value::Null
    );

    // The forge's pull-request head ref, fetched, completes the landing.
    git(&clone, &["fetch", "-q", &u, "f5"]);
    let v = keep_pr();
    assert_eq!(v["findings"], serde_json::json!([]), "{v}");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(b["details"]["items"][0]["merge_style"], "rebase");
    let mut lands: Vec<&str> = b["relations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == "lands")
        .map(|r| &r["from"].as_str().unwrap()["git:sha1:".len()..])
        .collect();
    lands.sort();
    let mut want = vec![r1.as_str(), merge.as_str()];
    want.sort();
    assert_eq!(lands, want);
}

/// §FS-revisions.7 item 2, §DF-observed-refs: a revision records the refs it
/// was observed under; a release-only revision reads as observed on its
/// release branch, never on main. A second ref appends and accumulates; the
/// pre-push hook and a merged pull request record theirs.
#[test]
fn a_revision_records_the_refs_it_was_observed_under() {
    if !has_git() {
        return;
    }
    let env = Env::new("observed-refs");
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
    let dir = app.to_str().unwrap();
    git(&app, &["checkout", "-q", "-b", "release/1"]);
    let rel = commit(&app, "r.txt", "release\n", "release only");
    let on = |sel: &str| {
        let t = env.histor(&["trace", "--scope", "demo", sel, "--json"]);
        assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
        let a = t.json();
        let node = a["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == sel);
        node.expect("the revision node")["attributes"]["observed_on"].clone()
    };
    let sel = format!("git:sha1:{rel}");

    let r = keep(&env, &["--repo", dir, "release/1"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(on(&sel), serde_json::json!(["refs/heads/release/1"]));

    // By oid, nothing more is observed; under a second ref, the keep appends.
    let r = keep(&env, &["--repo", dir, &rel]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(on(&sel), serde_json::json!(["refs/heads/release/1"]));
    git(&app, &["branch", "hotfix"]);
    let r = keep(&env, &["--repo", dir, "hotfix"]);
    assert!(!r.json()["receipt"].is_null(), "another ref appends");
    let both = serde_json::json!(["refs/heads/hotfix", "refs/heads/release/1"]);
    assert_eq!(on(&sel), both);

    // pre-push: a deleted remote head was observed under its remote ref.
    let gone = commit(&app, "g.txt", "gone\n", "deleted remotely");
    let zero = "0".repeat(gone.len());
    let stdin = format!("(delete) {zero} refs/heads/gone {gone}\n");
    let r = env.histor_in(
        &app,
        &["hook", "pre-push", "origin", "u"],
        &[],
        stdin.as_bytes(),
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let g = format!("git:sha1:{gone}");
    assert_eq!(on(&g), serde_json::json!(["refs/heads/gone"]));

    // A merged pull request's landed commit was observed on its base.
    let pr = serde_json::json!({
        "state": "MERGED", "body": "", "baseRefName": "main",
        "headRefName": "f", "headRefOid": gone, "mergeCommit": {"oid": gone},
    });
    let json = env.dir.join("pull.json");
    fs::write(&json, pr.to_string()).unwrap();
    let pr_sel = "pr:forge.example/acme/app#9";
    let r = keep(&env, &[pr_sel, "--from-json", json.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let b = body(&env, "demo", r.json()["record"].as_str().unwrap());
    let landed = &b["details"]["attributes"][g.as_str()]["observed_on"];
    assert_eq!(landed, &serde_json::json!(["refs/heads/main"]), "{b}");
    let all = serde_json::json!(["refs/heads/gone", "refs/heads/main"]);
    assert_eq!(on(&g), all);
}

/// §FS-trace.4, §FS-revisions.7 item 2, §DF-text-string-lists: text trace
/// names the refs a revision was observed under rather than counting them,
/// so a revision on main and a release-only one read apart; an array of
/// anything else, a work's launches, still prints as its length.
#[test]
fn trace_text_names_the_refs_a_revision_was_observed_on() {
    if !has_git() {
        return;
    }
    let env = Env::new("observed-refs-text");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let dir = app.to_str().unwrap();
    let main = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "release/1"]);
    let rel = commit(&app, "r.txt", "release\n", "release only");
    git(&app, &["branch", "hotfix"]);
    for r in ["main", "release/1", "hotfix"] {
        let k = keep(&env, &["--repo", dir, r]);
        assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    }
    let line = |oid: &str| {
        let t = env.histor(&["trace", "--scope", "demo", &format!("git:sha1:{oid}")]);
        assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stderr));
        let text = t.out();
        let head = format!("node revision git:sha1:{} ", &oid[..12]);
        let l = text
            .lines()
            .find(|l| l.starts_with(&head))
            .map(str::to_string);
        l.unwrap_or_else(|| panic!("no revision line in\n{text}"))
    };
    assert!(
        line(&main).ends_with(" observed_on refs/heads/main"),
        "{}",
        line(&main)
    );
    let both = " observed_on refs/heads/hotfix,refs/heads/release/1";
    assert!(line(&rel).ends_with(both), "{}", line(&rel));

    // A work's launches are objects, so their line keeps the count.
    let w = env.histor_in(&app, &["--scope", "demo", "begin", "--repo", dir], &[], b"");
    assert_eq!(w.code, 0, "{}", String::from_utf8_lossy(&w.stderr));
    let work = w.out().trim().to_string();
    let t = env.histor(&["trace", "--scope", "demo", &work]);
    let text = t.out();
    let want = format!("node work {work} launches 1");
    assert!(
        text.lines().any(|l| l == want),
        "missing {want:?} in\n{text}"
    );
}

/// §FS-revisions.6 item 4 §FS-erase.4 §FS-erase.3 item 2
/// §DF-bundle-containment: a file committed into a held revision is erasable
/// by the SHA-256 of its bytes, because the keep registered every blob its
/// bundle carries: the dry-run lists the blob and the bundle, the erasure
/// withholds the bundle whole and verify is ok, and a later keep whose bundle
/// still carries the erased blob is refused `erased`, exit 1.
#[test]
fn a_file_committed_into_a_held_revision_is_erasable_by_its_hash() {
    if !has_git() {
        return;
    }
    let env = Env::new("cap-erase-blob");
    let app = repo(&env.dir.join("app"), "sha1");
    let secret = "TOKEN=SYNTHETIC-0106\n";
    commit(&app, "s.txt", secret, "secret");
    env.scope("demo", &[], &[&app], &[]);
    let repo = app.to_str().unwrap();
    let r = keep(&env, &["--repo", repo, "HEAD"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let t = tree(&env, "demo", r.json()["record"].as_str().unwrap());
    let bundle = t[0].2.clone().unwrap();
    let bundle = format!("object:{}", bundle.trim_start_matches("object:"));

    let target = format!("object:{}", crate::common::sha256(secret.as_bytes()));
    let dry = env.histor(&["--json", "erase", &target, "--reason", "t", "--dry-run"]);
    assert_eq!(dry.code, 0, "{}", dry.out());
    let items = dry.json()["items"].to_string();
    assert!(items.contains(&format!("\"{target}\"")), "{items}");
    assert!(items.contains(&format!("\"{bundle}\"")), "{items}");
    let erased = env.histor(&["--json", "erase", &target, "--reason", "t"]);
    assert_eq!(erased.code, 0, "{}", erased.out());
    let raw = env.histor(&["show", "--raw", &bundle]);
    assert_eq!(raw.code, 1, "{}", String::from_utf8_lossy(&raw.stderr));
    assert!(raw.stdout.is_empty(), "no byte of the bundle is served");
    let verify = env.histor(&["--json", "verify"]);
    assert_eq!(verify.code, 0, "{}", verify.out());

    commit(&app, "b.txt", "two\n", "second");
    let again = keep(&env, &["--repo", repo, "HEAD"]);
    assert_eq!(again.code, 1, "{}", again.out());
    assert_eq!(again.error()["code"], "erased");
}

/// §FS-keep.7 item 1 §DF-reconcile-reasks-unmerged-prs: with a forge source and
/// not `--offline`, `keep --all` asks the forge again for a held pull request
/// that carries a held work and is not yet merged, so one merged after its
/// last keep has its merge commit and landing recorded. A forge that cannot
/// answer adds a `source_unavailable` finding and refuses nothing; a merged
/// observation is never asked again.
#[test]
fn keep_all_asks_again_for_a_held_pull_request_not_yet_merged() {
    use std::os::unix::fs::PermissionsExt;
    if !has_git() {
        return;
    }
    let env = Env::new("cap-all-pr");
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
            (
                "ephor                    = false",
                "ephor = false\nforge = \"github\"",
            ),
        ],
    );
    let w = env
        .histor_in(&app, &["begin"], &[], b"")
        .out()
        .trim()
        .to_string();
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["checkout", "-q", "-b", "feature"]);
    let h = commit(&app, "f.txt", "feature\n", "Add the feature");
    let body = format!("<!-- histor:v1:start -->\nHistor-Work: {w}\n<!-- histor:v1:end -->");
    let open = serde_json::json!({
        "number": 7, "state": "OPEN", "title": "t", "body": body,
        "baseRefName": "main", "baseRefOid": base, "headRefName": "feature", "headRefOid": h,
    });
    let json = env.dir.join("open.json");
    fs::write(&json, open.to_string()).unwrap();
    let target = "pr:forge.example/acme/app#7";
    let r = keep(&env, &[target, "--from-json", json.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    // A person merges it later, fast-forward, after the caller's own keep.
    git(&app, &["checkout", "-q", "main"]);
    git(&app, &["merge", "-q", "--ff-only", "feature"]);
    let mut merged = open.clone();
    merged["state"] = "MERGED".into();
    merged["mergeCommit"] = serde_json::json!({"oid": h});
    merged["mergedAt"] = "2026-01-02T00:00:00Z".into();

    let bin = env.dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let gh = bin.join("gh");
    let stub = |answer: &str| {
        fs::write(
            &gh,
            format!("#!/bin/sh\necho \"$*\" >> \"$0.log\"\n{answer}\n"),
        )
        .unwrap();
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    };
    let calls = || fs::read_to_string(bin.join("gh.log")).map_or(0, |l| l.lines().count());
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let all = |extra: &[&str]| {
        let mut a = vec!["--json"];
        a.extend_from_slice(extra);
        a.extend(["keep", "--scope", "demo", "--all"]);
        env.histor_with(&a, &[("PATH", &path)])
    };

    stub("exit 1");
    let r = all(&["--offline"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(calls(), 0, "--offline asks no forge");
    let r = all(&[]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(calls(), 1, "{v}");
    let codes: Vec<_> = v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["code"])
        .collect();
    assert_eq!(codes, ["source_unavailable"], "{v}");
    assert!(
        v["findings"][0]["detail"]
            .as_str()
            .unwrap()
            .starts_with(target),
        "{v}"
    );

    stub(&format!("printf '%s\\n' '{merged}'"));
    let r = all(&[]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(calls(), 2, "{v}");
    let items: Vec<_> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["target"])
        .collect();
    assert!(items.contains(&&serde_json::json!(target)), "{v}");
    let tr = env.histor(&["trace", "--scope", "demo", target, "--json"]);
    assert_eq!(tr.code, 0, "{}", String::from_utf8_lossy(&tr.stderr));
    let a = tr.json();
    let node = a["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == target)
        .unwrap();
    let at = &node["attributes"];
    assert_eq!(
        (&at["state"], &at["merge_oid"]),
        (&"merged".into(), &h.clone().into()),
        "{a}"
    );
    let lands = format!("git:sha1:{h}");
    let rel = a["relations"].as_array().unwrap();
    assert!(
        rel.iter()
            .any(|r| r["type"] == "lands" && r["from"] == lands.as_str()),
        "{a}"
    );

    // Merged is final: the next reconcile does not ask again.
    let r = all(&[]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(calls(), 2, "a merged pull request is not asked again");
}
