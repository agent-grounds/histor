//! The checks over the two fixture packs: legacy answers, native custody and
//! recovery, and the archive digest. §FS-acceptance.5 §FS-acceptance.6

use std::fs;

use serde_json::Value;

use crate::harness::{sha256_hex, Ctx, Out};

/// The legacy pack's commits, fixed by `legacy/history.sh`.
pub const REVIEWED: &str = "2a6858abe15699109aadbff29dd49908e8036d67";
pub const LANDED: &str = "9827d6b56b1640cf3d284eefd404bd3ae09a402c";
/// The native pack's commits, fixed by `native/history.sh`.
pub const NATIVE_A: &str = "5bd6dd7e4e884180ff768d24342e7111251ca8ceced0589c49170bddf8e0af6c";
pub const NATIVE_C: &str = "89c1f30186084f4b1964add9c68c627e100bf45e5427d6a207371a5cd86e2250";
/// The native archive's evidence-manifest digest and its whole-file hash.
pub const MANIFEST_SHA: &str = "87898df0b2aeef72ff5f6f2c15fbd445cdfdfd888a73f15ecaef2479b1b76032";
pub const TAR_SHA: &str = "3d6150a0b18b5fbbc20370413d3a5d492bd58fef742fdd89961b3ca313d835d3";
pub const PROMPT_SHA: &str = "7447df9c75a7dce9e3316a704ca8b586aef0af3fd4cd7c56eebb97264b0c3268";
pub const CONFIG_SHA: &str = "8a0461cbabe44080f5c6c95c3cb45ea12719be77954adff75b74462342ec2121";

pub const W_LEGACY: &str = "histor:v1:1e9ac71e9ac71e9ac71e9ac71e9ac701";
pub const W_NATIVE: &str = "histor:v1:7a717e7a717e7a717e7a717e7a717e01";
pub const W_ABSENT: &str = "histor:v1:0bad0bad0bad0bad0bad0bad0bad0b01";
pub const PR5: &str = "pr:forge.example/acme/app#5";
pub const ISSUE4: &str = "issue:forge.example/acme/app#4";

pub fn keep(c: &mut Ctx, scope: &str, args: &[&str]) -> Out {
    let mut a = vec!["--json", "keep", "--scope", scope];
    a.extend_from_slice(args);
    c.histor(".", &a)
}

pub fn trace(c: &mut Ctx, scope: &str, args: &[&str]) -> Out {
    let mut a = vec!["trace", "--scope", scope];
    a.extend_from_slice(args);
    c.histor(".", &a)
}

/// The values of `key` in the rows of a trace collection.
pub fn col(v: &Value, collection: &str, key: &str) -> Vec<String> {
    v[collection]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| match &r[key] {
                    Value::String(s) => s.clone(),
                    x => x.to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn hide(c: &mut Ctx, paths: &[&str]) {
    for p in paths {
        fs::remove_dir_all(c.p(p)).unwrap();
    }
    c.note(&format!("originals hidden: {}", paths.join(", ")));
}

/// Builds the legacy store: one root, three accounting-named sessions over two
/// harnesses, a review of the pre-rebase head, the landed commit, the forge's
/// pull request and the issue it answers.
pub fn legacy_store(c: &mut Ctx) {
    c.unpack("legacy");
    c.history("legacy");
    c.init("legacy", &["legacy/plans"], &["app"]);
    c.edit_scope(
        "legacy",
        "aliases       = []",
        "aliases       = [\"forge.example/acme/app\"]",
    );
    let (root, app) = (c.s("legacy/plans/issue-4"), c.s("app"));
    keep(c, "legacy", &[&root, "--work", W_LEGACY]);
    for s in ["codex/s-cdx-1", "codex/s-cdx-2", "claude-code/s-cld-1"] {
        keep(
            c,
            "legacy",
            &[&format!("session:local/{s}"), "--work", W_LEGACY],
        );
    }
    let review = [
        "--repo",
        &app,
        REVIEWED,
        "--as",
        "reviewed",
        "--review",
        "local/issue-4/legacy.1/1",
        "--work",
        W_LEGACY,
    ];
    keep(c, "legacy", &review);
    keep(c, "legacy", &["--repo", &app, LANDED, "--work", W_LEGACY]);
    let pr = c.s("legacy/forge/pr-5.json");
    keep(c, "legacy", &[PR5, "--from-json", &pr, "--work", W_LEGACY]);
    c.histor(
        ".",
        &["link", "--scope", "legacy", PR5, ISSUE4, "--as", "answers"],
    );
}

/// Legacy answers: with originals hidden, line, commit, pull-request and issue
/// queries answer from the vault alone; ordinarily exit 0, strictly 3; absent
/// work 0 and 4; a file missing at `HEAD` without `--rev` is 2.
/// §FS-acceptance.6 §FS-acceptance.5 item 2 §FS-trace.2 §FS-trace.10
pub fn legacy_answers(c: &mut Ctx) {
    legacy_store(c);
    hide(c, &["legacy/plans", "legacy/sessions", "legacy/forge"]);
    let app = c.s("app");
    let line = ["--repo", &app, "--rev", LANDED, "--line", "lib/answer.rs:2"];
    let mut json = line.to_vec();
    json.push("--json");
    let l = trace(c, "legacy", &json);
    let v = l.json();
    c.check(l.code == 0, "line query at the landed revision: exit 0");
    c.check(v["status"] == "partial", "the legacy answer is partial");
    c.check(
        col(&v, "nodes", "id").contains(&PR5.to_string()),
        "the line reaches the pull request",
    );
    c.check(
        col(&v, "nodes", "id").contains(&ISSUE4.to_string()),
        "the line reaches the issue",
    );
    let reviewed = format!("git:sha1:{REVIEWED}");
    let reviews_b = v["relations"].as_array().is_some_and(|a| {
        a.iter()
            .any(|r| r["type"] == "reviews" && r["to"] == reviewed.as_str())
    });
    c.check(
        reviews_b,
        "the review relation keeps the pre-rebase head it reviewed",
    );
    // §FS-trace.5 §DF-role-is-not-a-verdict
    let apart = v["reviews"].as_array().is_some_and(|a| {
        a.iter().any(|r| {
            r["reviewed_oid"] == reviewed.as_str()
                && r["landed_oid"].is_string()
                && r["landed_oid"] != r["reviewed_oid"]
        })
    });
    c.check(
        apart,
        "a review row keeps the reviewed oid apart from the landed oid",
    );
    c.known(
        !v["candidates"].as_array().is_none_or(|a| a.is_empty()),
        "the patch-id pairing with the landed commit is a candidate (no adapter infers candidates)",
    );
    // One row per role, model and harness, with the exact recorded spend.
    // §FS-coverage.6 §DF-models-from-accounting
    let models: Vec<String> = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let f = |k: &str| r[k].as_str().unwrap_or("null").to_string();
            let keys = [
                "role",
                "model",
                "harness",
                "invocations",
                "known_micro_usd",
                "unknown_count",
            ];
            keys.map(f).join(" ")
        })
        .collect();
    c.check(
        models
            == [
                "implement synthetic-model-a codex 2 2700000 0",
                "review synthetic-model-b claude-code 1 756789 0",
            ],
        "model rows carry the recorded micro-USD",
    );
    let gaps = col(&v, "gaps", "code");
    c.check(
        gaps.contains(&"editor_unavailable".to_string()),
        "the landed revision has no recorded editor",
    );
    let sessions = col(&v, "nodes", "kind")
        .iter()
        .filter(|k| *k == "session")
        .count();
    c.check(
        sessions == 3,
        "three accounting-named sessions over two harnesses",
    );
    let mut strict = line.to_vec();
    strict.push("--require-complete");
    let s = trace(c, "legacy", &strict);
    c.check(s.code == 3, "the same line query strictly: exit 3");
    let commit = format!("git:sha1:{LANDED}");
    let r = trace(c, "legacy", &[&commit, "--json"]);
    c.check(r.code == 0, "commit query: exit 0");
    // §FS-sources.5 item 3: the root recorded no prompt, a required gap.
    c.check(
        r.json()["status"] == "partial",
        "the legacy commit answer is partial: prompts, native manifest, trailer and rewrite missing",
    );
    let p = trace(c, "legacy", &[PR5]);
    c.check(p.code == 0, "pull-request query: exit 0");
    let ps = trace(c, "legacy", &[PR5, "--require-complete"]);
    c.check(ps.code == 3, "pull-request query strictly: exit 3");
    let i = trace(c, "legacy", &[ISSUE4, "--json"]);
    c.check(
        i.code == 0 && col(&i.json(), "nodes", "id").contains(&PR5.to_string()),
        "issue query: exit 0, reaching the pull request",
    );
    let a = trace(c, "legacy", &[W_ABSENT, "--json"]);
    c.check(
        a.code == 0 && a.json()["status"] == "no_record",
        "absent work: exit 0, no_record",
    );
    let a4 = trace(c, "legacy", &[W_ABSENT, "--require-complete"]);
    c.check(a4.code == 4, "absent work strictly: exit 4");
    let m = trace(c, "legacy", &["--repo", &app, "--line", "lib/answer.rs:2"]);
    c.check(
        m.code == 2 && m.err_code() == "path_missing",
        "the file is missing at HEAD without --rev: exit 2, path_missing",
    );
}

/// Builds the native store: the root with its recorded prompt and config, the
/// accounting-named session, the archive, the reviewed A and its successor C.
pub fn native_store(c: &mut Ctx) {
    c.unpack("native");
    c.history("native");
    c.init("native", &["native/plans"], &["app"]);
    for (oid, name) in [(NATIVE_A, "A"), (NATIVE_C, "C")] {
        c.label(oid, name);
    }
    let (root, app) = (c.s("native/plans/native-7"), c.s("app"));
    keep(c, "native", &[&root, "--work", W_NATIVE]);
    keep(
        c,
        "native",
        &["session:local/claude-code/s-nat-1", "--work", W_NATIVE],
    );
    let review = [
        "--repo",
        &app,
        NATIVE_A,
        "--as",
        "reviewed",
        "--review",
        "local/native-7/native.1/1",
        "--work",
        W_NATIVE,
    ];
    keep(c, "native", &review);
    keep(c, "native", &["--repo", &app, NATIVE_C, "--work", W_NATIVE]);
}

fn verifier_env(c: &Ctx) -> String {
    format!("{}:/usr/bin:/bin", c.s("native/bin"))
}

/// Native custody and recovery: prune the originals, restore with
/// prerequisites, and compare the tar, every prompt and config, the
/// inventory and the native findings; diff A against C; a missing base
/// refuses except with `--allow-partial`. §FS-acceptance.6 §FS-restore.2
/// §FS-restore.5 §FS-restore.7
pub fn native_custody_recovery(c: &mut Ctx) {
    native_store(c);
    let path = verifier_env(c);
    let tar = c.s("native/archive/run-1.tar");
    let k = c.histor_env(
        ".",
        &[
            "--json",
            "keep",
            "--scope",
            "native",
            "--archive",
            &tar,
            "--run",
            "run-1",
            "--digest",
            MANIFEST_SHA,
        ],
        &[("PATH", &path)],
        b"",
    );
    c.check(k.code == 0, "the archive is held under its manifest digest");
    let app = c.s("app");
    let diff_before = c.git("app", &["diff", NATIVE_A, NATIVE_C]);
    // A second work under thin bundles: its base lives only with the custodian.
    let id = c.repo_id("native");
    c.edit_scope(
        "native",
        "bundle     = \"self-contained\"",
        "bundle     = \"thin\"",
    );
    c.edit_scope("native", "custodians = []", "custodians = [\"origin\"]");
    let f = c.scope_file("native");
    let text = fs::read_to_string(&f).unwrap();
    let extra = format!(
        "\n[custodians.origin]\nrepository = \"{id}\"\nrefs = [\"refs/heads/main\"]\nretains = \"observed-ancestors\"\n"
    );
    fs::write(&f, text + &extra).unwrap();
    c.note("scope native: the custodian origin retains main");
    let w2 = "histor:v1:7a717e7a717e7a717e7a717e7a717e02";
    c.git("app", &["clone", "-q", "--bare", &app, "../custodian.git"]);
    c.note("the custodian keeps a bare copy of the repository");
    fs::write(c.p("app/hello.txt"), "hello\nwave, politely\nand bow\n").unwrap();
    c.git("app", &["commit", "-q", "-am", "Bow as well"]);
    let d = c.git("app", &["rev-parse", "HEAD"]);
    c.label(&d, "D");
    keep(c, "native", &["--repo", &app, &d, "--work", w2]);
    let inv = c.p("native/plans/native-7");
    let originals: Vec<(String, Vec<u8>)> = crate::harness::files_under(&inv)
        .into_iter()
        .map(|rel| {
            let b = fs::read(inv.join(&rel)).unwrap();
            (rel, b)
        })
        .collect();
    hide(
        c,
        &["native/plans", "native/sessions", "native/archive", "app"],
    );

    let r = c.histor(
        ".",
        &[
            "--json", "restore", "--scope", "native", W_NATIVE, "--to", "rec",
        ],
    );
    c.check(r.code == 0, "the work restores from the vault alone");
    let files: Vec<String> = crate::harness::files_under(&c.p("rec"))
        .into_iter()
        .filter(|f| !f.contains("/.git/"))
        .collect();
    c.note(&format!("restored files:\n#   {}", files.join("\n#   ")));
    let tar_path = format!("rec/archives/{TAR_SHA}.tar");
    let tar_bytes = fs::read(c.p(&tar_path)).unwrap_or_default();
    c.known(
        sha256_hex(&tar_bytes) == TAR_SHA,
        "the restored tree holds the archive (keep --archive takes no --work and no relation, \
         so no trace or restore reaches it)",
    );
    let tar_object = format!("object:{TAR_SHA}");
    let raw = c.histor_brief(".", &["--scope", "native", "show", "--raw", &tar_object]);
    c.check(
        sha256_hex(&raw.stdout) == TAR_SHA,
        "the vault returns the archive's exact bytes",
    );
    fs::write(c.p("held.tar"), &raw.stdout).unwrap();
    let fx = c
        .fixtures
        .join("native/plans/native-7/runtime/evidence/objects/sha256");
    for (dir, sha, ext) in [
        ("prompts", PROMPT_SHA, "md"),
        ("configs", CONFIG_SHA, "json"),
    ] {
        let got = fs::read(c.p(&format!("rec/{dir}/{sha}.{ext}"))).unwrap_or_default();
        let want = fs::read(fx.join(sha)).unwrap();
        c.check(
            got == want,
            &format!("the recorded {dir} entry {sha} is byte-equal"),
        );
    }
    let mut hashed = true;
    for f in &files {
        let top = f.split('/').next().unwrap_or_default();
        if ["archives", "prompts", "configs", "transcripts", "bundles"].contains(&top) {
            let name = f.rsplit('/').next().unwrap();
            let stem = name.split('.').next().unwrap();
            hashed &= sha256_hex(&fs::read(c.p(&format!("rec/{f}"))).unwrap()) == stem;
        }
    }
    c.check(hashed, "every exported file is named by its own hash");
    let mut same = true;
    for (rel, want) in &originals {
        let kept = rel.starts_with("tasks/")
            || rel.ends_with(".rhei.md")
            || rel.starts_with("runtime/evidence/runs/")
            || rel.starts_with("runtime/accounting/");
        if kept {
            let got = fs::read(c.p(&format!("rec/workspace/latest/{rel}"))).unwrap_or_default();
            same &= got == *want;
        }
    }
    c.check(same, "the root's inventory is restored byte-equal");
    let rec_tar = c.s("held.tar");
    let rhei = c.s("native/bin/rhei");
    let n = c.run(
        ".",
        &rhei,
        &["verify", &rec_tar, "--digest", MANIFEST_SHA, "--json"],
        &[("PATH", &path)],
    );
    c.check(
        n.code == 0,
        "the native findings of the held archive are clean",
    );
    let repo_dir = fs::read_dir(c.p("rec/repo"))
        .ok()
        .and_then(|mut d| d.next())
        .and_then(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .unwrap_or_default();
    let d = c.run(
        &format!("rec/repo/{repo_dir}"),
        "git",
        &["diff", NATIVE_A, NATIVE_C],
        &[],
    );
    c.check(
        d.code == 0 && d.text() == diff_before,
        "diff A against C in the restored repository equals the original",
    );

    let refused = c.histor(
        ".",
        &["--json", "restore", "--scope", "native", w2, "--to", "rec2"],
    );
    c.check(
        refused.code == 1 && !c.p("rec2").exists(),
        "a missing base refuses and publishes nothing",
    );
    let partial = c.histor(
        ".",
        &[
            "--json",
            "restore",
            "--scope",
            "native",
            w2,
            "--to",
            "rec3",
            "--allow-partial",
        ],
    );
    c.check(partial.code == 0, "--allow-partial exports what is there");
    let custodian = c.s("custodian.git");
    let supplied = c.histor(
        ".",
        &[
            "--json",
            "restore",
            "--scope",
            "native",
            w2,
            "--to",
            "rec4",
            "--code-base",
            &custodian,
        ],
    );
    c.check(
        supplied.code == 0,
        "the custodian's repository supplies the base",
    );
    let m: Value = fs::read(c.p("rec3/manifest.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    c.check(
        m["gaps"].as_array().is_some_and(|g| !g.is_empty()),
        "the partial export lists its gaps",
    );
}

/// The archive digest: `--digest MANIFEST` passes; the tar's own hash fails
/// `native_verify_failed`, exit 1. §FS-acceptance.6 §FS-keep.6 §DF-no-backfill
pub fn archive_digest(c: &mut Ctx) {
    c.unpack("native");
    c.init("arch", &["native/plans"], &[]);
    let path = verifier_env(c);
    let tar = c.s("native/archive/run-1.tar");
    let bytes = fs::read(&tar).unwrap();
    c.check(
        sha256_hex(&bytes) == TAR_SHA,
        "the fixture tar has its pinned hash",
    );
    c.check(
        TAR_SHA != MANIFEST_SHA,
        "the tar's hash differs from its manifest digest",
    );
    let ok = c.histor_env(
        ".",
        &[
            "--json",
            "keep",
            "--scope",
            "arch",
            "--archive",
            &tar,
            "--run",
            "run-1",
            "--digest",
            MANIFEST_SHA,
        ],
        &[("PATH", &path)],
        b"",
    );
    c.check(ok.code == 0, "--digest MANIFEST passes");
    c.check(
        ok.json()["items"][0]["target"] == format!("object:{TAR_SHA}"),
        "the tar is held under its own hash",
    );
    let bad = c.histor_env(
        ".",
        &[
            "--json",
            "keep",
            "--scope",
            "arch",
            "--archive",
            &tar,
            "--run",
            "run-1",
            "--digest",
            TAR_SHA,
        ],
        &[("PATH", &path)],
        b"",
    );
    c.check(
        bad.code == 1 && bad.err_code() == "native_verify_failed",
        "--digest TARHASH fails native_verify_failed, exit 1",
    );
}
