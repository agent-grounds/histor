//! Rhei roots, accounting-named sessions, `--all`, native archives, the
//! witness and disposal, on synthetic roots and repositories.
//! §FS-workspace §FS-keep.6 §FS-keep.7 §FS-witness.3 §FS-sources.3

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::{head, read_record, sha256, Env, Run};
use crate::fixture::{body, commit, git, has_git, object, repo, rhei_root, tree};

fn keep(env: &Env, args: &[&str]) -> crate::common::Run {
    let mut a = vec!["--json", "keep"];
    a.extend_from_slice(args);
    env.histor(&a)
}

fn setup(tag: &str) -> (Env, PathBuf, PathBuf) {
    let env = Env::new(tag);
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[], &[]);
    (env, plans, root)
}

fn root_selector(env: &Env, root: &Path) -> String {
    let r = keep(env, &[root.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    r.json()["items"][0]["target"].as_str().unwrap().to_string()
}

/// §FS-workspace.1 §FS-keep.9 item 3: a root is held at root-relative paths,
/// with its recorded prompt marked, locks, coordination state and the
/// dashboard omitted with reasons; the root's id selects the same record.
#[test]
fn a_root_is_held_with_its_inventory_and_omissions() {
    let (env, _plans, root) = setup("root-keep");
    let r = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held");
    let target = v["items"][0]["target"].as_str().unwrap().to_string();
    assert!(target.starts_with("rhei:local/"), "{target}");
    let rec = v["record"].as_str().unwrap();
    let top = target.replace('%', "%25").replace('/', "%2F");
    let t = tree(&env, "demo", rec);
    let paths: Vec<&str> = t.iter().map(|e| e.0.as_str()).collect();
    assert!(
        paths.contains(&format!("{top}/demo.rhei.md").as_str()),
        "{paths:?}"
    );
    assert!(paths.contains(&format!("{top}/tasks/demo.1.md").as_str()));
    assert!(!paths
        .iter()
        .any(|p| p.ends_with(".lock") || p.contains("/.rhei/")));
    assert!(!paths.iter().any(|p| p.ends_with("dashboard.html")));
    let prompt = t.iter().find(|e| e.0.contains("evidence/objects")).unwrap();
    assert_eq!(prompt.1, "prompt");
    let b = body(&env, "demo", rec);
    let reasons: Vec<&str> = b["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["reason"].as_str().unwrap())
        .collect();
    for want in ["lock", "coordination-state", "rendered-dashboard"] {
        assert!(reasons.contains(&want), "{reasons:?}");
    }
    let cov = b["coverage"].as_array().unwrap();
    assert!(cov
        .iter()
        .any(|c| c["source"] == "rhei-prompts" && c["state"] == "present"));
    assert!(b["details"]["items"][0]["source_time"].is_string());

    let by_id = keep(&env, &[&target]);
    assert_eq!(by_id.json()["status"], "noop");
    assert_eq!(by_id.json()["record"], v["record"]);
    fs::write(root.join("tasks/demo.1.md"), "changed\n").unwrap();
    let changed = keep(&env, &[&target]);
    assert_eq!(
        changed.json()["status"],
        "held",
        "changed bytes add a version"
    );
    assert_ne!(changed.json()["record"], v["record"]);
}

/// §FS-sources.5 item 3: two start records naming one recorded prompt, as a
/// retried visit's do, find it held both times, so `rhei-prompts` is present
/// rather than a gap of bytes the root holds.
#[test]
fn a_prompt_two_start_records_name_is_held_once_and_present() {
    let (env, _plans, root) = setup("root-shared-prompt");
    let first = root.join("runtime/evidence/runs/r1/k.start.json");
    let second = root.join("runtime/evidence/runs/r2/k.start.json");
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    fs::copy(&first, &second).unwrap();
    let r = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rec = r.json()["record"].as_str().unwrap().to_string();
    let b = body(&env, "demo", &rec);
    let prompts: Vec<&Value> = (b["coverage"].as_array().unwrap().iter())
        .filter(|c| c["source"] == "rhei-prompts")
        .collect();
    assert_eq!(prompts.len(), 1, "{prompts:?}");
    assert_eq!(prompts[0]["state"], "present", "{prompts:?}");
}

/// §FS-sources.3 §FS-keep.2 item 2: a session the accounting names is held
/// under its file name; one no accounting names is refused, exit 1.
#[test]
fn sessions_need_accounting_authorization() {
    let (env, _plans, root) = setup("root-session");
    let sel = root_selector(&env, &root);
    let origin = sel
        .trim_start_matches("rhei:")
        .split('/')
        .next()
        .unwrap()
        .to_string();
    let r = keep(&env, &[&format!("session:{origin}/claude-code/s-1")]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let t = tree(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(
        t[0].0,
        format!("session:{origin}%2Fclaude-code%2Fs-1/claude-code/s-1.jsonl")
    );
    assert_eq!(t[0].1, "transcript");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(b["relations"][0]["type"], "part-of");
    assert_eq!(b["relations"][0]["to"], sel.as_str());
    let other = keep(&env, &[&format!("session:{origin}/claude-code/s-2")]);
    assert_eq!(other.code, 1);
    assert_eq!(other.error()["code"], "custody_refused");
}

/// §FS-identifiers.1 §FS-sources.3 §DF-session-harness-is-the-family: a
/// session's harness is the accounting record's `agent_family`, not its agent
/// slot, so the selector matches the enrolled harness names and a keep by that
/// name finds it; `--all` names the same item.
#[test]
fn a_session_is_named_by_its_harness_family_not_its_agent_slot() {
    let (env, _plans, root) = setup("root-session-family");
    let transcript = env.dir.join("sessions/s-2.jsonl");
    fs::write(&transcript, b"{\"sessionId\":\"s-2\"}\n").unwrap();
    fs::write(
        root.join("runtime/accounting/invocations/i2.json"),
        format!(
            r#"{{"agent":"slot-3","agent_family":"claude-code","cli_session":{{"id":"s-2","store_path":"{}"}}}}"#,
            transcript.display()
        ),
    )
    .unwrap();
    let sel = root_selector(&env, &root);
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let targets: Vec<String> = all.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap().to_string())
        .collect();
    let named = format!("session:{origin}/claude-code/s-2");
    assert!(targets.contains(&named), "{targets:?}");
    assert!(!targets.iter().any(|t| t.contains("slot-3")), "{targets:?}");
    let one = keep(&env, &[&named]);
    assert_eq!(one.code, 0, "{}", String::from_utf8_lossy(&one.stderr));
    let slot = keep(&env, &[&format!("session:{origin}/slot-3/s-2")]);
    assert_eq!(slot.code, 1);
    assert_eq!(slot.error()["code"], "custody_refused");
}

/// §FS-keep.7: a dry run reports locator counts and copies nothing; `--all`
/// holds every root and its sessions, and a repeat is noop.
#[test]
fn all_reconciles_one_scope() {
    let (env, plans, _root) = setup("root-all");
    rhei_root(
        &plans.join("p2"),
        "s-9",
        &env.dir.join("sessions/s-9.jsonl"),
    );
    let before = head(&env.vault("demo"));
    let dry = keep(&env, &["--all", "--dry-run"]);
    assert_eq!(dry.code, 0, "{}", String::from_utf8_lossy(&dry.stderr));
    let v = dry.json();
    assert_eq!(v["schema"], "histor.dry-run.v1");
    assert_eq!(
        v["locators"],
        json!([{"locator": plans.to_str().unwrap(), "roots": "2", "sessions": "2"}])
    );
    assert_eq!(head(&env.vault("demo")), before, "a dry run copies nothing");
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let a = all.json();
    assert_eq!(a["status"], "held");
    assert_eq!(a["items"].as_array().unwrap().len(), 4);
    let again = keep(&env, &["--all"]);
    assert_eq!(again.json()["status"], "noop");
    assert_eq!(again.json()["receipt"], a["receipt"]);
}

/// §FS-workspace.1 §FS-keep.7 item 1: the search for roots under a plan root
/// stops only at a root, never at a depth: `--all`, its dry run and a
/// disposal find a root eight levels down as surely as one level down.
#[test]
fn roots_are_found_at_any_depth_under_a_plan_root() {
    let (env, plans, _root) = setup("root-deep");
    let deep = rhei_root(
        &plans.join("a/b/c/d/e/f/g/p9"),
        "s-9",
        &env.dir.join("sessions/s-9.jsonl"),
    );
    let dry = keep(&env, &["--all", "--dry-run"]);
    assert_eq!(dry.code, 0, "{}", String::from_utf8_lossy(&dry.stderr));
    assert_eq!(dry.json()["locators"][0]["roots"], "2", "{}", dry.out());
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let alone = keep(&env, &["--scope", "demo", deep.to_str().unwrap()]);
    assert_eq!(alone.json()["status"], "noop", "{}", alone.out());
    let d = keep(&env, &["--dispose", plans.join("a").to_str().unwrap()]);
    assert_eq!(d.code, 0, "{}", String::from_utf8_lossy(&d.stderr));
    let roots = d.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["target"].as_str().unwrap().starts_with("rhei:"))
        .count();
    assert_eq!(roots, 1, "{}", d.out());
}

/// §FS-scope-file.4 item 1 §DF-root-found-once: a root two plan-root
/// patterns of one origin find is one root: `--all` keeps it once, rather
/// than refusing the scope over a tree holding it twice, and the dry run
/// counts it under the first pattern alone.
#[test]
fn a_root_two_plan_root_patterns_find_is_kept_once() {
    let (env, plans, root) = setup("root-overlap");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let wide = format!("plan_roots = [\"{}\"]", plans.display());
    assert!(text.contains(&wide), "{text}");
    let both = format!("plan_roots = [\"{0}\", \"{0}/*\"]", plans.display());
    fs::write(&file, text.replace(&wide, &both)).unwrap();
    let dry = keep(&env, &["--all", "--dry-run"]);
    assert_eq!(dry.code, 0, "{}", String::from_utf8_lossy(&dry.stderr));
    let p = plans.to_str().unwrap();
    let want = json!([{"locator": p, "roots": "1", "sessions": "1"},
                      {"locator": format!("{p}/*"), "roots": "0", "sessions": "0"}]);
    assert_eq!(dry.json()["locators"], want);
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let items = all.json()["items"].as_array().unwrap().clone();
    let roots: Vec<_> = items
        .iter()
        .filter(|i| i["target"].as_str().unwrap().starts_with("rhei:"))
        .collect();
    assert_eq!(roots.len(), 1, "{}", all.out());
    let alone = keep(&env, &["--scope", "demo", root.to_str().unwrap()]);
    assert_eq!(alone.json()["status"], "noop", "{}", alone.out());
}

/// §FS-keep.4 §FS-keep.9 item 1: a target already observed as one item of a
/// multi-target `--all` record is noop with that receipt, alone or with
/// another such target; a different observation of it still appends.
#[test]
fn a_target_held_inside_an_all_record_is_noop() {
    let (env, plans, root) = setup("root-all-item");
    let other = rhei_root(
        &plans.join("p2"),
        "s-9",
        &env.dir.join("sessions/s-9.jsonl"),
    );
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let receipt = all.json()["receipt"].clone();
    let vault = env.vault("demo");
    let before = head(&vault);
    for targets in [
        vec![root.to_str().unwrap()],
        vec![root.to_str().unwrap(), other.to_str().unwrap()],
    ] {
        let r = keep(&env, &[&["--scope", "demo"], targets.as_slice()].concat());
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(r.json()["status"], "noop", "{}", r.out());
        assert_eq!(r.json()["receipt"], receipt);
        assert_eq!(head(&vault), before, "a matching target appends nothing");
    }
    let work = "histor:v1:0123456789abcdef0123456789abcdef";
    let r = keep(
        &env,
        &["--scope", "demo", root.to_str().unwrap(), "--work", work],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        r.json()["status"],
        "held",
        "another work is a new observation"
    );
    assert_ne!(head(&vault), before);
}

/// §FS-keep.4 §DF-a-repeat-is-of-the-newest-observation §FS-restore.2 item 2:
/// a root kept as A, then B, then A again appends A anew, since B is its
/// newest observation, and restore lays A out as `workspace/latest`; A kept
/// once more is a `noop` with that new record.
#[test]
fn a_root_back_to_an_older_observation_is_kept_again() {
    let (env, _plans, root) = setup("root-aba");
    let notes = root.join("notes.md");
    let kept = |text: &str| {
        fs::write(&notes, text).unwrap();
        let r = keep(&env, &[root.to_str().unwrap()]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let v = r.json();
        let at = |k: &str| v[k].as_str().unwrap().to_string();
        (at("status"), at("record"), v["items"][0]["target"].clone())
    };
    let (_, first, _) = kept("A\n");
    let (_, b, _) = kept("B\n");
    let (status, again, target) = kept("A\n");
    assert_eq!(status, "held", "A after B is a new observation");
    assert!(again != first && again != b, "{again}");
    assert_eq!(kept("A\n").0, "noop");
    assert_eq!(kept("A\n").1, again);
    let target = target.as_str().unwrap();
    let out = env.histor(&["restore", "--scope", "demo", target, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let latest = env.dir.join("out/workspace/latest/notes.md");
    assert_eq!(fs::read_to_string(latest).unwrap(), "A\n");
}

/// §FS-keep.7 item 4 §DF-unlocated-session-is-reported: an accounting-named
/// session `--all` cannot locate is an unheld item with a `bytes_missing`
/// finding, the receipt is null, and a repeat still reports it.
#[test]
fn all_reports_a_session_it_cannot_locate() {
    let (env, _plans, root) = setup("root-all-unlocated");
    fs::write(
        root.join("runtime/accounting/invocations/i2.json"),
        r#"{"agent":"codex","cli_session":{"id":"s-x"}}"#,
    )
    .unwrap();
    let sel = root_selector(&env, &root);
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let missed = format!("session:{origin}/codex/s-x");
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let a = all.json();
    assert_eq!(a["status"], "unheld");
    assert_eq!(a["receipt"], Value::Null);
    let row = a["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["target"] == missed.as_str())
        .unwrap_or_else(|| panic!("{missed} is not an item: {a}"));
    assert_eq!(row["status"], "unheld");
    let finding = json!([{
        "code": "bytes_missing", "record": a["record"], "object": null,
        "detail": format!("{missed}: its accounting names no absolute transcript path and no locator finds one"),
    }]);
    assert_eq!(a["findings"], finding);
    let b = body(&env, "demo", a["record"].as_str().unwrap());
    assert!(b["relations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["from"] == missed.as_str() && r["type"] == "part-of" && r["to"] == sel));
    let again = keep(&env, &["--all"]);
    assert_eq!(again.code, 0);
    let g = again.json();
    assert_eq!(g["status"], "noop");
    assert_eq!(g["receipt"], Value::Null);
    assert_eq!(g["findings"], finding);
}

/// §FS-witness.3: with the witness off publication is `not_configured`; an
/// append-only witness gets one canonical line per new checkpoint.
#[test]
fn publish_witness_reports_its_state() {
    let (env, _plans, root) = setup("root-witness");
    let off = keep(&env, &["--publish-witness"]);
    assert_eq!(off.code, 0, "{}", String::from_utf8_lossy(&off.stderr));
    assert_eq!(
        off.json(),
        json!({"schema": "histor.publish.v1", "witness": {"state": "not_configured", "seq": null, "head": null}})
    );
    let file = env.scope_file("demo");
    let log = env.dir.join("witness.log");
    let text = fs::read_to_string(&file).unwrap().replace(
        "mode = \"off\"",
        &format!("mode = \"append-only\"\npath = \"{}\"", log.display()),
    );
    fs::write(&file, text).unwrap();
    keep(&env, &[root.to_str().unwrap()]);
    let on = keep(&env, &["--publish-witness"]);
    assert_eq!(on.code, 0, "{}", String::from_utf8_lossy(&on.stderr));
    let w = on.json();
    assert_eq!(w["witness"]["state"], "published");
    assert_eq!(w["witness"]["head"], head(&env.vault("demo")).as_str());
    let again = keep(&env, &["--publish-witness"]);
    assert_eq!(again.code, 0);
    let lines = fs::read_to_string(&log).unwrap();
    assert_eq!(
        lines.lines().count(),
        1,
        "an equal checkpoint is not rewritten"
    );
    assert!(env
        .vault("demo")
        .join("witness/last-published.json")
        .exists());
    let verify = env.histor(&["--json", "verify"]);
    assert_eq!(
        verify.code,
        0,
        "{}",
        String::from_utf8_lossy(&verify.stderr)
    );
}

/// §FS-witness.1 §FS-witness.3 item 3: publishing again at the head last
/// published repeats that checkpoint, its `previous` included, so
/// `witness/last-published.json` stays the endpoint's last line.
#[test]
fn a_republished_checkpoint_keeps_its_previous() {
    let (env, _plans, root) = setup("root-witness-again");
    let file = env.scope_file("demo");
    let log = env.dir.join("witness.log");
    let text = fs::read_to_string(&file).unwrap().replace(
        "mode = \"off\"",
        &format!("mode = \"append-only\"\npath = \"{}\"", log.display()),
    );
    fs::write(&file, text).unwrap();
    let last = env.vault("demo").join("witness/last-published.json");
    let publish = || {
        let r = keep(&env, &["--publish-witness"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        fs::read_to_string(&last).unwrap()
    };
    let first = publish();
    keep(&env, &[root.to_str().unwrap()]);
    let second = publish();
    let v: Value = serde_json::from_str(&second).unwrap();
    let was: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(v["previous"], was["head"], "{second}");
    assert_eq!(publish(), second, "the same checkpoint again");
    let lines = fs::read_to_string(&log).unwrap();
    assert_eq!(lines.lines().last().unwrap(), second.trim_end());
    assert_eq!(lines.lines().count(), 2);
}

/// §FS-witness.2 item 3 §FS-witness.3 §FS-witness.4: a forked replica never
/// publishes past the real vault's checkpoint; the endpoint keeps naming the
/// real chain, which still verifies `equal` while the fork reads `conflict`.
#[test]
fn a_forked_chain_does_not_publish_past_the_witness() {
    let (env, _plans, root) = setup("root-witness-fork");
    let file = env.scope_file("demo");
    let log = env.dir.join("witness.log");
    let text = fs::read_to_string(&file).unwrap().replace(
        "mode = \"off\"",
        &format!("mode = \"append-only\"\npath = \"{}\"", log.display()),
    );
    fs::write(&file, text).unwrap();
    let r = root.to_str().unwrap();
    assert_eq!(keep(&env, &[r]).code, 0);
    let rep = env.dir.join("rep");
    let img = rep.to_str().unwrap();
    let restored = env.histor(&["restore", "--scope", "demo", "--scope-image", "--to", img]);
    assert_eq!(restored.code, 0, "{}", restored.out());
    fs::write(root.join("a.md"), "a\n").unwrap();
    assert_eq!(keep(&env, &[r]).code, 0);
    assert_eq!(keep(&env, &["--publish-witness"]).code, 0);
    let before = fs::read(&log).unwrap();
    for name in ["b.md", "c.md"] {
        fs::write(root.join(name), "x\n").unwrap();
        let k = keep(&env, &["--scope", "demo", "--store", img, r]);
        assert_eq!(k.code, 0, "{}", k.out());
    }
    let fork = keep(
        &env,
        &["--scope", "demo", "--store", img, "--publish-witness"],
    );
    assert_eq!(fork.code, 1, "{}", fork.out());
    assert_eq!(fork.error()["code"], "witness_failed");
    assert_eq!(fs::read(&log).unwrap(), before, "nothing is appended");
    let w = log.to_str().unwrap();
    let real = env.histor(&["--json", "verify", "--witness-file", w]);
    assert_eq!(real.json()["witness"]["state"], "equal", "{}", real.out());
    let forked = env.histor(&["--json", "verify", "--store", img, "--witness-file", w]);
    assert_eq!(
        forked.json()["witness"]["state"],
        "conflict",
        "{}",
        forked.out()
    );
}

fn fake_rhei(dir: &Path, bad_digest: &str) -> PathBuf {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let script = format!(
        "#!/bin/sh\nfor a in \"$@\"; do last=$a; done\ncase \"$*\" in *{bad_digest}*) echo '{{\"findings\":[{{\"reason_code\":\"unknown_digest\"}}]}}'; exit 1;; esac\nexit 0\n"
    );
    let p = bin.join("rhei");
    fs::write(&p, script).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// §FS-keep.6: the tar is held byte-for-byte under its own hash; the native
/// verifier takes the manifest digest, the tar's own hash fails
/// `native_verify_failed`, and no verifier is `unsupported` coverage.
#[test]
fn archives_are_held_byte_for_byte_and_natively_verified() {
    let (env, _plans, _root) = setup("root-archive");
    let tar = env.dir.join("run-1.tar");
    let bytes = ustar(&[("manifest.json", Some(b"{}\n"))]);
    fs::write(&tar, &bytes).unwrap();
    let tar_hash = sha256(&bytes);
    let manifest = "c".repeat(64);
    let bin = fake_rhei(&env.dir, &tar_hash);
    let path = bin.to_str().unwrap();
    let t = tar.to_str().unwrap();
    let ok = env.histor_with(
        &[
            "--json",
            "keep",
            "--archive",
            t,
            "--run",
            "run-1",
            "--digest",
            &manifest,
        ],
        &[("PATH", path)],
    );
    assert_eq!(ok.code, 0, "{}", String::from_utf8_lossy(&ok.stderr));
    let v = ok.json();
    assert_eq!(
        v["items"][0]["target"],
        format!("object:{tar_hash}").as_str()
    );
    let tr = tree(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(tr[0].0, format!("object:{tar_hash}/run-1.tar"));
    assert_eq!(object(&env, "demo", tr[0].2.as_deref().unwrap()), bytes);
    let bad = env.histor_with(
        &[
            "keep",
            "--archive",
            t,
            "--run",
            "run-1",
            "--digest",
            &tar_hash,
        ],
        &[("PATH", path)],
    );
    assert_eq!(bad.code, 1);
    assert_eq!(bad.error()["code"], "native_verify_failed");
    let empty = env.dir.join("empty-bin");
    fs::create_dir_all(&empty).unwrap();
    let none = env.histor_with(
        &[
            "--json",
            "keep",
            "--archive",
            t,
            "--run",
            "run-2",
            "--digest",
            &manifest,
        ],
        &[("PATH", empty.to_str().unwrap())],
    );
    assert_eq!(none.code, 0, "{}", String::from_utf8_lossy(&none.stderr));
    let b = body(&env, "demo", none.json()["record"].as_str().unwrap());
    let cov: Vec<&Value> = b["coverage"].as_array().unwrap().iter().collect();
    assert!(cov
        .iter()
        .any(|c| c["source"] == "native-verify" && c["state"] == "unsupported"));
}

/// §FS-keep.6 item 4 §FS-append.3: the verification state is part of an
/// archive capture's identity. A repeat under the same state reuses the
/// record; once a verifier accepts what an earlier keep held as
/// `unsupported`, the same tar under the same name appends a verified record.
#[test]
fn an_archive_keep_whose_verification_improved_appends_a_record() {
    let (env, _plans, _root) = setup("archive-improved");
    let tar = env.dir.join("run-1.tar");
    fs::write(&tar, ustar(&[("manifest.json", Some(b"{}\n"))])).unwrap();
    let manifest = "c".repeat(64);
    let empty = env.dir.join("empty-bin");
    fs::create_dir_all(&empty).unwrap();
    let verifier = fake_rhei(&env.dir, &"0".repeat(64));
    let keep = |bin: &Path| {
        let out = env.histor_with(
            &[
                "--json",
                "keep",
                "--archive",
                tar.to_str().unwrap(),
                "--run",
                "run-1",
                "--digest",
                &manifest,
            ],
            &[("PATH", bin.to_str().unwrap())],
        );
        assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
        let v = out.json();
        (
            v["status"].as_str().unwrap().to_owned(),
            v["record"].as_str().unwrap().to_owned(),
        )
    };
    let (s1, r1) = keep(&empty);
    assert_eq!(s1, "held");
    assert_eq!(
        body(&env, "demo", &r1)["details"]["items"][0]["native"],
        "unsupported"
    );
    assert_eq!(keep(&empty), ("noop".to_owned(), r1.clone()));
    let (s2, r2) = keep(&verifier);
    assert_eq!(s2, "held");
    assert_ne!(r2, r1, "an improved verification is a new observation");
    let b = body(&env, "demo", &r2);
    assert_eq!(b["details"]["items"][0]["native"], "verified");
    assert!(b["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["source"] == "native-verify" && c["state"] == "present"));
    assert_eq!(keep(&verifier), ("noop".to_owned(), r2));
}

/// §FS-keep.6 item 2 §FS-append.1: the native verifier checks the bytes
/// histor holds, never the live path. A verifier that swaps the tar on disk
/// before reading its argument still sees the held bytes, the swapped file is
/// not what lands, and the staged copy leaves nothing in `tmp/`.
#[test]
fn the_native_verifier_sees_exactly_the_held_bytes() {
    let (env, _plans, _root) = setup("archive-swap");
    let tar = env.dir.join("run-1.tar");
    let bytes = ustar(&[("manifest.json", Some(b"{\"first\": true}\n"))]);
    fs::write(&tar, &bytes).unwrap();
    let seen = env.dir.join("seen");
    let bin = env.dir.join("swap-bin");
    fs::create_dir_all(&bin).unwrap();
    let script = format!(
        "#!/bin/sh\nprintf 'synthetic tar bytes, swapped\\n' > '{live}'\nsha256sum \"$2\" | cut -c1-64 > '{seen}'\nexit 0\n",
        live = tar.display(),
        seen = seen.display(),
    );
    let p = bin.join("rhei");
    fs::write(&p, script).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    let r = env.histor_with(
        &[
            "--json",
            "keep",
            "--archive",
            tar.to_str().unwrap(),
            "--run",
            "run-1",
            "--digest",
            &"c".repeat(64),
        ],
        &[("PATH", &format!("{}:/usr/bin:/bin", bin.display()))],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let held = sha256(&bytes);
    assert_eq!(r.json()["items"][0]["target"], format!("object:{held}"));
    assert_eq!(fs::read_to_string(&seen).unwrap().trim(), held);
    assert_ne!(fs::read(&tar).unwrap(), bytes, "the verifier swapped it");
    let tmp = env.vault("demo").join("tmp");
    let left: Vec<_> = fs::read_dir(&tmp).unwrap().flatten().collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Whether process `pid` waits on a file lock another process holds.
fn waits_on_a_lock(pid: u32) -> bool {
    let waiting = format!(" {pid} ");
    fs::read_to_string("/proc/locks")
        .unwrap()
        .lines()
        .any(|l| l.contains("->") && l.contains(&waiting))
}

/// §FS-keep.6 item 2 §FS-append.2 item 1: the verifier's copy is staged and
/// verified under the vault's lock. A keep that comes while the verifier
/// runs waits for the lock rather than reclaiming the copy from `tmp/`, so
/// the sound archive is recorded `verified`, never `unsupported` for a copy
/// another writer removed.
#[test]
fn a_keep_beside_an_archive_verification_waits_for_it() {
    if !Path::new("/proc/locks").is_file() {
        return;
    }
    let (env, _plans, root) = setup("archive-race");
    let tar = env.dir.join("run-1.tar");
    fs::write(&tar, ustar(&[("manifest.json", Some(b"{}\n"))])).unwrap();
    let (started, go) = (env.dir.join("started"), env.dir.join("go"));
    let bin = env.dir.join("slow-bin");
    fs::create_dir_all(&bin).unwrap();
    let script = format!(
        "#!/bin/sh\n: > '{started}'\nwhile [ ! -e '{go}' ]; do sleep 0.01; done\n\
         [ -f \"$2\" ] && exit 0\n\
         echo '{{\"findings\":[{{\"reason_code\":\"archive_unreadable\"}}]}}'; exit 1\n",
        started = started.display(),
        go = go.display(),
    );
    crate::common::executable(&bin.join("rhei"), &script);
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let digest = "c".repeat(64);
    let t = tar.to_str().unwrap();
    let args = [
        "--json",
        "keep",
        "--archive",
        t,
        "--run",
        "run-1",
        "--digest",
        &digest,
    ];
    let piped = |args: &[&str]| {
        let mut c = env.command(args);
        c.env("PATH", &path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c.spawn().unwrap()
    };
    let mut archive = piped(&args);
    let deadline = Instant::now() + Duration::from_secs(60);
    while !started.exists() {
        assert!(archive.try_wait().unwrap().is_none(), "exited unverified");
        assert!(Instant::now() < deadline, "the verifier never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut other = piped(&["--json", "keep", root.to_str().unwrap()]);
    while other.try_wait().unwrap().is_none() && !waits_on_a_lock(other.id()) {
        assert!(
            Instant::now() < deadline,
            "the other keep neither ran nor waited"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    fs::write(&go, b"").unwrap();
    let done = |c: std::process::Child| {
        let out = c.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(0), "{err}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let v = done(archive);
    assert_eq!(done(other)["status"], "held");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(b["details"]["items"][0]["native"], "verified", "{b}");
    let tmp = env.vault("demo").join("tmp");
    let left: Vec<_> = fs::read_dir(&tmp).unwrap().flatten().collect();
    assert!(left.is_empty(), "{left:?}");
}

/// §FS-verify.2 item 3 §FS-verify.3: verify runs the installed native
/// verifier on each held archive with its recorded digest. A rejection is
/// `native_verify_failed` naming the archive; an accepting verifier adds no
/// finding, and none installed the informational
/// `external_dependency_unchecked`; nothing is staged in the vault.
#[test]
fn verify_runs_the_native_verifier_on_held_archives() {
    let (env, _plans, _root) = setup("archive-verify");
    let tar = env.dir.join("run-1.tar");
    let bytes = ustar(&[("manifest.json", Some(b"{}\n"))]);
    fs::write(&tar, &bytes).unwrap();
    let manifest = "c".repeat(64);
    let accept = fake_rhei(&env.dir, &"0".repeat(64));
    let reject = fake_rhei(&env.dir.join("reject"), &manifest);
    let kept = env.histor_with(
        &[
            "--json",
            "keep",
            "--archive",
            tar.to_str().unwrap(),
            "--run",
            "run-1",
            "--digest",
            &manifest,
        ],
        &[("PATH", accept.to_str().unwrap())],
    );
    assert_eq!(kept.code, 0, "{}", String::from_utf8_lossy(&kept.stderr));
    let verify =
        |path: &Path| env.histor_with(&["--json", "verify"], &[("PATH", path.to_str().unwrap())]);
    let ok = verify(&accept);
    assert_eq!(ok.code, 0, "{}", String::from_utf8_lossy(&ok.stdout));
    assert_eq!(ok.json()["findings"], json!([]));
    let none = env.dir.join("empty-bin");
    fs::create_dir_all(&none).unwrap();
    let unchecked = verify(&none);
    assert_eq!(unchecked.code, 0);
    let f = &unchecked.json()["findings"];
    assert_eq!(f.as_array().unwrap().len(), 1, "{f}");
    assert_eq!(f[0]["code"], "external_dependency_unchecked");
    assert_eq!(f[0]["object"], format!("object:{}", sha256(&bytes)));
    let bad = verify(&reject);
    assert_eq!(bad.code, 1, "{}", String::from_utf8_lossy(&bad.stdout));
    let v = bad.json();
    assert_eq!(v["status"], "failed");
    let f = &v["findings"].as_array().unwrap()[0];
    assert_eq!(f["code"], "native_verify_failed");
    assert_eq!(f["object"], format!("object:{}", sha256(&bytes)));
    assert_eq!(f["record"], kept.json()["record"]);
    let tmp = env.vault("demo").join("tmp");
    let left: Vec<_> = fs::read_dir(&tmp).unwrap().flatten().collect();
    assert!(left.is_empty(), "{left:?}");
}

/// A ustar archive of `(name, bytes)` members; `None` is a directory.
fn ustar(members: &[(&str, Option<&[u8]>)]) -> Vec<u8> {
    let typed: Vec<_> = members
        .iter()
        .map(|(name, data)| {
            let flag = if name.ends_with('/') { b'5' } else { b'0' };
            (
                header(flag, name, data.unwrap_or_default().len(), &[]),
                data.unwrap_or_default(),
            )
        })
        .collect();
    tar_of(&typed)
}

/// A ustar header of type `flag` for `name` holding `size` stored bytes, with
/// `extra` `(offset, bytes)` fields written before the checksum.
fn header(flag: u8, name: &str, size: usize, extra: &[(usize, &[u8])]) -> [u8; 512] {
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[100..107].copy_from_slice(b"0000644");
    h[108..115].copy_from_slice(b"0000000");
    h[116..123].copy_from_slice(b"0000000");
    h[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
    h[136..147].copy_from_slice(b"00000000000");
    h[148..156].copy_from_slice(b"        ");
    h[156] = flag;
    h[257..265].copy_from_slice(b"ustar\x0000");
    for (at, field) in extra {
        h[*at..at + field.len()].copy_from_slice(field);
    }
    let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
    h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
    h
}

/// A tar of `(header, stored bytes)` members and its end-of-archive blocks.
fn tar_of(members: &[([u8; 512], &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (h, data) in members {
        out.extend_from_slice(h);
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}

/// §FS-keep.6 item 5 §FS-erase.2 item 1 §FS-erase.4: an archive keep
/// registers each regular-file member, so erasing a member held elsewhere
/// takes the whole tar; bytes that are not a tar are refused.
#[test]
fn erasing_a_member_takes_the_archive_that_contains_it() {
    let (env, _plans, root) = setup("archive-erase");
    let secret: &[u8] = b"TOKEN=SYNTHETIC-0001\n";
    let other: &[u8] = b"other\n";
    fs::write(root.join("t.txt"), secret).unwrap();
    root_selector(&env, &root);
    let bytes = ustar(&[
        ("d/", None),
        ("d/t.txt", Some(secret)),
        ("u.txt", Some(other)),
    ]);
    let tar = env.dir.join("sec.tar");
    fs::write(&tar, &bytes).unwrap();
    let (a, s) = (sha256(&bytes), sha256(secret));
    let bin = fake_rhei(&env.dir, &a);
    let path = bin.to_str().unwrap();
    let manifest = "c".repeat(64);
    let archive = |t: &Path| {
        let t = t.to_str().unwrap();
        let args = [
            "--json",
            "keep",
            "--archive",
            t,
            "--run",
            "r1",
            "--digest",
            &manifest,
        ];
        env.histor_with(&args, &[("PATH", path)])
    };
    let r = archive(&tar);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let b = body(&env, "demo", r.json()["record"].as_str().unwrap());
    let mut rows: Vec<Value> = [&s, &sha256(other)]
        .iter()
        .map(|m| json!({"container": format!("object:{a}"), "member": format!("object:{m}")}))
        .collect();
    rows.sort_by_key(|r| r["member"].as_str().unwrap().to_string());
    assert_eq!(b["details"]["contains"], Value::Array(rows), "{b}");

    let target = format!("object:{s}");
    let erase = |extra: &[&str]| {
        let mut args = vec!["--json", "erase", &target, "--reason", "test"];
        args.extend_from_slice(extra);
        env.histor(&args)
    };
    let dry = erase(&["--dry-run"]);
    assert_eq!(dry.code, 0, "{}", String::from_utf8_lossy(&dry.stderr));
    let items = dry.json()["items"].to_string();
    assert!(items.contains(&format!("\"object:{a}\"")), "{items}");
    let r = erase(&[]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let raw = env.histor(&["show", "--raw", &format!("object:{a}")]);
    let err = String::from_utf8_lossy(&raw.stderr);
    assert_eq!(raw.code, 1, "the tar is erased whole: {err}");
    assert!(err.contains("erased"), "{err}");
    assert!(raw.stdout.is_empty(), "no byte of the tar is shown");
    let verify = env.histor(&["--json", "verify"]);
    assert_eq!(verify.code, 0, "{}", verify.out());

    let junk = env.dir.join("junk.tar");
    fs::write(&junk, b"synthetic bytes that are not a tar\n".repeat(20)).unwrap();
    let r = archive(&junk);
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "native_verify_failed");
}

/// §FS-keep.6 item 5 §FS-erase.2 item 1 §FS-erase.4: a member that is itself
/// a tar is listed too, its members' rows naming it as their container, so
/// erasing a secret nested in a tar inside a kept tar takes the inner tar and
/// the held outer tar whole; a tar kept later with the secret nested in it is
/// refused `erased`.
#[test]
fn erasing_a_member_of_a_nested_tar_takes_the_outer_archive() {
    let (env, _plans, root) = setup("archive-nested");
    let secret: &[u8] = b"TOKEN=SYNTHETIC-0102\n";
    fs::write(root.join("t.txt"), secret).unwrap();
    root_selector(&env, &root);
    let inner = ustar(&[("t.txt", Some(secret))]);
    let outer = ustar(&[("inner.tar", Some(&inner))]);
    let (o, i, s) = (sha256(&outer), sha256(&inner), sha256(secret));
    let manifest = "c".repeat(64);
    let archive = |name: &str, bytes: &[u8]| {
        let tar = env.dir.join(name);
        fs::write(&tar, bytes).unwrap();
        let bin = fake_rhei(&env.dir, &sha256(bytes));
        let args = [
            "--json",
            "keep",
            "--archive",
            tar.to_str().unwrap(),
            "--run",
            "r1",
            "--digest",
            &manifest,
        ];
        env.histor_with(&args, &[("PATH", bin.to_str().unwrap())])
    };
    let r = archive("outer.tar", &outer);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let b = body(&env, "demo", r.json()["record"].as_str().unwrap());
    let row = |c: &str, m: &str| json!({"container": format!("object:{c}"), "member": format!("object:{m}")});
    let mut rows = vec![row(&o, &i), row(&i, &s)];
    rows.sort_by_key(|r| (r["container"].to_string(), r["member"].to_string()));
    assert_eq!(b["details"]["contains"], Value::Array(rows), "{b}");

    let target = format!("object:{s}");
    let dry = env.histor(&["--json", "erase", &target, "--reason", "t", "--dry-run"]);
    assert_eq!(dry.code, 0, "{}", dry.out());
    let items = dry.json()["items"].to_string();
    for id in [&o, &i] {
        assert!(items.contains(&format!("\"object:{id}\"")), "{items}");
    }
    let r = env.histor(&["--json", "erase", &target, "--reason", "t"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let raw = env.histor(&["show", "--raw", &format!("object:{o}")]);
    assert_eq!(raw.code, 1, "{}", String::from_utf8_lossy(&raw.stderr));
    assert!(raw.stdout.is_empty(), "no byte of the outer tar is served");
    let verify = env.histor(&["--json", "verify"]);
    assert_eq!(verify.code, 0, "{}", verify.out());

    let again = ustar(&[("inner.tar", Some(&inner)), ("u.txt", Some(b"other\n"))]);
    let r = archive("again.tar", &again);
    let e = r.error();
    assert_eq!((r.code, &e["code"]), (1, &json!("erased")), "{e}");
}

/// §FS-keep.6 item 5 §FS-erase.2 item 1 §FS-erase.4: a sparse member stores
/// bytes that are not the file's, GNU type `S` or pax `GNU.sparse.*` records
/// alike, at the top or in a nested tar, so the keep refuses the tar
/// `native_verify_failed` and holds nothing rather than a tar whose secret
/// would outlive its erasure; a member of a type tar does not know is a
/// regular file, registered so erasing it takes the tar.
/// §DF-unlistable-archive-members
#[test]
fn a_tar_with_a_sparse_member_is_refused() {
    let (env, _plans, root) = setup("archive-sparse");
    let secret: &[u8] = b"TOKEN=SYNTHETIC-0301\n";
    fs::write(root.join("t.txt"), secret).unwrap();
    root_selector(&env, &root);
    let manifest = "c".repeat(64);
    let archive = |name: &str, bytes: &[u8]| {
        let tar = env.dir.join(name);
        fs::write(&tar, bytes).unwrap();
        let bin = fake_rhei(&env.dir, &sha256(bytes));
        let args = [
            "--json",
            "keep",
            "--archive",
            tar.to_str().unwrap(),
            "--run",
            "r1",
            "--digest",
            &manifest,
        ];
        env.histor_with(&args, &[("PATH", bin.to_str().unwrap())])
    };
    // GNU `S`: one 512-byte chunk at 1 MiB of a 2 MiB file.
    let chunk = [secret, &[0; 512][secret.len()..]].concat();
    let map: &[(usize, &[u8])] = &[
        (257, b"ustar  \0"),
        (386, b"00004000000\0"),
        (398, b"00000001000\0"),
        (483, b"00010000000\0"),
    ];
    let gnu = tar_of(&[(header(b'S', "s.bin", 512, map), &chunk)]);
    // pax sparse 1.0: the map, then the chunk, under a `GNU.sparse` header.
    let recs = b"22 GNU.sparse.major=1\n22 GNU.sparse.minor=0\n";
    let map: &[u8] = b"1\n1048576\n512\n";
    let stored = [map, &vec![0; 512 - map.len()], &chunk].concat();
    let pax = tar_of(&[
        (header(b'x', "PaxHeaders/s.bin", recs.len(), &[]), recs),
        (
            header(b'0', "GNUSparseFile.0/s.bin", stored.len(), &[]),
            &stored,
        ),
    ]);
    let nested = ustar(&[("inner.tar", Some(&gnu))]);
    for (name, bytes) in [
        ("gnu.tar", &gnu),
        ("pax.tar", &pax),
        ("nested.tar", &nested),
    ] {
        let r = archive(name, bytes);
        let e = r.error();
        assert_eq!(
            (r.code, &e["code"]),
            (1, &json!("native_verify_failed")),
            "{name}: {e}"
        );
        assert!(
            e["detail"].as_str().unwrap().contains("sparse"),
            "{name}: {e}"
        );
        let raw = env.histor(&["show", "--raw", &format!("object:{}", sha256(bytes))]);
        assert!(raw.code != 0 && raw.stdout.is_empty(), "{name} is not held");
    }

    let odd = tar_of(&[(header(b'Z', "t.txt", secret.len(), &[]), secret)]);
    let r = archive("odd.tar", &odd);
    assert_eq!(r.code, 0, "{}", r.out());
    let b = body(&env, "demo", r.json()["record"].as_str().unwrap());
    let row = json!([{"container": format!("object:{}", sha256(&odd)), "member": format!("object:{}", sha256(secret))}]);
    assert_eq!(b["details"]["contains"], row, "{b}");
}

/// §FS-keep.6 item 5 §FS-erase.4: bytes after a tar's end-of-archive block
/// are not members histor can register, yet `tar -i` extracts a tar
/// concatenated there, so a non-zero byte after it refuses the keep
/// `native_verify_failed`, at the top or in a nested tar, and nothing is
/// held; zero padding past the block is still a tar.
/// §DF-unlistable-archive-members
#[test]
fn a_tar_with_bytes_after_its_end_of_archive_block_is_refused() {
    let (env, _plans, root) = setup("archive-concatenated");
    let secret: &[u8] = b"TOKEN=SYNTHETIC-0302\n";
    fs::write(root.join("t.txt"), secret).unwrap();
    root_selector(&env, &root);
    let manifest = "c".repeat(64);
    let archive = |name: &str, bytes: &[u8]| {
        let tar = env.dir.join(name);
        fs::write(&tar, bytes).unwrap();
        let bin = fake_rhei(&env.dir, &sha256(bytes));
        let args = [
            "--json",
            "keep",
            "--archive",
            tar.to_str().unwrap(),
            "--run",
            "r1",
            "--digest",
            &manifest,
        ];
        env.histor_with(&args, &[("PATH", bin.to_str().unwrap())])
    };
    let first = ustar(&[("ok.txt", Some(b"benign\n"))]);
    let cat = [first.clone(), ustar(&[("s.txt", Some(secret))])].concat();
    let nested = ustar(&[("inner.tar", Some(&cat))]);
    let trailer = [first.clone(), b"TOKEN".to_vec()].concat();
    for (name, bytes) in [
        ("cat.tar", &cat),
        ("nested.tar", &nested),
        ("trailer.tar", &trailer),
    ] {
        let r = archive(name, bytes);
        let e = r.error();
        assert_eq!(
            (r.code, &e["code"]),
            (1, &json!("native_verify_failed")),
            "{name}: {e}"
        );
        assert!(
            e["detail"].as_str().unwrap().contains("end-of-archive"),
            "{name}: {e}"
        );
        let raw = env.histor(&["show", "--raw", &format!("object:{}", sha256(bytes))]);
        assert!(raw.code != 0 && raw.stdout.is_empty(), "{name} is not held");
    }

    let padded = [first, vec![0; 9216]].concat();
    let r = archive("padded.tar", &padded);
    assert_eq!(r.code, 0, "{}", r.out());
}

/// §FS-erase.1 item 1 §FS-erase.4 §FS-keep.6 item 5: a member held only
/// inside an archive, which no record references directly, is still erasable
/// by its own hash because the archive keep registered it: the dry-run lists
/// the member and the whole tar, and the erasure withholds the tar. A hash
/// nothing references or registers stays `selector_invalid`, exit 2.
#[test]
fn a_member_held_only_inside_an_archive_is_erasable_by_its_hash() {
    let (env, _plans, _root) = setup("archive-member-only");
    let secret: &[u8] = b"TOKEN=SYNTHETIC-0201\n";
    let bytes = ustar(&[("t.txt", Some(secret))]);
    let tar = env.dir.join("sec.tar");
    fs::write(&tar, &bytes).unwrap();
    let (a, s) = (sha256(&bytes), sha256(secret));
    let bin = fake_rhei(&env.dir, &a);
    let manifest = "c".repeat(64);
    let args = [
        "--json",
        "keep",
        "--archive",
        tar.to_str().unwrap(),
        "--run",
        "r1",
        "--digest",
        &manifest,
    ];
    let r = env.histor_with(&args, &[("PATH", bin.to_str().unwrap())]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));

    let target = format!("object:{s}");
    let dry = env.histor(&["--json", "erase", &target, "--reason", "t", "--dry-run"]);
    assert_eq!(dry.code, 0, "{}", dry.out());
    let items = dry.json()["items"].to_string();
    assert!(items.contains(&format!("\"{target}\"")), "{items}");
    assert!(items.contains(&format!("\"object:{a}\"")), "{items}");
    let r = env.histor(&["--json", "erase", &target, "--reason", "t"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let raw = env.histor(&["show", "--raw", &format!("object:{a}")]);
    assert_eq!(raw.code, 1, "{}", String::from_utf8_lossy(&raw.stderr));
    assert!(raw.stdout.is_empty(), "no byte of the tar is served");
    let verify = env.histor(&["--json", "verify"]);
    assert_eq!(verify.code, 0, "{}", verify.out());

    let stray = format!("object:{}", sha256(b"never held\n"));
    let r = env.histor(&["--json", "erase", &stray, "--reason", "t", "--dry-run"]);
    let e = r.error();
    assert_eq!((r.code, &e["code"]), (2, &json!("selector_invalid")), "{e}");
}

/// §FS-erase.3 item 2 §FS-keep.6 item 5: nothing resurrects an erased hash,
/// not even inside a tar kept after the erasure. An archive with an erased
/// member is refused `erased`, exit 1, whole, and appends nothing, so its
/// bytes are never served as held custody.
#[test]
fn an_archive_kept_after_an_erasure_refuses_its_erased_member() {
    let (env, _plans, root) = setup("archive-after-erase");
    let secret: &[u8] = b"TOKEN=SYNTHETIC-0114\n";
    fs::write(root.join("t.txt"), secret).unwrap();
    root_selector(&env, &root);
    let s = sha256(secret);
    let target = format!("object:{s}");
    let r = env.histor(&["--json", "erase", &target, "--reason", "test"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let head = env.histor(&["--json", "log"]).out();

    let bytes = ustar(&[("t.txt", Some(secret)), ("u.txt", Some(b"other\n"))]);
    let tar = env.dir.join("sec.tar");
    fs::write(&tar, &bytes).unwrap();
    let a = sha256(&bytes);
    let bin = fake_rhei(&env.dir, &a);
    let manifest = "c".repeat(64);
    let args = [
        "--json",
        "keep",
        "--archive",
        tar.to_str().unwrap(),
        "--run",
        "r1",
        "--digest",
        &manifest,
    ];
    let r = env.histor_with(&args, &[("PATH", bin.to_str().unwrap())]);
    let e = r.error();
    assert_eq!((r.code, &e["code"]), (1, &json!("erased")), "{e}");
    assert!(e["detail"].as_str().unwrap().contains(&target), "{e}");
    assert_eq!(
        env.histor(&["--json", "log"]).out(),
        head,
        "nothing appended"
    );
    let raw = env.histor(&["show", "--raw", &format!("object:{a}")]);
    assert_eq!(raw.code, 1, "{}", String::from_utf8_lossy(&raw.stderr));
    assert!(raw.stdout.is_empty(), "no byte of the tar is served");
    let verify = env.histor(&["--json", "verify"]);
    assert_eq!(verify.code, 0, "{}", verify.out());
}

/// §FS-trace.9 items 2, 7 and 8 §FS-trace.10 item 4: a held archive that
/// reaches no work is an answer, not `no_record`: an object or record query
/// shows the archive and its native-verify coverage and is `partial` with the
/// gap `work_unknown`; only an object nothing holds is `no_record`.
#[test]
fn a_held_archive_without_a_work_answers_partial() {
    let (env, _plans, _root) = setup("archive-trace");
    let tar = env.dir.join("run-1.tar");
    let bytes = ustar(&[("manifest.json", Some(b"{}\n"))]);
    fs::write(&tar, &bytes).unwrap();
    let bin = fake_rhei(&env.dir, &sha256(&bytes));
    let manifest = "c".repeat(64);
    let args = [
        "--json",
        "keep",
        "--archive",
        tar.to_str().unwrap(),
        "--run",
        "run-1",
        "--digest",
        &manifest,
    ];
    let k = env.histor_with(&args, &[("PATH", bin.to_str().unwrap())]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let object = k.json()["items"][0]["target"].as_str().unwrap().to_string();
    let record = k.json()["record"].as_str().unwrap().to_string();
    for sel in [&object, &record] {
        let r = env.histor(&["--json", "trace", sel]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let v = r.json();
        assert_eq!(v["status"], "partial", "{sel}: {v}");
        let codes: Vec<&str> = v["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, ["work_unknown"], "{sel}");
        assert_eq!(v["artifacts"][0]["object"], object.as_str());
        assert_eq!(v["artifacts"][0]["kind"], "archive");
        assert_eq!(v["artifacts"][0]["state"], "present");
        assert!(
            v["coverage"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["subject"] == object.as_str()
                    && c["source"] == "native-verify"
                    && c["state"] == "present"),
            "{sel}: {v}"
        );
        let strict = env.histor(&["--json", "trace", sel, "--require-complete"]);
        assert_eq!(strict.code, 3, "{sel}");
    }
    let absent = format!("object:{}", "d".repeat(64));
    let v = env.histor(&["--json", "trace", &absent]).json();
    assert_eq!(v["status"], "no_record");
    assert_eq!(v["gaps"][0]["code"], "cause_unknown");
}

/// §FS-workspace.2 §FS-keep.9 item 4: a disposal holds the contained root
/// and the uncommitted files with path, mode and bytes, omits caches, deletes
/// nothing, and refuses an unowned boundary without copying.
#[test]
fn dispose_holds_the_whole_boundary_and_deletes_nothing() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose");
    let app = repo(&env.dir.join("app"), "sha1");
    fs::write(app.join(".gitignore"), "target/\n").unwrap();
    let tip = commit(&app, ".gitignore", "target/\n", "ignore");
    // A remote keeps every commit, so no revision joins the record.
    git(&app, &["update-ref", "refs/remotes/origin/main", &tip]);
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::write(wt.join("a.txt"), "edited\n").unwrap();
    fs::write(wt.join("new.sh"), "#!/bin/sh\n").unwrap();
    fs::set_permissions(wt.join("new.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir_all(wt.join("target/debug")).unwrap();
    fs::write(wt.join("target/debug/x"), "cache").unwrap();
    rhei_root(
        &wt.join("panta/p"),
        "s-3",
        &env.dir.join("sessions/s-3.jsonl"),
    );
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held");
    let targets: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    assert_eq!(targets.len(), 2);
    assert!(targets.iter().any(|t| t.starts_with("rhei:local/")));
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    assert!(targets.contains(&ws.as_str()), "{targets:?}");
    let t = tree(&env, "demo", v["record"].as_str().unwrap());
    let top = ws.replace('%', "%25").replace('/', "%2F");
    let paths: Vec<&str> = t.iter().map(|e| e.0.as_str()).collect();
    assert!(
        paths.contains(&format!("{top}/a.txt").as_str()),
        "{paths:?}"
    );
    assert!(paths.contains(&format!("{top}/new.sh").as_str()));
    assert!(!paths.iter().any(|p| p.contains("target/debug")));
    let raw = read_record(&env.vault("demo"), v["record"].as_str().unwrap());
    let tv: Value =
        serde_json::from_slice(&object(&env, "demo", raw["tree"].as_str().unwrap())).unwrap();
    let sh = tv["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["path"].as_str().unwrap().ends_with("new.sh"))
        .unwrap();
    assert_eq!(sh["mode"], "100755");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert!(b["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["reason"] == "rebuildable-cache"));
    assert!(wt.join("target/debug/x").exists() && wt.join("a.txt").exists());

    let stray = env.dir.join("stray");
    fs::create_dir_all(&stray).unwrap();
    fs::write(stray.join("f"), "x").unwrap();
    let before = head(&env.vault("demo"));
    let unowned = keep(&env, &["--dispose", stray.to_str().unwrap()]);
    assert_eq!(unowned.code, 1);
    assert_eq!(unowned.error()["code"], "ownership_unknown");
    assert_eq!(head(&env.vault("demo")), before);
}

/// §FS-workspace.3 §FS-keep.3: loss is per file. One unreadable file of a
/// contained root refuses a disposal without `--allow-loss`; with it, the
/// record holds every readable plan and task file and names only that file,
/// in the item's `loss` and in `omitted` with reason `loss`.
#[test]
fn an_unreadable_root_file_is_lost_alone() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-loss");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let root = rhei_root(
        &wt.join("panta/p"),
        "s-4",
        &env.dir.join("sessions/s-4.jsonl"),
    );
    let z = root.join("tasks/z.md");
    fs::write(&z, "z\n").unwrap();
    fs::set_permissions(&z, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&z).is_ok() {
        return; // a superuser reads it anyway
    }
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let dir = wt.to_str().unwrap();

    let before = head(&env.vault("demo"));
    let strict = keep(&env, &["--dispose", dir]);
    assert_eq!(
        strict.code,
        1,
        "{}",
        String::from_utf8_lossy(&strict.stdout)
    );
    assert_eq!(head(&env.vault("demo")), before, "nothing was published");

    let r = keep(&env, &["--dispose", dir, "--allow-loss", "accepted"]);
    fs::set_permissions(&z, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "loss");
    assert_eq!(v["receipt"], Value::Null);
    let rec = v["record"].as_str().unwrap();
    assert_eq!(read_record(&env.vault("demo"), rec)["kind"], "loss");
    let target = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["target"].as_str().unwrap().starts_with("rhei:"))
        .unwrap();
    assert_eq!(target["status"], "loss");
    let top = target["target"].as_str().unwrap().replace('/', "%2F");
    let paths: Vec<String> = tree(&env, "demo", rec).into_iter().map(|e| e.0).collect();
    for held in ["demo.rhei.md", "tasks/demo.1.md"] {
        assert!(paths.contains(&format!("{top}/{held}")), "{paths:?}");
    }
    assert!(
        !paths.iter().any(|p| p.ends_with("tasks/z.md")),
        "{paths:?}"
    );
    let b = body(&env, "demo", rec);
    let lost = format!("{top}/tasks/z.md");
    assert!(b["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["path"] == lost.as_str() && o["reason"] == "loss"));
    let row = b["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["target"] == target["target"])
        .unwrap()
        .clone();
    let rows = row["loss"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{row}");
    assert_eq!(rows[0]["path"], "tasks/z.md");
}

/// §FS-workspace.3 §FS-workspace.2 item 1 §DF-unlisted-directory-is-lost: a
/// directory whose entries cannot be listed is lost as its own path, never
/// held as an empty `directory` entry. An untracked one, a tracked one (whose
/// tracked file is then no deletion) and one inside a contained root each
/// refuse a strict disposal, exit 1, naming the directory, with nothing
/// published; with `--allow-loss` each is a `loss` row and a `loss` omission.
#[test]
fn an_unlistable_directory_is_lost_not_held_empty() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-unlisted");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("kept")).unwrap();
    commit(&wt, "kept/t.txt", "t\n", "kept");
    let root = rhei_root(
        &wt.join("panta/p"),
        "s-5",
        &env.dir.join("sessions/s-5.jsonl"),
    );
    fs::create_dir_all(wt.join("notes")).unwrap();
    fs::write(wt.join("notes/draft.txt"), "only copy\n").unwrap();
    fs::write(wt.join("kept/u.txt"), "u\n").unwrap();
    fs::create_dir_all(root.join("tasks/sub")).unwrap();
    fs::write(root.join("tasks/sub/s.md"), "s\n").unwrap();
    let dirs = [wt.join("notes"), wt.join("kept"), root.join("tasks/sub")];
    let chmod = |m: u32| {
        for d in &dirs {
            fs::set_permissions(d, fs::Permissions::from_mode(m)).unwrap();
        }
    };
    chmod(0o000);
    if fs::read_dir(&dirs[0]).is_ok() {
        chmod(0o755);
        return; // a superuser lists it anyway
    }
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let dir = wt.to_str().unwrap();

    let before = head(&env.vault("demo"));
    let strict = keep(&env, &["--dispose", dir, "--require-held"]);
    let after_strict = head(&env.vault("demo"));
    let loss = keep(&env, &["--dispose", dir, "--allow-loss", "accepted"]);
    chmod(0o755);
    assert_eq!(strict.code, 1, "{}", strict.out());
    assert_eq!(after_strict, before, "nothing was published");
    let detail = strict.error()["detail"].as_str().unwrap().to_string();
    assert!(
        dirs.iter().any(|d| detail.contains(d.to_str().unwrap())),
        "the refusal names the directory: {detail}"
    );
    assert_eq!(loss.code, 0, "{}", String::from_utf8_lossy(&loss.stderr));
    let v = loss.json();
    assert_eq!(v["status"], "loss");
    let rec = v["record"].as_str().unwrap();
    let b = body(&env, "demo", rec);
    let items = b["details"]["items"].as_array().unwrap();
    let lost = |prefix: &str| -> Vec<Value> {
        let row = items
            .iter()
            .find(|i| i["target"].as_str().unwrap().starts_with(prefix))
            .unwrap();
        assert_eq!(row["status"], "loss", "{row}");
        row["loss"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["path"].clone())
            .collect()
    };
    assert_eq!(lost("workspace:"), vec![json!("kept"), json!("notes")]);
    assert_eq!(lost("rhei:"), vec![json!("tasks/sub")]);
    let ws = items
        .iter()
        .find(|i| i["target"].as_str().unwrap().starts_with("workspace:"))
        .unwrap();
    assert_eq!(
        ws["deleted"],
        json!([]),
        "a tracked file it cannot see is no deletion"
    );
    let omitted: Vec<&str> = b["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["reason"] == "loss")
        .map(|o| o["path"].as_str().unwrap())
        .collect();
    assert_eq!(omitted.len(), 3, "{omitted:?}");
    for end in ["/kept", "/notes", "/tasks/sub"] {
        assert!(omitted.iter().any(|p| p.ends_with(end)), "{omitted:?}");
    }
    let entries = tree(&env, "demo", rec);
    assert!(
        !entries.iter().any(|e| ["/kept", "/notes", "/tasks/sub"]
            .iter()
            .any(|x| e.0.ends_with(x))),
        "an unlisted directory is never held empty: {entries:?}"
    );
}

/// §FS-erase.3 item 2 §FS-workspace.3 §FS-keep.3 item 6: a live source that
/// still has erased bytes never re-imports them. A keep of its root refuses
/// with `erased`; with `--allow-loss` it records a loss that holds every
/// other file and names the erased one alone, and a repeat appends nothing.
#[test]
fn a_root_file_with_erased_bytes_is_lost_alone() {
    let (env, _plans, root) = setup("erased-loss");
    let secret = b"TOKEN=SYNTHETIC-0001\n";
    fs::write(root.join("t.txt"), secret).unwrap();
    let dir = root.to_str().unwrap();
    let first = keep(&env, &[dir]);
    assert_eq!(first.code, 0, "{}", String::from_utf8_lossy(&first.stderr));
    let sha = sha256(secret);
    let id = format!("object:{sha}");
    let r = env.histor(&["erase", "--scope", "demo", &id, "--reason", "test"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));

    let vault = env.vault("demo");
    let before = head(&vault);
    let strict = keep(&env, &[dir]);
    assert_eq!(strict.code, 1, "{}", strict.out());
    assert_eq!(strict.error()["code"], "erased");
    assert_eq!(head(&vault), before, "nothing was published");

    let r = keep(&env, &[dir, "--allow-loss", "still-in-source"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let v = r.json();
    assert_eq!(v["status"], "loss", "{v}");
    assert_eq!(v["receipt"], Value::Null);
    let rec = v["record"].as_str().unwrap().to_string();
    assert_eq!(read_record(&vault, &rec)["kind"], "loss");
    assert!(
        !crate::common::object_path(&vault, &id).exists(),
        "the erased hash is not re-imported"
    );
    let target = v["items"][0]["target"].as_str().unwrap().to_string();
    let top = target.replace('/', "%2F");
    let entries = tree(&env, "demo", &rec);
    assert!(
        entries.iter().any(|e| e.0 == format!("{top}/demo.rhei.md")),
        "{entries:?}"
    );
    assert!(
        !entries
            .iter()
            .any(|e| e.0.ends_with("/t.txt") || e.2.as_deref() == Some(id.as_str())),
        "{entries:?}"
    );
    let b = body(&env, "demo", &rec);
    let lost = format!("{top}/t.txt");
    assert!(
        b["omitted"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["path"] == lost.as_str() && o["reason"] == "loss"),
        "{b}"
    );
    let row = b["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["target"] == target.as_str())
        .unwrap()
        .clone();
    assert_eq!(row["status"], "loss");
    let rows = row["loss"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{row}");
    assert_eq!(
        (&rows[0]["path"], &rows[0]["code"]),
        (&json!("t.txt"), &json!("erased"))
    );

    let again = keep(&env, &[dir, "--allow-loss", "still-in-source"]);
    assert_eq!(again.code, 0, "{}", again.out());
    assert_eq!(again.json()["record"], rec.as_str());
    assert_eq!(head(&vault), rec, "a repeat appends nothing");
}

/// §FS-trace.9 item 8 §FS-trace.2 item 2: a held root that reaches no work is
/// an answer, `partial` with the gap `work_unknown`, never `no_record`; only
/// a query nothing held matches is `no_record` with `cause_unknown`.
#[test]
fn a_held_root_without_a_work_answers_partial() {
    let (env, _plans, root) = setup("root-no-work");
    let target = root_selector(&env, &root);
    let r = env.histor(&["trace", "--scope", "demo", &target, "--format", "json"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let codes: Vec<&str> = v["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["code"].as_str().unwrap())
        .collect();
    assert_eq!(v["status"], "partial", "{v}");
    assert!(codes.contains(&"work_unknown"), "{codes:?}");
    assert!(!codes.contains(&"cause_unknown"), "{codes:?}");
    assert!(!v["artifacts"].as_array().unwrap().is_empty(), "{v}");
    let r = env.histor(&[
        "trace",
        "--scope",
        "demo",
        &target,
        "--format",
        "json",
        "--require-complete",
    ]);
    assert_eq!(r.code, 3);

    let absent = format!("rhei:local/{}", "0".repeat(32));
    let r = env.histor(&["trace", "--scope", "demo", &absent, "--format", "json"]);
    let v = r.json();
    assert_eq!(v["status"], "no_record", "{v}");
    assert_eq!(v["gaps"][0]["code"], "cause_unknown", "{v}");
}

/// §FS-trace.9 item 7: `cause_unknown` is the answer that reaches no retained
/// record, `work_unknown` the one that reaches a record but no work; each
/// gap's detail says which, so the two never read alike.
#[test]
fn cause_unknown_detail_says_nothing_retained_is_reached() {
    let (env, _plans, root) = setup("cause-unknown-detail");
    let detail = |target: &str, code: &str| -> String {
        let r = env.histor(&["trace", "--scope", "demo", target, "--format", "json"]);
        let v = r.json();
        let g = v["gaps"].as_array().unwrap().iter();
        let g = g.filter(|g| g["code"] == code).collect::<Vec<_>>();
        assert_eq!(g.len(), 1, "{v}");
        g[0]["detail"].as_str().unwrap().to_owned()
    };
    let absent = format!("rhei:local/{}", "0".repeat(32));
    let cause = detail(&absent, "cause_unknown");
    let work = detail(&root_selector(&env, &root), "work_unknown");
    assert_eq!(cause, "no retained record is reached");
    assert!(!cause.contains("work"), "{cause}");
    assert_ne!(cause, work);
}

/// §FS-output.5 §FS-keep.5: candidates lists selectors only for an ambiguous
/// or malformed selector. A target another scope owns, and a target that
/// cannot be held, refuse with no candidates; the detail names the owning
/// scope or the failed target instead. §DF-error-candidates
#[test]
fn refusals_that_are_not_about_a_selector_carry_no_candidates() {
    let env = Env::new("root-candidates");
    let mut roots = Vec::new();
    for s in ["x1", "x2"] {
        let plans = env.dir.join(s).join("plans");
        let session = env.dir.join(s).join("sessions/s-1.jsonl");
        roots.push(rhei_root(&plans.join("p"), "s-1", &session));
        env.scope(s, &[&plans], &[], &[]);
    }

    let r = keep(&env, &["--scope", "x1", roots[1].to_str().unwrap()]);
    assert_eq!(r.code, 2, "{}", r.out());
    let e = r.error();
    assert_eq!(e["code"], "scope_forbidden");
    assert_eq!(e["candidates"], json!([]));
    assert!(e["detail"].as_str().unwrap().contains("x2"), "{e}");

    let sel = {
        let r = keep(&env, &["--scope", "x1", roots[0].to_str().unwrap()]);
        assert_eq!(r.code, 0, "{}", r.out());
        r.json()["items"][0]["target"].as_str().unwrap().to_string()
    };
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let gone = env.dir.join("x1/sessions/gone.jsonl");
    fs::write(
        roots[0].join("runtime/accounting/invocations/i2.json"),
        format!(
            r#"{{"agent":"codex","cli_session":{{"id":"s-2","store_path":"{}"}}}}"#,
            gone.display()
        ),
    )
    .unwrap();
    let target = format!("session:{origin}/codex/s-2");
    let r = keep(&env, &["--scope", "x1", &target]);
    assert_eq!(r.code, 1, "{}", r.out());
    let e = r.error();
    assert_eq!(e["code"], "bytes_missing");
    assert_eq!(e["candidates"], json!([]));
    assert!(e["detail"].as_str().unwrap().contains(&target), "{e}");
}

/// §FS-restore.1 item 3 §DF-restore-held-bytes: held bytes restore without a
/// work. A revision, a root and the root's receipt record, each kept without
/// `--work`, export their bundle or workspace observation; a selector that
/// reaches nothing still refuses with `bytes_missing` and publishes nothing.
#[test]
fn held_bytes_without_a_work_restore() {
    if !has_git() {
        return;
    }
    let env = Env::new("restore-workless");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    let app = repo(&env.dir.join("app"), "sha1");
    let a = commit(&app, "b.txt", "two\n", "second");
    env.scope("demo", &[&plans], &[&app], &[]);
    let rev = keep(&env, &["--repo", app.to_str().unwrap(), &a]);
    assert_eq!(rev.code, 0, "{}", String::from_utf8_lossy(&rev.stderr));
    let k = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let k = k.json();
    let target = k["items"][0]["target"].as_str().unwrap().to_string();
    let record = k["record"].as_str().unwrap().to_string();

    let restore =
        |sel: &str, to: &str| env.histor(&["restore", "--scope", "demo", sel, "--to", to]);
    let key = env.repo_id("demo").replace(':', "-");
    let out = restore(&format!("git:sha1:{a}"), "o-rev");
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    assert!(env.dir.join(format!("o-rev/bundles/{key}")).is_dir());
    let restored = env.dir.join(format!("o-rev/repo/{key}"));
    assert_eq!(git(&restored, &["cat-file", "-t", &a]), "commit");

    for (sel, to) in [(target.as_str(), "o-root"), (record.as_str(), "o-record")] {
        let out = restore(sel, to);
        assert_eq!(
            out.code,
            0,
            "{sel}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        let obs = env.dir.join(to).join("workspace/observations");
        assert!(
            obs.join(record.trim_start_matches("record:")).is_dir(),
            "{sel}"
        );
    }

    let none = format!("git:sha1:{}", "1".repeat(40));
    let out = restore(&none, "o-none");
    assert_eq!(out.code, 1);
    assert_eq!(out.error()["code"], "bytes_missing");
    assert!(!env.dir.join("o-none").exists());
}

/// §FS-restore.5 §FS-trace.9 items 5 and 7 §FS-append.3 item 4
/// §DF-corrupt-is-not-missing: held bytes that do not hash to their id are
/// corrupt, not missing. Trace grades the object `corrupt` with an
/// `object_mismatch` gap, restore refuses with `object_mismatch` and
/// publishes nothing, and a repeat keep of the same bytes repairs the object.
#[test]
fn a_corrupt_object_is_named_and_a_repeat_keep_repairs_it() {
    let (env, _plans, root) = setup("corrupt-object");
    fs::write(root.join("d.txt"), "data\n").unwrap();
    let k = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let record = k.json()["record"].as_str().unwrap().to_string();
    let obj = format!("object:{}", sha256(b"data\n"));
    let file = crate::common::object_path(&env.vault("demo"), &obj);
    fs::write(&file, zstd::stream::encode_all(&b"evil"[..], 3).unwrap()).unwrap();

    let restore = |to: &str| env.histor(&["restore", "--scope", "demo", &record, "--to", to]);
    let out = restore("o-corrupt");
    assert_eq!(out.code, 1, "{}", String::from_utf8_lossy(&out.stdout));
    let e = out.error();
    assert_eq!(e["code"], "object_mismatch", "{e}");
    assert_eq!(
        e["detail"],
        format!("{obj}: the bytes do not hash to the id (--allow-partial exports the rest)")
    );
    assert!(!env.dir.join("o-corrupt").exists());

    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &record])
        .json();
    let gaps: Vec<&Value> = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["subject"] == obj.as_str())
        .collect();
    assert_eq!(gaps.len(), 1, "{t}");
    assert_eq!(gaps[0]["code"], "object_mismatch");
    assert_eq!(gaps[0]["detail"], "the bytes do not hash to the id");
    let art = t["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["object"] == obj.as_str())
        .unwrap();
    assert_eq!(art["state"], "corrupt");

    // The same bytes kept again repair the object under the same receipt.
    let again = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(again.code, 0, "{}", String::from_utf8_lossy(&again.stderr));
    assert_eq!(again.json()["record"], record.as_str());
    let raw = env.histor(&["show", "--scope", "demo", &obj, "--raw"]);
    assert_eq!((raw.code, raw.stdout.as_slice()), (0, &b"data\n"[..]));
    let out = restore("o-repaired");
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
}

/// §FS-restore.5 §FS-output.3 item 6 §DF-corrupt-is-not-missing: with
/// `--allow-partial` a corrupt object is named as corruption in the result
/// too: its finding is `object_mismatch`, like its manifest gap and the
/// refusal without the flag, never `object_missing`.
#[test]
fn a_partial_restore_names_a_corrupt_object_as_a_mismatch() {
    let (env, _plans, root) = setup("partial-corrupt-object");
    fs::write(root.join("d.txt"), "data\n").unwrap();
    let k = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let record = k.json()["record"].as_str().unwrap().to_string();
    let obj = format!("object:{}", sha256(b"data\n"));
    let file = crate::common::object_path(&env.vault("demo"), &obj);
    fs::write(&file, zstd::stream::encode_all(&b"evil"[..], 3).unwrap()).unwrap();

    let out = env.histor(&[
        "--json",
        "restore",
        "--scope",
        "demo",
        &record,
        "--to",
        "o-partial",
        "--allow-partial",
    ]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
    let r = out.json();
    let findings: Vec<(&str, &str)> = r["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["code"].as_str().unwrap(), f["object"].as_str().unwrap()))
        .collect();
    assert_eq!(findings, vec![("object_mismatch", obj.as_str())], "{r}");
    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("o-partial/manifest.json")).unwrap())
            .unwrap();
    let gaps: Vec<&str> = manifest["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["subject"] == obj.as_str())
        .map(|g| g["code"].as_str().unwrap())
        .collect();
    assert_eq!(gaps, vec!["object_mismatch"], "{manifest}");
}

/// §FS-restore.5 §FS-restore.2 item 5 §FS-erase.3 item 1 §FS-trace.9 item 7
/// §DF-queried-record-is-reached: a reached record's own objects are required
/// like its entries' bytes. With the record's body erased, trace has the
/// `erased` gap; restore refuses with `bytes_missing` naming the body and
/// publishes nothing, and with `--allow-partial` its manifest carries the
/// same gap row and its result names the body in an `erased` finding.
#[test]
fn an_erased_record_body_is_a_restore_gap() {
    let (env, _plans, root) = setup("restore-erased-body");
    fs::write(root.join("a.txt"), "a\n").unwrap();
    let k = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let record = k.json()["record"].as_str().unwrap().to_string();
    let body = read_record(&env.vault("demo"), &record)["body"]
        .as_str()
        .unwrap()
        .to_string();
    let e = env.histor(&["erase", "--scope", "demo", &body, "--reason", "test"]);
    assert_eq!(e.code, 0, "{}", String::from_utf8_lossy(&e.stderr));

    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &record])
        .json();
    let traced: Vec<&Value> = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["subject"] == body.as_str())
        .collect();
    assert_eq!(traced.len(), 1, "{t}");
    assert_eq!(traced[0]["code"], "erased");

    let restore = |args: &[&str]| {
        let mut a = vec!["--json", "restore", "--scope", "demo", &record];
        a.extend_from_slice(args);
        env.histor(&a)
    };
    let out = restore(&["--to", "o-refused"]);
    assert_eq!(out.code, 1, "{}", String::from_utf8_lossy(&out.stdout));
    let err = out.error();
    assert_eq!(err["code"], "bytes_missing", "{err}");
    assert!(err["detail"].as_str().unwrap().starts_with(&body), "{err}");
    assert!(!env.dir.join("o-refused").exists());

    let out = restore(&["--to", "o-partial", "--allow-partial"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
    let r = out.json();
    assert_eq!(r["items"][0]["status"], "unheld", "{r}");
    let findings = r["findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f["code"] == "erased" && f["object"] == body.as_str()),
        "{r}"
    );
    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("o-partial/manifest.json")).unwrap())
            .unwrap();
    let listed: Vec<&Value> = manifest["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["subject"] == body.as_str())
        .collect();
    assert_eq!(listed, traced, "{manifest}");
}

/// §FS-restore.3 §FS-restore.2 item 5 §DF-restore-unsafe-symlinks: restore
/// never refuses over an absolute or escaping symlink. It writes no link,
/// records the tree path and link text in `omitted` with reason
/// `unsafe_symlink`, and exports the rest, a safe link included.
#[test]
fn unsafe_symlinks_are_omitted_not_refused() {
    let (env, _plans, root) = setup("restore-unsafe-link");
    let link = |name: &str, to: &str| std::os::unix::fs::symlink(to, root.join(name)).unwrap();
    link("abs-link", "/nonexistent/abs-target");
    link("esc-link", "../outside");
    link("ok-link", "demo.rhei.md");
    let target = root_selector(&env, &root);

    let out = env.histor(&["restore", "--scope", "demo", &target, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let dir = env.dir.join("out");
    let manifest: Value =
        serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    let unsafe_rows: Vec<&Value> = manifest["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["reason"] == "unsafe_symlink")
        .collect();
    let mut links: Vec<&str> = unsafe_rows
        .iter()
        .map(|r| r["link"].as_str().unwrap())
        .collect();
    links.sort_unstable();
    links.dedup();
    assert_eq!(links, ["../outside", "/nonexistent/abs-target"]);
    for r in &unsafe_rows {
        let p = r["path"].as_str().unwrap();
        assert!(p.ends_with("/abs-link") || p.ends_with("/esc-link"), "{p}");
        assert!(fs::symlink_metadata(dir.join(p)).is_err(), "{p} written");
    }
    let files = manifest["files"].as_array().unwrap();
    assert!(files
        .iter()
        .all(|f| !f["path"].as_str().unwrap().ends_with("-link")
            || f["path"].as_str().unwrap().ends_with("/ok-link")));
    let ok = dir.join("workspace/latest/ok-link");
    assert_eq!(fs::read_link(&ok).unwrap(), Path::new("demo.rhei.md"));
}

/// §FS-restore.2 item 4 §FS-restore.3 §DF-restore-unsafe-symlinks: escaping
/// is judged by resolving through the root's own links, not lexically. `up`
/// resolves to the root itself, so a link that climbs through it more times
/// than it descends leaves the root and is omitted; links that stay inside,
/// through `up` too, are written.
#[test]
fn a_link_escaping_through_the_roots_own_links_is_omitted() {
    let (env, _plans, root) = setup("restore-link-through-links");
    let link = |name: &str, to: &str| std::os::unix::fs::symlink(to, root.join(name)).unwrap();
    fs::create_dir_all(root.join("sub")).unwrap();
    link("sub/up", "..");
    link("up", "sub/up");
    let climb = format!("{}{}etc/hostname", "up/".repeat(14), "../".repeat(14));
    link("x", &climb);
    link("y", "up/..");
    link("ok", "up/up/sub/up/demo.rhei.md");
    let target = root_selector(&env, &root);

    let out = env.histor(&["restore", "--scope", "demo", &target, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let dir = env.dir.join("out");
    let manifest: Value =
        serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    let mut unsafe_rows: Vec<(String, String)> = manifest["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["reason"] == "unsafe_symlink")
        .map(|r| {
            let p = r["path"].as_str().unwrap();
            assert!(fs::symlink_metadata(dir.join(p)).is_err(), "{p} written");
            let name = p.rsplit('/').next().unwrap().to_string();
            (name, r["link"].as_str().unwrap().to_string())
        })
        .collect();
    unsafe_rows.sort_unstable();
    unsafe_rows.dedup();
    assert_eq!(
        unsafe_rows,
        [
            ("x".to_string(), climb),
            ("y".to_string(), "up/..".to_string())
        ]
    );
    let latest = dir.join("workspace/latest");
    assert_eq!(
        fs::read_link(latest.join("up")).unwrap(),
        Path::new("sub/up")
    );
    assert_eq!(
        fs::read_link(latest.join("sub/up")).unwrap(),
        Path::new("..")
    );
    assert_eq!(
        fs::read(latest.join("ok")).unwrap(),
        fs::read(root.join("demo.rhei.md")).unwrap()
    );
}

/// §FS-restore.3 §DF-restore-staging-reclaimed: a killed restore leaves its
/// staging sibling, recovered bytes included; the next restore to the same
/// destination removes it because no restore holds its lock. A staging whose
/// lock is still held, another destination's staging and a name restore does
/// not write all stay.
#[test]
fn a_killed_restores_staging_is_reclaimed() {
    let (env, _plans, root) = setup("restore-stale-staging");
    let target = root_selector(&env, &root);
    let sibling = |name: &str| {
        let d = env.dir.join(name);
        fs::create_dir_all(d.join("workspace")).unwrap();
        fs::write(d.join("workspace/t.txt"), "TOKEN=FAKE-0111\n").unwrap();
        d
    };
    let dead = sibling(".out.histor-staging-0123456789abcdef");
    let live = sibling(".out.histor-staging-fedcba9876543210");
    let other = sibling(".other.histor-staging-0123456789abcdef");
    let notes = sibling(".out.histor-staging-notes");
    let held = fs::File::open(&live).unwrap();
    held.lock().unwrap();

    let out = env.histor(&["restore", "--scope", "demo", &target, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    assert!(env.dir.join("out/manifest.json").is_file());
    assert!(!dead.exists(), "a dead restore's staging survived");
    for d in [&live, &other, &notes] {
        assert!(d.join("workspace/t.txt").is_file(), "{}", d.display());
    }
    let left: Vec<String> = fs::read_dir(&env.dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".out.histor-staging-"))
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    drop(held);
}

/// §FS-restore.2 item 5 §FS-objects.2 §DF-restore-path-b64: one file row per
/// exported file, its recovery-tree path in `path_b64` when it is not valid
/// UTF-8, so two names that differ only in invalid bytes keep two rows.
#[test]
fn non_utf8_names_keep_one_row_each() {
    use std::os::unix::ffi::OsStrExt;
    let (env, _plans, root) = setup("restore-non-utf8");
    let name = |b: &[u8]| root.join(std::ffi::OsStr::from_bytes(b));
    fs::write(name(b"n\xff"), "A").unwrap();
    fs::write(name(b"n\xfe"), "B").unwrap();
    let target = root_selector(&env, &root);

    let out = env.histor(&["restore", "--scope", "demo", &target, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("out/manifest.json")).unwrap()).unwrap();
    let files = manifest["files"].as_array().unwrap();
    for f in files {
        assert!(f["path"].is_string() != f["path_b64"].is_string(), "{f}");
    }
    let b64: Vec<&str> = files
        .iter()
        .filter_map(|f| f["path_b64"].as_str())
        .collect();
    for want in ["d29ya3NwYWNlL2xhdGVzdC9u/g", "d29ya3NwYWNlL2xhdGVzdC9u/w"] {
        assert_eq!(
            b64.iter().filter(|p| **p == want).count(),
            1,
            "{want}: {b64:?}"
        );
    }
    assert!(files
        .iter()
        .filter_map(|f| f["path"].as_str())
        .all(|p| !p.contains('\u{fffd}')));
}

/// §FS-objects.2 item 3 §FS-workspace.1 §FS-restore.2 item 5 §FS-restore.3
/// §DF-git-modes: modes follow git, so an owner-only file is held as
/// `100644`, the manifest row says so, and restore writes it as git checks a
/// file out, under the caller's umask; an empty directory is held as a
/// `directory` entry and restored.
#[test]
fn modes_follow_git_and_empty_directories_are_kept() {
    let (env, _plans, root) = setup("restore-modes");
    let mode = |p: &Path, m: u32| fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    mode(&root.join("demo.rhei.md"), 0o600);
    fs::write(root.join("run.sh"), "#!/bin/sh\n").unwrap();
    mode(&root.join("run.sh"), 0o700);
    fs::create_dir_all(root.join("notes/empty")).unwrap();
    let target = root_selector(&env, &root);

    let out = std::process::Command::new("sh")
        .args(["-c", "umask 077 && exec \"$0\" \"$@\""])
        .arg(env!("CARGO_BIN_EXE_histor"))
        .args(["restore", "--scope", "demo", &target, "--to", "out"])
        .current_dir(&env.dir)
        .env("HOME", env.dir.join("home"))
        .env("XDG_DATA_HOME", env.dir.join("data"))
        .env("XDG_CONFIG_HOME", env.dir.join("config"))
        .env_remove("HISTOR_SCOPES")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let dir = env.dir.join("out");
    let manifest: Value =
        serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    let row = |name: &str| {
        let path = format!("workspace/latest/{name}");
        manifest["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == path.as_str())
            .unwrap_or_else(|| panic!("no row for {path}"))
            .clone()
    };
    assert_eq!(row("demo.rhei.md")["mode"], "100644");
    assert_eq!(row("run.sh")["mode"], "100755");
    let perm = |name: &str| {
        let p = dir.join("workspace/latest").join(name);
        fs::metadata(p).unwrap().permissions().mode() & 0o777
    };
    assert_eq!(perm("demo.rhei.md"), 0o600);
    assert_eq!(perm("run.sh"), 0o700);
    assert!(dir.join("workspace/latest/notes/empty").is_dir());
    let obs = fs::read_dir(dir.join("workspace/observations"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let held = fs::read_dir(&obs).unwrap().next().unwrap().unwrap().path();
    assert!(held.join("notes/empty").is_dir(), "{}", held.display());
}

/// §FS-identifiers.1 §FS-keep.9 item 4 §DF-workspace-selector: the
/// `workspace:` target a disposal prints is a selector. It resolves to the
/// workspace's captures: trace answers from them and restore exports the
/// uncommitted files, as the receipt record does; link refuses it as no
/// entity, and a workspace nothing captured reaches nothing.
#[test]
fn a_disposals_workspace_target_is_a_selector() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-workspace");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("panta")).unwrap();
    fs::write(wt.join("n.txt"), "uncommitted\n").unwrap();
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let k = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let k = k.json();
    let ws = k["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["target"].as_str())
        .find(|t| t.starts_with("workspace:"))
        .unwrap()
        .to_string();
    assert!(ws.starts_with("workspace:%2F"), "{ws}");
    let record = k["record"].as_str().unwrap().to_string();
    let held = format!("object:{}", sha256(b"uncommitted\n"));

    for sel in [ws.as_str(), record.as_str()] {
        let t = env.histor(&["--json", "trace", "--scope", "demo", sel]);
        assert_eq!(t.code, 0, "{sel}: {}", String::from_utf8_lossy(&t.stdout));
        let t = t.json();
        assert_eq!(t["query"]["id"], sel);
        let objects: Vec<&str> = t["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["object"].as_str().unwrap())
            .collect();
        // HEAD's commit is held beside the files. §FS-workspace.2 item 3
        assert!(objects.contains(&held.as_str()), "{sel}: {objects:?}");
    }
    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &ws])
        .json();
    assert_eq!(t["query"]["kind"], "workspace");

    for (sel, to) in [(ws.as_str(), "o-ws"), (record.as_str(), "o-record")] {
        let out = env.histor(&["restore", "--scope", "demo", sel, "--to", to]);
        assert_eq!(
            out.code,
            0,
            "{sel}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        let latest = env.dir.join(to).join("workspace/latest/n.txt");
        assert_eq!(
            fs::read_to_string(latest).unwrap(),
            "uncommitted\n",
            "{sel}"
        );
    }

    let link = env.histor(&[
        "--json", "link", "--scope", "demo", &ws, &record, "--as", "part-of",
    ]);
    assert_eq!(link.code, 2);
    assert_eq!(link.error()["code"], "selector_invalid");
    let detail = link.error()["detail"].as_str().unwrap().to_string();
    assert!(
        detail.ends_with("a relation joins entities, not workspace"),
        "{detail}"
    );

    let rel = env.histor(&["--json", "trace", "--scope", "demo", "workspace:wt"]);
    assert_eq!(rel.code, 2);
    assert_eq!(rel.error()["detail"], "a workspace path is absolute");

    let other = format!("{ws}%2Fother");
    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &other])
        .json();
    assert_eq!(t["status"], "no_record");
    assert_eq!(t["artifacts"], json!([]));
    let out = env.histor(&["restore", "--scope", "demo", &other, "--to", "o-none"]);
    assert_eq!(out.code, 1);
    assert_eq!(out.error()["code"], "bytes_missing");
    assert!(!env.dir.join("o-none").exists());
}

/// §FS-trace.4 §FS-trace.5 §FS-show item 4 §DF-artifact-paths: trace of a
/// disposal's `workspace:` selector names every path the capture records:
/// a held file with its object, a path the worktree deleted from its head
/// as `deleted` and a secret it left out as `secret`, each by its tree path.
/// Show refuses the selector, which names no node, and points to trace.
#[test]
fn trace_of_a_disposal_names_what_it_held_deleted_and_left_out() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-artifacts");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    commit(&wt, "a.txt", "a\n", "a");
    fs::remove_file(wt.join("a.txt")).unwrap();
    fs::write(wt.join("n.txt"), "synthetic note\n").unwrap();
    fs::write(wt.join(".env"), "TOKEN=synthetic\n").unwrap();
    env.scope("demo", &[], &[&app], &[]);
    let k = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let top = ws.replace('%', "%25").replace('/', "%2F");
    let held = format!("object:{}", sha256(b"synthetic note\n"));

    let shown = env.histor(&["--json", "show", "--scope", "demo", &ws]);
    assert_eq!(shown.code, 2, "{}", String::from_utf8_lossy(&shown.stdout));
    assert_eq!(shown.error()["code"], "selector_invalid");
    assert_eq!(
        shown.error()["detail"],
        "a workspace names no node; trace or restore it instead"
    );

    let t = env.histor(&["--json", "trace", "--scope", "demo", &ws]);
    assert_eq!(t.code, 0, "{}", String::from_utf8_lossy(&t.stdout));
    let rows = t.json()["artifacts"].as_array().unwrap().clone();
    let at = |p: &str| {
        rows.iter()
            .find(|r| r["path"] == format!("{top}/{p}"))
            .unwrap_or_else(|| panic!("{p}: {rows:?}"))
            .clone()
    };
    assert_eq!(
        at("n.txt"),
        json!({"bytes": "15", "dependencies": [], "kind": "file",
               "object": held, "path": format!("{top}/n.txt"), "state": "present"})
    );
    assert_eq!(
        at("a.txt"),
        json!({"bytes": null, "dependencies": [], "kind": null,
               "object": null, "path": format!("{top}/a.txt"), "state": "deleted"})
    );
    assert_eq!(at(".env")["state"], "secret");
    assert_eq!(at(".env")["object"], Value::Null);
    let paths: Vec<&str> = rows.iter().filter_map(|r| r["path"].as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted, "artifacts sort by path");

    let text = env.histor(&["trace", "--scope", "demo", &ws]);
    let text = String::from_utf8(text.stdout).unwrap();
    for line in [
        format!("artifact {top}/.env secret"),
        format!("artifact {top}/a.txt deleted"),
        format!("artifact {top}/n.txt present file {} bytes 15", &held[..19]),
    ] {
        assert!(text.lines().any(|l| l == line), "{line}\n{text}");
    }
}

/// §FS-restore.2 items 2 and 5 §FS-keep.9 item 4 §DF-disposal-latest: a
/// disposal is one coherent observation of its boundary, so restore composes
/// `workspace/latest/` from it: the uncommitted files at the top and each
/// contained root at its path under the boundary. The capture's own
/// omissions are in the manifest's `omitted` at their recovery-tree paths.
#[test]
fn a_disposal_restores_its_worktree_as_it_was() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-latest");
    let app = repo(&env.dir.join("app"), "sha1");
    fs::write(app.join(".gitignore"), "target/\n").unwrap();
    commit(&app, ".gitignore", "target/\n", "ignore");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("panta/p")).unwrap();
    fs::create_dir_all(wt.join("target")).unwrap();
    fs::write(wt.join("panta/p/demo.rhei.md"), "# demo\n").unwrap();
    fs::write(wt.join("target/out"), "built\n").unwrap();
    fs::write(wt.join("n.txt"), "uncommitted\n").unwrap();
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let k = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let record = k.json()["record"].as_str().unwrap().to_string();

    let out = env.histor(&["restore", "--scope", "demo", &record, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let latest = env.dir.join("out/workspace/latest");
    let read = |p: &str| fs::read_to_string(latest.join(p)).unwrap();
    assert_eq!(read("n.txt"), "uncommitted\n");
    assert_eq!(read("panta/p/demo.rhei.md"), "# demo\n");
    assert!(!latest.join("target").exists());

    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("out/manifest.json")).unwrap()).unwrap();
    let omitted = manifest["omitted"].as_array().unwrap();
    assert!(
        omitted.iter().all(|r| r["path"] != "workspace/latest"),
        "{omitted:?}"
    );
    let cache: Vec<&str> = omitted
        .iter()
        .filter(|r| r["reason"] == "rebuildable-cache")
        .map(|r| r["path"].as_str().unwrap())
        .collect();
    assert!(cache.contains(&"workspace/latest/target"), "{cache:?}");
    let obs = format!(
        "workspace/observations/{}/",
        record.trim_start_matches("record:")
    );
    assert!(
        cache
            .iter()
            .any(|p| p.starts_with(&obs) && p.ends_with("/target")),
        "{cache:?}"
    );
}

/// §FS-restore.2 item 2 §DF-disposal-latest: a root kept on its own before
/// its worktree is disposed counts as one root with the disposal that
/// contains it, so the earlier observation does not make the latest
/// ambiguous and `workspace/latest/` is the worktree as it was disposed.
#[test]
fn a_root_kept_before_its_disposal_does_not_make_the_latest_ambiguous() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-latest-kept");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("panta/p")).unwrap();
    fs::write(wt.join("panta/p/demo.rhei.md"), "# demo\n").unwrap();
    fs::write(wt.join("n.txt"), "uncommitted\n").unwrap();
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let k = keep(&env, &[wt.join("panta/p").to_str().unwrap()]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let k = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let record = k.json()["record"].as_str().unwrap().to_string();

    let out = env.histor(&["restore", "--scope", "demo", &record, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("out/manifest.json")).unwrap()).unwrap();
    let omitted = manifest["omitted"].as_array().unwrap();
    assert!(
        omitted.iter().all(|r| r["path"] != "workspace/latest"),
        "{omitted:?}"
    );
    let latest = env.dir.join("out/workspace/latest");
    let read = |p: &str| fs::read_to_string(latest.join(p)).unwrap();
    assert_eq!(read("n.txt"), "uncommitted\n");
    assert_eq!(read("panta/p/demo.rhei.md"), "# demo\n");
}

/// §FS-restore.2 items 2 and 5 §DF-disposal-latest: a disposal of a clean
/// worktree holds no file of its own, yet observes its boundary: restore
/// writes its observation directory empty and lays out an empty
/// `workspace/latest/`, so every `workspaces` row names a directory of the
/// recovery tree; a contained root is laid out at its path beside it.
#[test]
fn a_clean_worktrees_disposal_restores_as_an_empty_latest() {
    if !has_git() {
        return;
    }
    for root in [None, Some("panta/p/demo.rhei.md")] {
        let env = Env::new("dispose-clean-latest");
        let app = repo(&env.dir.join("app"), "sha1");
        let wt = env.dir.join("wt");
        git(
            &app,
            &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
        );
        let wt = fs::canonicalize(&wt).unwrap();
        let plans = wt.join("panta");
        match root {
            None => env.scope("demo", &[], &[&app], &[]),
            Some(p) => {
                fs::create_dir_all(wt.join("panta/p")).unwrap();
                fs::write(wt.join(p), "# demo\n").unwrap();
                env.scope("demo", &[&plans], &[&app], &[]);
            }
        }
        let k = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
        assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
        let record = k.json()["record"].as_str().unwrap().to_string();

        let out = env.histor(&["restore", "--scope", "demo", &record, "--to", "out"]);
        assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
        let dir = env.dir.join("out");
        let manifest: Value =
            serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        let omitted = manifest["omitted"].as_array().unwrap();
        assert!(
            omitted.iter().all(|r| r["path"] != "workspace/latest"),
            "{omitted:?}"
        );
        let rows = manifest["workspaces"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "{rows:?}");
        let head = format!("git:sha1:{}", git(&wt, &["rev-parse", "HEAD"]));
        for row in rows {
            let p = row["path"].as_str().unwrap();
            assert!(dir.join(p).is_dir(), "{p} is no directory");
            assert_eq!(row["head"], json!(head));
        }
        let latest = dir.join("workspace/latest");
        let laid: Vec<String> = fs::read_dir(&latest)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        match root {
            None => assert!(laid.is_empty(), "{laid:?}"),
            Some(p) => {
                assert_eq!(laid, ["panta"]);
                assert_eq!(fs::read_to_string(latest.join(p)).unwrap(), "# demo\n");
            }
        }
    }
}

/// §FS-restore.2 item 5: `workspace/latest/` lists the omissions of the
/// targets it lays out, here the root's coordination state, and no other: a
/// session kept in the same record, whose secret its capture omitted, is
/// listed under the observation alone, never at a path the root never had.
#[test]
fn the_latest_lists_no_omission_of_a_session_it_does_not_lay_out() {
    let (env, _plans, _root) = setup("latest-session-omission");
    let dir = env.dir.join("sessions/s-1");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(".env"), "TOKEN=SYNTHETIC-0201\n").unwrap();
    let r = keep(&env, &["--all"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let record = r.json()["record"].as_str().unwrap().to_string();

    let out = env.histor(&["restore", "--scope", "demo", &record, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let m: Value =
        serde_json::from_slice(&fs::read(env.dir.join("out/manifest.json")).unwrap()).unwrap();
    let omitted: Vec<String> = m["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["path"].as_str().map(String::from))
        .collect();
    let latest: Vec<&String> = omitted
        .iter()
        .filter(|p| p.starts_with("workspace/latest/"))
        .collect();
    assert_eq!(
        latest,
        [
            "workspace/latest/.rhei",
            "workspace/latest/demo.rhei.md.lock",
            "workspace/latest/runtime/dashboard.html"
        ],
        "{omitted:?}"
    );
    let prefix = format!("workspace/observations/{}/", &record["record:".len()..]);
    let secret = omitted
        .iter()
        .filter(|p| p.starts_with(&prefix) && p.ends_with("/.env"))
        .count();
    assert_eq!(secret, 1, "{omitted:?}");
}

/// §FS-restore.2 item 5 §DF-restore-run-from-evidence: a manifest row names
/// a run only where the evidence ties its file to that run: the transcript of
/// a session the accounting names under run `r1`, and an archive kept with
/// `--run`, as its capture records it. The boundary's uncommitted files, the
/// root's own files and a commit's bundle are no run's.
#[test]
fn restore_names_a_run_only_where_the_evidence_ties_the_file() {
    if !has_git() {
        return;
    }
    let env = Env::new("restore-run");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let transcript = env.dir.join("sessions/s-1.jsonl");
    let root = rhei_root(&wt.join("panta/p"), "s-1", &transcript);
    fs::write(root.join("runtime/run.json"), "{\"id\":\"r1\"}\n").unwrap();
    fs::write(
        root.join("runtime/accounting/invocations/i1.json"),
        format!(
            r#"{{"agent":"claude-code","run_id":"r1","cli_session":{{"id":"s-1","store_path":"{}"}}}}"#,
            transcript.display()
        ),
    )
    .unwrap();
    fs::write(wt.join("notes.txt"), "hand-edit\n").unwrap();
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let k = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let k = k.json();
    let record = k["record"].as_str().unwrap().to_string();
    let target = k["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["target"].as_str())
        .find(|t| t.starts_with("rhei:"))
        .unwrap()
        .to_string();
    let manifest = |to: &str| -> Value {
        serde_json::from_slice(&fs::read(env.dir.join(to).join("manifest.json")).unwrap()).unwrap()
    };

    let out = env.histor(&["restore", "--scope", "demo", &record, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let m = manifest("out");
    let files = m["files"].as_array().unwrap();
    for f in files {
        assert_eq!(f["run"], Value::Null, "{f}");
    }
    for kind in ["bundle", "file"] {
        assert!(files.iter().any(|f| f["kind"] == kind), "{kind}: {files:?}");
    }
    assert!(
        files
            .iter()
            .any(|f| f["path"] == "workspace/latest/notes.txt"),
        "{files:?}"
    );

    let r = keep(&env, &["--all"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let held = r.json()["record"].as_str().unwrap().to_string();
    let out = env.histor(&["restore", "--scope", "demo", &held, "--to", "root"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let m = manifest("root");
    let files = m["files"].as_array().unwrap();
    let r1 = format!("{target}/run/r1");
    for f in files {
        let want = if f["kind"] == "transcript" {
            json!(r1)
        } else {
            Value::Null
        };
        assert_eq!(f["run"], want, "{f}");
    }
    assert!(files.iter().any(|f| f["kind"] == "transcript"), "{files:?}");

    let tar = env.dir.join("a.tar");
    let bytes = ustar(&[("a", Some(b"a\n"))]);
    fs::write(&tar, &bytes).unwrap();
    let bin = fake_rhei(&env.dir, &"0".repeat(64));
    let digest = "c".repeat(64);
    let args = [
        "--json",
        "keep",
        "--scope",
        "demo",
        "--archive",
        tar.to_str().unwrap(),
        "--run",
        "run-42",
        "--digest",
        &digest,
    ];
    let a = env.histor_with(&args, &[("PATH", bin.to_str().unwrap())]);
    assert_eq!(a.code, 0, "{}", String::from_utf8_lossy(&a.stderr));
    let sel = format!("object:{}", sha256(&bytes));
    let out = env.histor(&["restore", "--scope", "demo", &sel, "--to", "arch"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stdout));
    let m = manifest("arch");
    let row = m["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "archive")
        .cloned()
        .unwrap();
    assert_eq!(row["run"], "run-42", "{row}");
}

/// §FS-sources.1 §DF-runs-from-accounting: a root's held records establish
/// its runs: each run its invocation records or `runtime/run.json` name is a
/// `run` node `part-of` the root with that record as evidence, its tasks are
/// the node's `tasks`, and each session is `part-of` its run, so a run
/// selector answers with the root and its sessions.
#[test]
fn a_root_establishes_its_runs_and_tasks() {
    let (env, _plans, root) = setup("root-runs");
    let transcript = env.dir.join("sessions/s-1.jsonl");
    let inv = root.join("runtime/accounting/invocations");
    fs::write(
        inv.join("i1.json"),
        format!(
            r#"{{"agent_family":"claude-code","run_id":"run-a","task_id":"demo.2","cli_session":{{"id":"s-1","store_path":"{}"}}}}"#,
            transcript.display()
        ),
    )
    .unwrap();
    fs::write(
        inv.join("i2.json"),
        r#"{"agent_family":"claude-code","run_id":"run-a","task_id":"demo.1","cli_session":{"id":"s-3"}}"#,
    )
    .unwrap();
    fs::write(root.join("runtime/run.json"), r#"{"id":"run-b"}"#).unwrap();
    let sel = root_selector(&env, &root);
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let trace = |q: &str| {
        let r = env.histor(&["trace", "--scope", "demo", q, "--json"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.json()
    };
    let run_a = format!("{sel}/run/run-a");
    let run_b = format!("{sel}/run/run-b");
    let t = trace(&run_a);
    let nodes = t["nodes"].as_array().unwrap();
    let node = |id: &str| nodes.iter().find(|n| n["id"] == id).cloned();
    assert_eq!(node(&run_a).unwrap()["kind"], "run", "{t}");
    assert_eq!(
        node(&run_a).unwrap()["attributes"]["tasks"],
        json!(["demo.1", "demo.2"])
    );
    assert_eq!(node(&sel).unwrap()["kind"], "root");
    assert_eq!(node(&run_b).unwrap()["kind"], "run");
    let rels = t["relations"].as_array().unwrap();
    let rel = |from: &str, to: &str| {
        rels.iter()
            .find(|r| r["from"] == from && r["to"] == to && r["type"] == "part-of")
            .cloned()
    };
    let a = rel(&run_a, &sel).expect("run-a part-of its root");
    assert_eq!(a["basis"], "recorded");
    assert_eq!(
        a["evidence"]["locator"],
        "runtime/accounting/invocations/i1.json"
    );
    let b = rel(&run_b, &sel).expect("run-b part-of its root");
    assert_eq!(b["evidence"]["locator"], "runtime/run.json");
    for s in ["s-1", "s-3"] {
        let session = format!("session:{origin}/claude-code/{s}");
        assert!(rel(&session, &run_a).is_some(), "{session} part-of run-a");
    }
}

/// §FS-sources.1 §FS-trace.4 §DF-session-names-its-tasks: a session node's
/// `tasks` attribute names the `task_id`s of the invocation records that name
/// it, left out when they name none, and the text model row lists its
/// transcripts, so a trace answers which session ran a task.
#[test]
fn a_session_names_its_tasks_and_a_model_row_its_transcripts() {
    let (env, _plans, root) = setup("root-session-tasks");
    let inv = root.join("runtime/accounting/invocations");
    let name = |file: &str, task: &str, id: &str| {
        let t = env.dir.join(format!("sessions/{id}.jsonl"));
        fs::write(&t, format!("{{\"sessionId\":\"{id}\"}}\n")).unwrap();
        fs::write(
            inv.join(file),
            format!(
                r#"{{"agent_family":"claude-code","model":"m-1","state":"statement","run_id":"r1","task_id":"{task}","cli_session":{{"id":"{id}","store_path":"{}"}}}}"#,
                t.display()
            ),
        )
        .unwrap();
    };
    name("i1.json", "open", "s-1");
    name("i2.json", "round-2", "s-2");
    name("i3.json", "retry", "s-2");
    name("i4.json", "", "s-3");
    let sel = root_selector(&env, &root);
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let s1 = format!("session:{origin}/claude-code/s-1");
    let s2 = format!("session:{origin}/claude-code/s-2");
    let j = env.histor(&["trace", "--scope", "demo", &s2, "--json"]);
    assert_eq!(j.code, 0, "{}", String::from_utf8_lossy(&j.stderr));
    let t = j.json();
    let tasks = |id: &str| {
        t["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id)
            .unwrap()["attributes"]["tasks"]
            .clone()
    };
    assert_eq!(tasks(&s2), json!(["retry", "round-2"]), "{t}");
    assert_eq!(tasks(&s1), json!(["open"]), "{t}");
    // A session its records name no task of carries no attribute.
    assert_eq!(
        tasks(&format!("session:{origin}/claude-code/s-3")),
        Value::Null
    );
    let r = env.histor(&["trace", "--scope", "demo", &s2, "--models"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let text = String::from_utf8_lossy(&r.stdout);
    let lines: Vec<&str> = text.lines().collect();
    let node = format!("node session {s2} tasks retry,round-2");
    assert!(lines.contains(&node.as_str()), "{text}");
    let model = format!(
        "model statement m-1 claude-code {sel}/run/r1 invocations 4 unknown_count 4 transcripts {s1},{s2},\
         session:{origin}/claude-code/s-3"
    );
    assert!(lines.contains(&model.as_str()), "{text}");
}

/// §FS-sources.1 §DF-runs-from-run-reports: a run rhei's history report
/// `runtime/run-reports/<timestamp>-<run-id>.md` names, with no invocation
/// record or `runtime/run.json` naming it, is still a `run` node `part-of`
/// the root with that report as evidence, so its selector answers against the
/// held root instead of `no_record`; a run named by both keeps its record.
#[test]
fn a_run_named_only_by_its_run_report_is_established() {
    let (env, _plans, root) = setup("root-run-report");
    fs::write(root.join("runtime/run.json"), r#"{"id":"b2c4e6"}"#).unwrap();
    let reports = root.join("runtime/run-reports");
    fs::create_dir_all(&reports).unwrap();
    fs::write(
        reports.join("2026-01-02T03-04-05Z-a1b2c3.md"),
        "# Run Report\n\nRun: 2026-01-02T03:04:05Z / a1b2c3\n",
    )
    .unwrap();
    fs::write(
        reports.join("2026-01-03T03-04-05Z-b2c4e6.md"),
        "# Run Report\n\nRun: 2026-01-03T03:04:05Z / b2c4e6\n",
    )
    .unwrap();
    let sel = root_selector(&env, &root);
    let t = env
        .histor(&["trace", "--scope", "demo", &sel, "--json"])
        .json();
    let runs: Vec<&str> = t["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "run")
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    let run_a = format!("{sel}/run/a1b2c3");
    let run_b = format!("{sel}/run/b2c4e6");
    assert_eq!(runs, [run_a.as_str(), run_b.as_str()], "{t}");
    let r = env.histor(&["trace", "--scope", "demo", &run_a, "--json"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let t = r.json();
    assert_ne!(t["status"], "no_record", "{t}");
    let rel = |from: &str| {
        t["relations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["from"] == from && r["to"] == sel.as_str() && r["type"] == "part-of")
            .cloned()
            .unwrap_or_else(|| panic!("{from} part-of its root: {t}"))
    };
    let a = rel(&run_a);
    assert_eq!(a["basis"], "recorded");
    assert_eq!(
        a["evidence"]["locator"],
        "runtime/run-reports/2026-01-02T03-04-05Z-a1b2c3.md"
    );
    assert_eq!(rel(&run_b)["evidence"]["locator"], "runtime/run.json");
}

/// §FS-identifiers.1 §FS-identifiers.2 §FS-sources.1 §FS-sources.3
/// §DF-empty-id-names-none: an empty `run_id`, `id`, `task_id`,
/// `cli_session.id` or `agent_family` names nothing, as an absent one does, so
/// keep and trace print no selector with an empty component and every node an
/// answer prints can be queried; an empty family falls back to `agent`.
#[test]
fn an_empty_id_names_no_run_or_session() {
    let (env, _plans, root) = setup("root-empty-ids");
    let inv = root.join("runtime/accounting/invocations");
    fs::write(
        inv.join("i2.json"),
        r#"{"agent":"codex","run_id":"","task_id":"t1","cli_session":{"id":""}}"#,
    )
    .unwrap();
    fs::write(
        inv.join("i3.json"),
        r#"{"agent_family":"","agent":"codex","run_id":"run-c","task_id":"","cli_session":{"id":"s-9"}}"#,
    )
    .unwrap();
    fs::write(root.join("runtime/run.json"), r#"{"id":""}"#).unwrap();
    let sel = root_selector(&env, &root);
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let all = keep(&env, &["--all"]).json();
    for item in all["items"].as_array().unwrap() {
        let target = item["target"].as_str().unwrap();
        assert!(!target.ends_with('/') && !target.contains("//"), "{all}");
    }
    let t = env
        .histor(&["trace", "--scope", "demo", &sel, "--json"])
        .json();
    let nodes = t["nodes"].as_array().unwrap();
    let run_c = format!("{sel}/run/run-c");
    let runs: Vec<&Value> = nodes.iter().filter(|n| n["kind"] == "run").collect();
    assert_eq!(runs.len(), 1, "{t}");
    assert_eq!(runs[0]["id"], run_c.as_str(), "{t}");
    assert_eq!(runs[0]["attributes"]["tasks"], json!([]), "{t}");
    let s9 = format!("session:{origin}/codex/s-9");
    assert!(
        t["relations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["from"] == s9.as_str()
                && r["to"] == run_c.as_str()
                && r["type"] == "part-of"),
        "{t}"
    );
    for n in nodes {
        let id = n["id"].as_str().unwrap();
        let r = env.histor(&["trace", "--scope", "demo", id, "--json"]);
        assert_ne!(r.code, 2, "{id}: {}", String::from_utf8_lossy(&r.stdout));
    }
}

/// §FS-sources.1 §FS-sources.5 item 3 §FS-coverage.1
/// §DF-uncovered-agent-task-is-a-gap: an agent task the root's own spawn
/// records show ran, but that no invocation record names, keeps the run's
/// `tasks` to the accounting and makes the root's `accounting` row a gap
/// naming the spawn record; a program spawn, which writes no invocation
/// record, and a covered agent task are no gap.
#[test]
fn an_agent_spawn_without_accounting_is_a_named_gap() {
    let (env, _plans, root) = setup("root-uncovered");
    let inv = root.join("runtime/accounting/invocations");
    fs::write(
        inv.join("i2.json"),
        r#"{"agent":"a-1","run_id":"r1","task_id":"t1"}"#,
    )
    .unwrap();
    let spawns = root.join("runtime/spawns");
    fs::create_dir_all(&spawns).unwrap();
    let spawn = |name: &str, kind: &str, task: &str| {
        let body = format!(r#"{{"kind":"{kind}","worker":"w","task":"{task}","code":0}}"#);
        fs::write(spawns.join(name), body).unwrap();
    };
    spawn("task-t1.json", "agent", "t1");
    spawn("task-t2.json", "agent", "t2");
    spawn("task-t3.json", "program", "t3");
    let sel = root_selector(&env, &root);
    let t = env
        .histor(&["trace", "--scope", "demo", &sel, "--json"])
        .json();
    let run = t["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["kind"] == "run")
        .cloned()
        .unwrap();
    assert_eq!(run["attributes"]["tasks"], json!(["t1"]), "{t}");
    let acc: Vec<&Value> = t["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["source"] == "accounting" && r["subject"] == sel.as_str())
        .collect();
    assert_eq!(acc.len(), 1, "{t}");
    assert_eq!(acc[0]["state"], "gap", "{t}");
    assert_eq!(
        acc[0]["reason"],
        "1 of 2 agent spawns without invocation records: runtime/spawns/task-t2.json",
        "{t}"
    );
    fs::write(
        inv.join("i3.json"),
        r#"{"agent":"a-2","run_id":"r1","task_id":"t2"}"#,
    )
    .unwrap();
    let again = root_selector(&env, &root);
    let t = env
        .histor(&["trace", "--scope", "demo", &again, "--json"])
        .json();
    let acc = t["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["source"] == "accounting" && r["subject"] == again.as_str())
        .cloned()
        .unwrap();
    assert_eq!(acc["state"], "present", "{t}");
}

/// §FS-sources.1 §FS-trace.4 §FS-trace.5 §DF-model-row-names-its-run: a
/// model row names what it counts. A run query reaches the whole root, yet
/// run r1's row counts r1's invocation and spend alone, its sibling run's
/// row names r2, and a record naming no run counts under the root.
#[test]
fn a_model_row_names_the_run_or_root_it_counts() {
    let (env, _plans, root) = setup("root-model-subject");
    let inv = root.join("runtime/accounting/invocations");
    let write = |name: &str, run: &str, micro: u32| {
        let body = format!(
            r#"{{"agent":"a-1","agent_family":"claude-code","model":"m-1","state":"implement",{run}"task_id":"t1","pricing":{{"status":"priced","currency":"USD","amount_micro":{micro}}}}}"#
        );
        fs::write(inv.join(name), body).unwrap();
    };
    write("i1.json", r#""run_id":"r1","#, 100);
    write("i2.json", r#""run_id":"r2","#, 200);
    write("i3.json", "", 7);
    let sel = root_selector(&env, &root);
    let run = format!("{sel}/run/r1");
    let r = env.histor(&["trace", "--scope", "demo", &run, "--json"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let got: Vec<Value> = v["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| json!([m["subject"], m["invocations"], m["known_micro_usd"]]))
        .collect();
    let want = vec![
        json!([sel, "1", "7"]),
        json!([run, "1", "100"]),
        json!([format!("{sel}/run/r2"), "1", "200"]),
    ];
    assert_eq!(got, want, "{v}");
    let text = env.histor(&["trace", "--scope", "demo", &run, "--models"]);
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    let line = format!(
        "model implement m-1 claude-code {run} invocations 1 known_micro_usd 100 unknown_count 0"
    );
    assert!(text.lines().any(|l| l == line), "{text}");
}

/// §FS-sources.1 §FS-coverage.6 §DF-models-from-accounting: a root's
/// invocation records establish its model rows, one per (state, model,
/// harness), with exact recorded micro-USD apart from a count of unknown
/// costs and the sessions the records name; a newer capture of the root
/// replaces the older rows, so spend is never counted twice.
#[test]
fn a_root_establishes_its_model_rows() {
    let (env, _plans, root) = setup("root-models");
    let inv = root.join("runtime/accounting/invocations");
    let write = |name: &str, body: &str| fs::write(inv.join(name), body).unwrap();
    write(
        "i1.json",
        r#"{"agent":"a-1","agent_family":"claude-code","model":"m-1","state":"implement","run_id":"r1","task_id":"t1","cli_session":{"id":"s-1"},"pricing":{"status":"unpriced","currency":"USD","price_book_id":"pb"}}"#,
    );
    write(
        "i2.json",
        r#"{"agent":"a-1","agent_family":"claude-code","model":"m-1","state":"implement","run_id":"r1","task_id":"t2","pricing":{"status":"priced","currency":"USD","amount_micro":250000,"priced_amount_micro":250000,"price_book_id":"pb"}}"#,
    );
    write(
        "i3.json",
        r#"{"agent":"codex","model":"m-2","state":"review","run_id":"r1","task_id":"t3","pricing":{"status":"partial-price","currency":"USD","priced_amount_micro":7,"price_book_id":"pb"}}"#,
    );
    let sel = root_selector(&env, &root);
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let models = || {
        let r = env.histor(&["trace", "--scope", "demo", &sel, "--json"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.json()["models"].clone()
    };
    let row = |role: &str, model: &str, harness: &str, n: &str, known: Value, unknown: &str| {
        let transcripts = if role == "implement" {
            json!([format!("session:{origin}/claude-code/s-1")])
        } else {
            json!([])
        };
        (
            json!([
                role,
                model,
                harness,
                "invocation",
                n,
                known,
                unknown,
                [],
                transcripts
            ]),
            "runtime/accounting/invocations/".to_string()
                + if role == "implement" {
                    "i1.json"
                } else {
                    "i3.json"
                },
        )
    };
    let check = |got: &Value, want: Vec<(Value, String)>| {
        let rows = got.as_array().unwrap();
        assert_eq!(rows.len(), want.len(), "{got}");
        for (r, (w, locator)) in rows.iter().zip(want) {
            let keys = [
                "role",
                "model",
                "harness",
                "source_unit",
                "invocations",
                "known_micro_usd",
                "unknown_count",
                "prompts",
                "transcripts",
            ];
            let fields: Vec<Value> = keys.iter().map(|k| r[*k].clone()).collect();
            assert_eq!(Value::Array(fields), w, "{got}");
            assert_eq!(r["evidence"]["locator"], locator.as_str(), "{got}");
            assert!(r["evidence"]["record"].is_string(), "{got}");
        }
    };
    check(
        &models(),
        vec![
            row("implement", "m-1", "claude-code", "2", json!("250000"), "1"),
            row("review", "m-2", "codex", "1", Value::Null, "1"),
        ],
    );
    let text = env.histor(&["trace", "--scope", "demo", &sel, "--models"]);
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    let line = format!(
        "model implement m-1 claude-code {sel}/run/r1 invocations 2 known_micro_usd 250000 unknown_count 1 \
         transcripts session:{origin}/claude-code/s-1"
    );
    assert!(text.lines().any(|l| l == line), "{text}");
    // A later invocation and a second keep: the newer capture's rows replace
    // the older ones instead of adding to them. §FS-coverage.6 item 4
    write(
        "i4.json",
        r#"{"agent_family":"claude-code","model":"m-1","state":"implement","run_id":"r1","task_id":"t4","pricing":{"status":"priced","currency":"USD","amount_micro":100,"priced_amount_micro":100,"price_book_id":"pb"}}"#,
    );
    let again = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(again.code, 0, "{}", String::from_utf8_lossy(&again.stderr));
    check(
        &models(),
        vec![
            row("implement", "m-1", "claude-code", "3", json!("250100"), "1"),
            row("review", "m-2", "codex", "1", Value::Null, "1"),
        ],
    );
}

/// §FS-workspace.2 item 1 §FS-privacy.3: git decides what is authored. A
/// tracked edit and untracked files are held whatever their directory or
/// name (`build/`, `dist/`, a file named `build`, `credentials.rs`); only an
/// ignored path under a cache directory is a `rebuildable-cache` omission and
/// only a secrets file by its whole name is a `secret` omission.
#[test]
fn dispose_holds_authored_files_under_cache_and_secret_like_names() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-names");
    let app = repo(&env.dir.join("app"), "sha1");
    fs::create_dir_all(app.join("lib/build")).unwrap();
    fs::write(app.join(".gitignore"), "target/\n").unwrap();
    commit(&app, ".gitignore", "target/\n", "ignore");
    commit(&app, "lib/build/mod.rs", "fn a() {}\n", "lib");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let authored = [
        "lib/build/mod.rs",
        "scripts/build",
        "docs/dist/notes.md",
        "src/credentials.rs",
    ];
    for p in authored {
        fs::create_dir_all(wt.join(p).parent().unwrap()).unwrap();
        fs::write(wt.join(p), format!("// synthetic {p}\n")).unwrap();
    }
    fs::write(wt.join(".env"), "TOKEN=synthetic\n").unwrap();
    fs::create_dir_all(wt.join("target/debug")).unwrap();
    fs::write(wt.join("target/debug/x"), "cache").unwrap();
    rhei_root(
        &wt.join("panta/p"),
        "s-4",
        &env.dir.join("sessions/s-4.jsonl"),
    );
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held");
    let record = v["record"].as_str().unwrap();
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let top = ws.replace('%', "%25").replace('/', "%2F");
    let paths: Vec<String> = tree(&env, "demo", record)
        .into_iter()
        .map(|e| e.0)
        .collect();
    for p in authored {
        assert!(paths.contains(&format!("{top}/{p}")), "{p}: {paths:?}");
    }
    let omitted: Vec<(String, String)> = body(&env, "demo", record)["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| {
            let rel = o["path"]
                .as_str()
                .unwrap()
                .strip_prefix(&format!("{top}/"))?;
            Some((rel.to_string(), o["reason"].as_str().unwrap().to_string()))
        })
        .collect();
    assert_eq!(
        omitted,
        vec![
            (".env".to_string(), "secret".to_string()),
            ("target".to_string(), "rebuildable-cache".to_string()),
        ]
    );
}

/// §FS-workspace.2 item 3 §DF-dispose-holds-head: a disposal records the
/// worktree's HEAD and holds, as produced revisions in the same record, the
/// HEAD and local-branch tips no remote-tracking ref and no custodian reaches:
/// a detached commit and an unpushed branch are held, a pushed tip is not.
#[test]
fn dispose_holds_head_and_commits_no_remote_keeps() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-head");
    let app = repo(&env.dir.join("app"), "sha1");
    let pushed = commit(&app, "a.txt", "a\n", "init");
    git(&app, &["update-ref", "refs/remotes/origin/main", &pushed]);
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let branch = commit(&wt, "x.txt", "x\n", "x");
    git(&wt, &["checkout", "-q", "--detach"]);
    let detached = commit(&wt, "d.txt", "d\n", "d");
    fs::write(wt.join("n.txt"), "n\n").unwrap();
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held");
    let mut targets: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    targets.sort_unstable();
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let mut want = vec![
        format!("git:sha1:{branch}"),
        format!("git:sha1:{detached}"),
        ws.clone(),
    ];
    want.sort();
    assert_eq!(targets, want);

    let items = body(&env, "demo", v["record"].as_str().unwrap())["details"]["items"].clone();
    let items = items.as_array().unwrap();
    let w = items.iter().find(|i| i["target"] == ws.as_str()).unwrap();
    assert_eq!(w["head"], format!("git:sha1:{detached}"));
    for oid in [&branch, &detached] {
        let g = items
            .iter()
            .find(|i| i["target"] == format!("git:sha1:{oid}").as_str())
            .unwrap();
        assert_eq!(
            (g["role"].as_str(), g["status"].as_str()),
            (Some("produced"), Some("held"))
        );
    }
    assert!(!items.iter().any(|i| i["oid"] == pushed.as_str()));
}

/// §FS-workspace.2 item 3 §FS-revisions.7 item 2 §DF-dispose-observes-refs:
/// each tip a disposal holds records the refs it was read under as
/// `observed_on`, `HEAD` for the worktree's HEAD and each branch whose tip it
/// is, so trace of the workspace says which held commit its files apply to and
/// which branch each tip was, once the worktree and its branch are gone.
#[test]
fn a_disposal_records_the_refs_each_held_tip_was_read_under() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-observed");
    let app = repo(&env.dir.join("app"), "sha1");
    let main = git(&app, &["rev-parse", "HEAD"]);
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let branch = commit(&wt, "x.txt", "x\n", "on w");
    git(&wt, &["checkout", "-q", "--detach"]);
    let detached = commit(&wt, "d.txt", "d\n", "detached");
    fs::write(wt.join("n.txt"), "n\n").unwrap();
    let wt2 = env.dir.join("wt2");
    git(
        &app,
        &[
            "worktree",
            "add",
            "-q",
            wt2.to_str().unwrap(),
            "-b",
            "v",
            &main,
        ],
    );
    let wt2 = fs::canonicalize(&wt2).unwrap();
    let attached = commit(&wt2, "v.txt", "v\n", "on v");
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let r2 = keep(
        &env,
        &["--dispose", wt2.to_str().unwrap(), "--require-held"],
    );
    assert_eq!(r2.code, 0, "{}", String::from_utf8_lossy(&r2.stderr));
    git(
        &app,
        &["worktree", "remove", "--force", wt.to_str().unwrap()],
    );
    git(&app, &["branch", "-q", "-D", "w"]);

    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let t = env.histor(&["trace", "--scope", "demo", &ws, "--json"]);
    let nodes = t.json()["nodes"].clone();
    let on = |oid: &str| {
        nodes
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == format!("git:sha1:{oid}").as_str())
            .map(|n| n["attributes"]["observed_on"].clone())
    };
    assert_eq!(on(&detached), Some(json!(["HEAD"])));
    assert_eq!(on(&branch), Some(json!(["refs/heads/w"])));
    assert_eq!(on(&main), Some(json!(["refs/heads/main"])));
    let text = env.histor(&["trace", "--scope", "demo", &ws]);
    let text = String::from_utf8_lossy(&text.stdout);
    let short = &detached[..12];
    assert!(
        text.lines().any(
            |l| l.starts_with(&format!("node revision git:sha1:{short}"))
                && l.contains("observed_on HEAD")
        ),
        "{text}"
    );

    // An attached HEAD is read under HEAD and the branch it is on.
    let items =
        body(&env, "demo", r2.json()["record"].as_str().unwrap())["details"]["items"].clone();
    let item = |t: &str| {
        items
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["target"] == t)
            .cloned()
            .unwrap()
    };
    let rev = format!("git:sha1:{attached}");
    let t = env.histor(&["trace", "--scope", "demo", &rev, "--json"]);
    assert_eq!(
        t.json()["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == rev.as_str())
            .map(|n| n["attributes"]["observed_on"].clone()),
        Some(json!(["HEAD", "refs/heads/v"]))
    );
    let ws2 = format!(
        "workspace:{}",
        wt2.display().to_string().replace('/', "%2F")
    );
    assert_eq!(item(&ws2)["head"], rev.as_str());
}

/// §FS-workspace.2 item 3 §FS-restore.5 §DF-dispose-names-unheld-head: when a
/// remote-tracking ref keeps the disposed worktree's HEAD, the disposal holds
/// no revision for it, yet names it: trace of the workspace lists the head
/// with the refs it was read under, so the reader sees who kept the base, and
/// a restore of the disposal carries its `code_unheld` gap. The head does not
/// reach the disposal: trace of the commit stays `no_record`.
#[test]
fn a_disposal_names_a_head_a_remote_keeps() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-unheld-head");
    let app = repo(&env.dir.join("app"), "sha1");
    let base = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["update-ref", "refs/remotes/origin/main", &base]);
    let wt = env.dir.join("wt");
    git(
        &app,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            wt.to_str().unwrap(),
            "origin/main",
        ],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::write(wt.join("a.txt"), "edit\n").unwrap();
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["items"].as_array().unwrap().len(), 1, "{v}");
    let record = v["record"].as_str().unwrap().to_string();
    git(
        &app,
        &["worktree", "remove", "--force", wt.to_str().unwrap()],
    );

    let rev = format!("git:sha1:{base}");
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let t = env
        .histor(&["trace", "--scope", "demo", &ws, "--json"])
        .json();
    let node = t["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == rev.as_str())
        .cloned();
    assert_eq!(
        node.map(|n| n["attributes"]["observed_on"].clone()),
        Some(json!([
            "HEAD",
            "refs/heads/main",
            "refs/remotes/origin/main"
        ])),
        "{t}"
    );
    let text = env.histor(&["trace", "--scope", "demo", &ws]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.lines().any(
            |l| l.starts_with(&format!("node revision git:sha1:{}", &base[..12]))
                && l.contains("refs/remotes/origin/main")
        ),
        "{text}"
    );

    let out = env.histor(&["restore", "--scope", "demo", &record, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
    let m: Value =
        serde_json::from_slice(&fs::read(env.dir.join("out/manifest.json")).unwrap()).unwrap();
    let gaps: Vec<&Value> = m["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["subject"] == rev.as_str())
        .collect();
    assert_eq!(gaps.len(), 1, "{m}");
    assert_eq!(gaps[0]["code"], "code_unheld");

    let t = env
        .histor(&["trace", "--scope", "demo", &rev, "--json"])
        .json();
    assert_eq!(t["status"], "no_record", "{t}");
}

/// §FS-workspace.2 item 3 §DF-dispose-holds-own-repository: disposing a
/// repository's own checkout deletes its git directory, so every commit git
/// still reaches only there (the stash, an unpushed tag's commit, a
/// reflog-only commit, another worktree's HEAD) is held in the same record,
/// and trace finds each; a commit the remote keeps is not copied.
#[test]
fn disposing_a_main_checkout_holds_what_only_its_git_directory_keeps() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-main");
    let app = fs::canonicalize(repo(&env.dir.join("app"), "sha1")).unwrap();
    let pushed = git(&app, &["rev-parse", "HEAD"]);
    git(&app, &["update-ref", "refs/remotes/origin/main", &pushed]);
    fs::write(app.join("s.txt"), "wip\n").unwrap();
    git(&app, &["add", "s.txt"]);
    git(&app, &["stash", "-q"]);
    let stash = git(&app, &["rev-parse", "refs/stash"]);
    let tagged = commit(&app, "r.txt", "r\n", "release");
    git(&app, &["tag", "-a", "v1", "-m", "v1"]);
    git(&app, &["reset", "-q", "--hard", &pushed]);
    let orphan = commit(&app, "o.txt", "o\n", "orphan");
    git(&app, &["reset", "-q", "--hard", &pushed]);
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", "--detach", wt.to_str().unwrap()],
    );
    let other = commit(&wt, "w.txt", "w\n", "other");
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &[]);

    let r = keep(
        &env,
        &["--dispose", app.to_str().unwrap(), "--require-held"],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held");
    let mut targets: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    targets.sort_unstable();
    let ws = format!(
        "workspace:{}",
        app.display().to_string().replace('/', "%2F")
    );
    let mut want: Vec<String> = [&stash, &tagged, &orphan, &other]
        .iter()
        .map(|o| format!("git:sha1:{o}"))
        .chain([ws])
        .collect();
    want.sort();
    assert_eq!(targets, want);
    // Each names the ref it was read under. §DF-dispose-observes-refs
    for (oid, name) in [(&stash, "refs/stash"), (&tagged, "refs/tags/v1")] {
        let id = format!("git:sha1:{oid}");
        let t = env.histor(&["trace", "--scope", "demo", &id, "--json"]);
        let v = t.json();
        assert_ne!(v["status"], "no_record", "{oid}");
        let node = v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id.as_str());
        assert_eq!(node.unwrap()["attributes"]["observed_on"], json!([name]));
    }
}

/// §FS-keep.1 §FS-keep.3 item 5 §FS-workspace.2 §DF-dispose-takes-work: a
/// disposal takes `--work W` as a target keep does, so the record names the
/// work begun in that worktree, every item is `part-of` it, and trace of the
/// work reaches the held files; without it, nothing joins the bind's
/// worktree path to the disposal.
#[test]
fn a_disposal_takes_the_work_begun_in_its_worktree() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-work");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("panta")).unwrap();
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let b = env.histor(&["begin", "--scope", "demo", "--repo", wt.to_str().unwrap()]);
    assert_eq!(b.code, 0, "{}", String::from_utf8_lossy(&b.stderr));
    let w = b.out().trim().to_string();
    fs::write(wt.join("n.txt"), "edit\n").unwrap();
    let held = format!("object:{}", sha256(b"edit\n"));
    let artifacts = |sel: &str| -> Vec<String> {
        let t = env
            .histor(&["--json", "trace", "--scope", "demo", sel])
            .json();
        t["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|a| a["object"].as_str().map(String::from))
            .collect()
    };
    assert!(!artifacts(&w).contains(&held));

    let dir = wt.to_str().unwrap();
    let r = keep(&env, &["--dispose", dir, "--require-held", "--work", &w]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let record = v["record"].as_str().unwrap();
    assert_eq!(read_record(&env.vault("demo"), record)["work"], json!([w]));
    let b = body(&env, "demo", record);
    for item in v["items"].as_array().unwrap() {
        let target = item["target"].as_str().unwrap();
        let joined = b["relations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["from"] == target && r["type"] == "part-of" && r["to"] == w.as_str());
        assert!(joined, "{target} is not part-of {w}");
    }
    assert!(artifacts(&w).contains(&held));

    let bad = keep(&env, &["--dispose", dir, "--work", "not-a-work"]);
    assert_eq!(
        (bad.code, bad.error()["code"].clone()),
        (2, json!("selector_invalid"))
    );
}

/// §FS-workspace.2 §FS-trace.9 item 6 §DF-dispose-covers-workspace: a held
/// disposal is a workspace observation. Its workspace item carries a
/// `workspace` row in state `present`, so trace of the work it is `part-of`
/// grades the required source covered, even with no rhei root in the worktree.
#[test]
fn a_disposal_covers_the_workspace_of_its_work() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-covers");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("panta")).unwrap();
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let b = env.histor(&["begin", "--scope", "demo", "--repo", wt.to_str().unwrap()]);
    assert_eq!(b.code, 0, "{}", String::from_utf8_lossy(&b.stderr));
    let w = b.out().trim().to_string();
    fs::write(wt.join("n.txt"), "edit\n").unwrap();
    let dir = wt.to_str().unwrap();
    let r = keep(&env, &["--dispose", dir, "--require-held", "--work", &w]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let ws = format!("workspace:{}", dir.replace('/', "%2F"));
    let t = env
        .histor(&["--json", "trace", "--scope", "demo", &w])
        .json();
    let rows: Vec<(String, String)> = t["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["source"] == "workspace")
        .map(|c| {
            (
                c["subject"].as_str().unwrap().to_string(),
                c["state"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(rows, vec![(ws, "present".to_string())], "{t}");
    let gap = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["detail"] == "required source workspace is gap");
    assert!(!gap, "{t}");
}

/// §FS-workspace.2 item 2 §DF-dispose-refuses-nested-repositories: a nested
/// repository refuses the disposal with `ownership_unknown` and appends
/// nothing, whether git lists it ignored or untracked; its commits are not the
/// worktree's. One inside a cache directory goes with the cache omission.
#[test]
fn dispose_refuses_a_nested_repository() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-nested");
    let app = repo(&env.dir.join("app"), "sha1");
    commit(&app, ".gitignore", "scratch/\nnode_modules/\n", "ignore");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &[]);
    let vault = env.vault("demo");
    let nested = |rel: &str| {
        let dep = wt.join(rel);
        fs::create_dir_all(&dep).unwrap();
        git(&dep, &["init", "-q", "-b", "main"]);
        commit(&dep, "lib.txt", "v1\n", "only-here");
        dep
    };
    let dispose = || keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);

    let cached = nested("node_modules/dep");
    let before = head(&vault);
    for rel in ["scratch/dep", "dep"] {
        let dep = nested(rel);
        let r = dispose();
        assert_eq!(r.code, 1, "{rel}: {}", String::from_utf8_lossy(&r.stdout));
        assert_eq!(r.error()["code"], "ownership_unknown", "{rel}");
        assert_eq!(head(&vault), before, "{rel}: nothing appended");
        assert!(dep.join(".git").is_dir(), "{rel}: the files stay");
        fs::remove_dir_all(&dep).unwrap();
    }

    let r = dispose();
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let omitted = body(&env, "demo", r.json()["record"].as_str().unwrap())["omitted"].clone();
    let reasons: Vec<&str> = omitted
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["reason"].as_str().unwrap())
        .collect();
    assert_eq!(reasons, ["rebuildable-cache"]);
    assert!(cached.join(".git").is_dir());
}

/// §FS-workspace.2 item 2 §DF-dispose-refuses-nested-repositories: a nested
/// repository inside a contained root is left to the root's capture, which
/// omits its `.git` as `git-repository` exactly as keeping the root alone
/// does; the disposal around the root holds instead of refusing.
#[test]
fn dispose_leaves_a_nested_repository_in_a_contained_root_to_the_root() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-nested-in-root");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let root = wt.join("panta/p");
    let clone = root.join("runtime/clone");
    fs::create_dir_all(&clone).unwrap();
    fs::write(root.join("p.rhei.md"), "P\n").unwrap();
    git(&clone, &["init", "-q", "-b", "main"]);
    commit(&clone, "lib.txt", "v1\n", "only-here");
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let reasons = |v: &Value| -> Vec<(String, String)> {
        v["omitted"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| {
                let p = o["path"].as_str().unwrap();
                let tail = p.rsplit_once("/runtime/").map_or(p, |(_, t)| t);
                (tail.to_string(), o["reason"].as_str().unwrap().to_string())
            })
            .collect()
    };

    let alone = keep(&env, &["--scope", "demo", root.to_str().unwrap()]);
    assert_eq!(alone.code, 0, "{}", String::from_utf8_lossy(&alone.stderr));
    let want = vec![("clone/.git".to_string(), "git-repository".to_string())];
    assert_eq!(reasons(&alone.json()), want);

    let args = ["--scope", "demo", "--dispose", wt.to_str().unwrap()];
    let r = keep(&env, &[&args[..], &["--require-held"]].concat());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stdout));
    assert_eq!(r.json()["status"], "held");
    assert_eq!(reasons(&r.json()), want);
    assert!(clone.join(".git").is_dir(), "the disposal deletes nothing");
}

/// §FS-workspace.2 item 2 §DF-dispose-refuses-nested-repositories: a
/// submodule checked out in a linked worktree keeps its repository under the
/// worktree's git directory, which the removal deletes, so it refuses as a
/// nested repository, as `git worktree remove` does: clean, with a commit
/// only it holds, and deinitialized while its repository stays behind.
#[test]
fn dispose_refuses_a_submodule() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-submodule");
    let lib = repo(&env.dir.join("lib"), "sha1");
    let app = repo(&env.dir.join("app"), "sha1");
    let file = ["-c", "protocol.file.allow=always"];
    git(
        &app,
        &[
            &file[..],
            &["submodule", "add", "-q", lib.to_str().unwrap(), "sub"],
        ]
        .concat(),
    );
    git(&app, &["commit", "-q", "-m", "sub"]);
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    git(
        &wt,
        &[&file[..], &["submodule", "update", "--init", "-q"]].concat(),
    );
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &[]);
    let vault = env.vault("demo");
    let before = head(&vault);
    let refuses = |case: &str| {
        let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
        assert_eq!(r.code, 1, "{case}: {}", String::from_utf8_lossy(&r.stdout));
        assert_eq!(r.error()["code"], "ownership_unknown", "{case}");
        assert_eq!(head(&vault), before, "{case}: nothing appended");
    };

    refuses("clean");
    let only = commit(
        &wt.join("sub"),
        "l.txt",
        "l2\n",
        "only-in-worktree-submodule",
    );
    refuses("a commit only the submodule holds");
    git(&wt, &["submodule", "deinit", "-q", "-f", "sub"]);
    let modules = PathBuf::from(git(&wt, &["rev-parse", "--absolute-git-dir"])).join("modules");
    assert!(modules.is_dir());
    refuses("deinitialized");
    assert_eq!(
        git(&modules.join("sub"), &["cat-file", "-t", &only]),
        "commit"
    );

    fs::remove_dir_all(&modules).unwrap();
    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
}

/// §FS-workspace.2 item 1 §DF-dispose-records-deletions: a tracked file the
/// worktree deleted, staged or not, is recorded on the workspace item as a
/// `deleted` path, so the disposed state is `head` minus those paths plus the
/// held files. A path HEAD lacks is no deletion; a different set of deletions
/// is a different capture, and a deletion during the call refuses.
#[test]
fn dispose_records_tracked_files_the_worktree_deleted() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-deleted");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    commit(&wt, "x.txt", "x\n", "x");
    commit(&wt, "y.txt", "y\n", "y");
    commit(&wt, "z.txt", "z\n", "z");
    fs::remove_file(wt.join("x.txt")).unwrap();
    git(&wt, &["rm", "-q", "y.txt"]);
    fs::write(wt.join("added.txt"), "a\n").unwrap();
    git(&wt, &["add", "added.txt"]);
    fs::remove_file(wt.join("added.txt")).unwrap();
    fs::write(wt.join("n.txt"), "n\n").unwrap();
    env.scope("demo", &[], &[&app], &[]);
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let item = |rec: &str| {
        let b = body(&env, "demo", rec);
        let items = b["details"]["items"].as_array().unwrap().clone();
        items
            .into_iter()
            .find(|i| i["target"] == ws.as_str())
            .unwrap()
    };

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let v = r.json();
    assert_eq!(v["status"], "held");
    let rec = v["record"].as_str().unwrap().to_string();
    assert_eq!(
        item(&rec)["deleted"],
        json!([{"path": "x.txt"}, {"path": "y.txt"}])
    );
    let held: Vec<String> = tree(&env, "demo", &rec)
        .into_iter()
        .map(|(p, _, _)| p)
        .filter(|p| p.starts_with("workspace:"))
        .collect();
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(held[0].ends_with("/n.txt"), "{held:?}");

    git(&wt, &["checkout", "-q", "HEAD", "--", "x.txt"]);
    let again = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    let w = again.json();
    assert_eq!(w["status"], "held", "{}", again.out());
    assert_ne!(w["record"], v["record"]);
    assert_eq!(
        item(w["record"].as_str().unwrap())["deleted"],
        json!([{"path": "y.txt"}])
    );

    if Path::new("/proc/locks").is_file() {
        let vault = env.vault("demo");
        let before = head(&vault);
        let r = dispose_around(&env, &vault, &wt, || {
            fs::remove_file(wt.join("z.txt")).unwrap();
        });
        assert_eq!(r.code, 1, "{}", r.out());
        assert_eq!(r.error()["code"], "inventory_changed");
        assert_eq!(head(&vault), before);
    }
}

/// §FS-workspace.2 item 1 §DF-dispose-records-deletions: a tracked directory
/// moved and linked back, `d -> e`, is read as git reads it, never through
/// the link: the tracked `d/f` is deleted, the link is held as itself and
/// `e/f` as a file, nothing beneath the link is held, and the disposal
/// restores, the link beside the directory it names.
#[test]
fn dispose_reads_no_path_through_a_link_the_worktree_put_in_a_directorys_place() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-linked-dir");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("d")).unwrap();
    commit(&wt, "d/f", "f\n", "d");
    fs::rename(wt.join("d"), wt.join("e")).unwrap();
    std::os::unix::fs::symlink("e", wt.join("d")).unwrap();
    env.scope("demo", &[], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let rec = r.json()["record"].as_str().unwrap().to_string();
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let b = body(&env, "demo", &rec);
    let item = b["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["target"] == ws.as_str())
        .unwrap()
        .clone();
    assert_eq!(item["deleted"], json!([{"path": "d/f"}]));
    let mut held: Vec<(String, String)> = tree(&env, "demo", &rec)
        .into_iter()
        .filter(|(p, _, _)| p.starts_with("workspace:"))
        .map(|(p, kind, _)| (p.split_once('/').unwrap().1.to_string(), kind))
        .collect();
    held.sort();
    assert_eq!(
        held,
        [
            ("d".to_string(), "symlink".to_string()),
            ("e/f".to_string(), "file".to_string())
        ]
    );

    let out = env.histor(&["restore", "--scope", "demo", &rec, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", String::from_utf8_lossy(&out.stderr));
    let latest = env.dir.join("out/workspace/latest");
    assert_eq!(fs::read_link(latest.join("d")).unwrap(), Path::new("e"));
    assert_eq!(fs::read_to_string(latest.join("e/f")).unwrap(), "f\n");
}

/// §FS-workspace.2 item 1 §DF-git-modes: a directory the worktree holds empty,
/// which no `git status` lists, is held as a `directory` entry, as
/// in a root, whether untracked or under a tracked directory; an empty one
/// under an ignored cache directory stays inside that omission.
#[test]
fn dispose_holds_empty_directories_git_never_lists() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-empty");
    let app = repo(&env.dir.join("app"), "sha1");
    commit(&app, ".gitignore", "target/\n", "ignore");
    fs::create_dir_all(app.join("src")).unwrap();
    commit(&app, "src/a.rs", "fn a() {}\n", "src");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    for d in ["empty/inner", "src/e", "mixed/e", "target/e"] {
        fs::create_dir_all(wt.join(d)).unwrap();
    }
    fs::write(wt.join("mixed/f.txt"), "f\n").unwrap();
    env.scope("demo", &[], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let v = r.json();
    assert_eq!(v["status"], "held");
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let top = format!("{}/", ws.replace('%', "%25").replace('/', "%2F"));
    let held: Vec<(String, String)> = tree(&env, "demo", v["record"].as_str().unwrap())
        .into_iter()
        .filter_map(|(p, m, _)| Some((p.strip_prefix(&top)?.to_string(), m)))
        .collect();
    let want = [
        ("empty/inner", "directory"),
        ("mixed/e", "directory"),
        ("mixed/f.txt", "file"),
        ("src/e", "directory"),
    ];
    let want: Vec<(String, String)> = want
        .iter()
        .map(|(p, m)| (p.to_string(), m.to_string()))
        .collect();
    assert_eq!(held, want);
    let omitted: Vec<String> = v["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(omitted, vec![format!("{top}target")], "{}", r.out());
}

/// §FS-objects.3 §FS-workspace.2 item 1 §DF-dispose-omits-special-files: a
/// FIFO has no bytes a tree can hold and git lists none, so wherever it lies
/// in the boundary, in an ignored, untracked or tracked directory, the
/// receipt omits it as `special-file`, and the caller's check of step 3
/// accounts for every path.
#[test]
fn dispose_omits_every_special_file_git_never_lists() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-special");
    let app = repo(&env.dir.join("app"), "sha1");
    commit(&app, ".gitignore", "tmp/\n", "ignore");
    fs::create_dir_all(app.join("src")).unwrap();
    commit(&app, "src/a.rs", "fn a() {}\n", "src");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("tmp")).unwrap();
    fs::create_dir_all(wt.join("only")).unwrap();
    let fifos = [
        "only/x.fifo",
        "src/deep.fifo",
        "tmp/ignored.fifo",
        "top.fifo",
    ];
    for f in fifos {
        let c = std::ffi::CString::new(wt.join(f).to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0, "{f}");
    }
    fs::write(wt.join("n.txt"), "n\n").unwrap();
    env.scope("demo", &[], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let v = r.json();
    assert_eq!(v["status"], "held");
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let top = format!("{}/", ws.replace('%', "%25").replace('/', "%2F"));
    let omitted: Vec<(String, String)> = v["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            let p = o["path"].as_str().unwrap();
            let p = p.strip_prefix(&top).unwrap_or(p).to_string();
            (p, o["reason"].as_str().unwrap().to_string())
        })
        .collect();
    let want: Vec<(String, String)> = fifos
        .iter()
        .map(|f| (f.to_string(), "special-file".to_string()))
        .collect();
    assert_eq!(omitted, want, "{}", r.out());
    let held: Vec<String> = tree(&env, "demo", v["record"].as_str().unwrap())
        .into_iter()
        .filter_map(|(p, _, _)| Some(p.strip_prefix(&top)?.to_string()))
        .collect();
    assert_eq!(held, vec!["n.txt".to_string()]);
}

/// §FS-restore.2 items 2 and 5 §FS-workspace.2 item 3
/// §DF-restore-workspace-base: a restored disposal names the commit its
/// uncommitted files and deleted paths apply to, and its target, for its
/// observation and for `workspace/latest`, so the worktree is rebuilt from
/// the recovery tree alone even when `repo/` holds several commits.
#[test]
fn a_restored_disposal_names_the_commit_its_files_apply_to() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-base");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    commit(&wt, "x.txt", "x\n", "on-branch");
    git(&wt, &["checkout", "-q", "--detach"]);
    commit(&wt, "y.txt", "y\n", "detached");
    let oid = git(&wt, &["rev-parse", "HEAD"]).trim().to_string();
    fs::remove_file(wt.join("x.txt")).unwrap();
    fs::write(wt.join("n.txt"), "n\n").unwrap();
    env.scope("demo", &[], &[&app], &[]);
    let k = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(k.code, 0, "{}", k.out());
    let record = k.json()["record"].as_str().unwrap().to_string();

    let out = env.histor(&["restore", "--scope", "demo", &record, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", out.out());
    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("out/manifest.json")).unwrap()).unwrap();
    let repos = manifest["repositories"].as_array().unwrap();
    assert_eq!(repos.len(), 1, "{repos:?}");
    let key = repos[0]["repo_key"].clone();
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let obs = format!(
        "workspace/observations/{}/{}",
        record.trim_start_matches("record:"),
        ws.replace('%', "%25")
    );
    let head = format!("git:sha1:{oid}");
    let row = |path: &str| json!({"path": path, "record": record, "target": ws, "repo_key": key, "head": head, "prefix": ""});
    assert_eq!(
        manifest["workspaces"],
        json!([row("workspace/latest"), row(&obs)])
    );
    let omitted = manifest["omitted"].as_array().unwrap();
    assert!(omitted.contains(&json!({"path": "workspace/latest/x.txt", "reason": "deleted"})));
    let repo_dir = env.dir.join("out/repo").join(key.as_str().unwrap());
    git(&repo_dir, &["cat-file", "-e", &format!("{oid}^{{commit}}")]);
}

/// §FS-workspace.2 items 1 and 3 §FS-restore.2 items 2 and 5
/// §DF-dispose-records-prefix: a boundary below its worktree's top records
/// where it sits in `head` as `prefix`, and the manifest names it beside the
/// commit, so `head`'s tree at the prefix minus the `deleted` rows plus the
/// exported files is the boundary as it was: a deletion of `sub/t.txt` never
/// removes the top's `t.txt`.
#[test]
fn a_subdirectory_disposal_records_where_it_sits_in_head() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-prefix");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir(wt.join("sub")).unwrap();
    commit(&wt, "t.txt", "top\n", "top");
    commit(&wt, "sub/t.txt", "sub\n", "sub");
    let oid = commit(&wt, "sub/k.txt", "kept\n", "kept")
        .trim()
        .to_string();
    fs::remove_file(wt.join("sub/t.txt")).unwrap();
    fs::write(wt.join("sub/n.txt"), "n\n").unwrap();
    env.scope("demo", &[], &[&app], &[]);
    let sub = wt.join("sub");
    let k = keep(
        &env,
        &["--dispose", sub.to_str().unwrap(), "--require-held"],
    );
    assert_eq!(k.code, 0, "{}", k.out());
    let record = k.json()["record"].as_str().unwrap().to_string();
    let ws = format!(
        "workspace:{}",
        sub.display().to_string().replace('/', "%2F")
    );
    let b = body(&env, "demo", &record);
    let item = b["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["target"] == ws.as_str())
        .unwrap()
        .clone();
    assert_eq!(item["prefix"], "sub/", "{item}");
    assert_eq!(item["deleted"], json!([{"path": "t.txt"}]));

    let out = env.histor(&["restore", "--scope", "demo", &record, "--to", "out"]);
    assert_eq!(out.code, 0, "{}", out.out());
    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("out/manifest.json")).unwrap()).unwrap();
    let rows = manifest["workspaces"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    for row in rows {
        assert_eq!(row["prefix"], "sub/", "{row}");
        assert_eq!(row["head"], format!("git:sha1:{oid}"));
    }
    let key = rows[0]["repo_key"].as_str().unwrap();
    let repo_dir = env.dir.join("out/repo").join(key);
    let base = git(
        &repo_dir,
        &["ls-tree", "-r", "--name-only", &format!("{oid}:sub/")],
    );
    let gone: Vec<String> = manifest["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["reason"] == "deleted")
        .filter_map(|o| {
            Some(
                o["path"]
                    .as_str()?
                    .strip_prefix("workspace/latest/")?
                    .to_string(),
            )
        })
        .collect();
    let mut rebuilt: Vec<String> = base
        .lines()
        .filter(|p| !gone.iter().any(|g| g == p))
        .map(str::to_string)
        .collect();
    for e in fs::read_dir(env.dir.join("out/workspace/latest")).unwrap() {
        rebuilt.push(e.unwrap().file_name().to_string_lossy().to_string());
    }
    rebuilt.sort();
    rebuilt.dedup();
    assert_eq!(rebuilt, vec!["k.txt".to_string(), "n.txt".to_string()]);
}

/// §FS-workspace.2 item 2 §FS-privacy.2 §DF-dispose-refuses-mixed-ownership:
/// a boundary holding a root another scope enrolls refuses `scope_forbidden`
/// before a byte is copied, named or resolved, with no candidates; the owner
/// disposes its root, which is removed, and the disposal then holds.
#[test]
fn dispose_refuses_what_another_scope_owns() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-mixed");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("panta")).unwrap();
    let theirs = rhei_root(
        &wt.join("other/q"),
        "s-9",
        &env.dir.join("sessions/s-9.jsonl"),
    );
    env.scope("d2", &[&wt.join("panta")], &[&app], &[]);
    env.scope("t2", &[&wt.join("other")], &[], &[]);
    let (vault, at) = (env.vault("d2"), wt.to_str().unwrap());
    let before = head(&vault);

    for scope in [&["--scope", "d2"][..], &[]] {
        let mut a = scope.to_vec();
        a.extend(["--dispose", at, "--require-held"]);
        let r = keep(&env, &a);
        assert_eq!(
            r.code,
            2,
            "{scope:?}: {}",
            String::from_utf8_lossy(&r.stdout)
        );
        let e = r.error();
        assert_eq!(e["code"], "scope_forbidden", "{scope:?}");
        assert_eq!(e["candidates"], json!([]), "{scope:?}");
        let detail = e["detail"].as_str().unwrap();
        assert!(
            detail.contains("t2") && detail.contains("other/q"),
            "{detail}"
        );
        assert_eq!(head(&vault), before, "{scope:?}: nothing appended");
    }

    let other = wt.join("other");
    let r = keep(
        &env,
        &[
            "--scope",
            "t2",
            "--dispose",
            other.to_str().unwrap(),
            "--require-held",
        ],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    fs::remove_dir_all(&theirs).unwrap();
    let r = keep(&env, &["--dispose", at, "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
}

/// §FS-workspace.2 §DF-dispose-takes-a-directory: DIR names a directory. A
/// file inside a worktree the scope owns is a usage error, exit 2, never an
/// ownership refusal, and nothing is appended.
#[test]
fn dispose_refuses_a_file_as_its_directory() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-file");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::create_dir_all(wt.join("panta")).unwrap();
    fs::write(wt.join("n.txt"), "n\n").unwrap();
    env.scope("d10", &[&wt.join("panta")], &[&app], &[]);
    let vault = env.vault("d10");
    let before = head(&vault);

    let file = wt.join("n.txt");
    for scope in [&["--scope", "d10"][..], &[]] {
        let mut a = scope.to_vec();
        a.extend(["--dispose", file.to_str().unwrap()]);
        let r = keep(&env, &a);
        assert_eq!(
            r.code,
            2,
            "{scope:?}: {}",
            String::from_utf8_lossy(&r.stdout)
        );
        let e = r.error();
        assert_eq!(e["code"], "usage", "{scope:?}");
        let detail = e["detail"].as_str().unwrap();
        assert!(
            detail.contains("n.txt") && detail.contains("not a directory"),
            "{detail}"
        );
        assert_eq!(head(&vault), before, "{scope:?}: nothing appended");
    }
}

/// §FS-workspace.1 §FS-workspace.2: a root is found under an origin's plan
/// roots. Committed plans outside every plan root are no roots: the disposal
/// holds without refusing, and the search enters their directory, so an
/// enrolled root below one is still held.
#[test]
fn dispose_ignores_plans_outside_every_plan_root() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-stray-plans");
    let app = repo(&env.dir.join("app"), "sha1");
    fs::create_dir_all(app.join("fixtures/plans/x")).unwrap();
    fs::create_dir_all(app.join("docs")).unwrap();
    commit(
        &app,
        "fixtures/plans/x/p.rhei.md",
        "# synthetic\n",
        "fixture",
    );
    let tip = commit(&app, "docs/notes.rhei.md", "# synthetic\n", "notes");
    git(&app, &["update-ref", "refs/remotes/origin/main", &tip]);
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    rhei_root(
        &wt.join("docs/panta/p"),
        "s-5",
        &env.dir.join("sessions/s-5.jsonl"),
    );
    env.scope("demo", &[&wt.join("docs/panta")], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held");
    let targets: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    assert_eq!(targets.len(), 2, "{targets:?}");
    assert!(targets.contains(&ws.as_str()), "{targets:?}");
    assert!(targets.iter().any(|t| t.starts_with("rhei:local/")));
}

/// The disposal of `wt`, run while the test holds the vault lock: it finishes
/// its inventory and waits at the append, `between` runs, the lock goes.
fn dispose_around(env: &Env, vault: &Path, wt: &Path, between: impl FnOnce()) -> Run {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(vault.join("lock"))
        .unwrap();
    lock.lock().unwrap();
    let mut child = env
        .command(&["--json", "keep", "--dispose", wt.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let waiting = format!(" {} ", child.id());
    let deadline = Instant::now() + Duration::from_secs(60);
    while !fs::read_to_string("/proc/locks")
        .unwrap()
        .lines()
        .any(|l| l.contains("->") && l.contains(&waiting))
    {
        assert!(
            child.try_wait().unwrap().is_none(),
            "exited before the append"
        );
        assert!(Instant::now() < deadline, "never reached the append");
        std::thread::sleep(Duration::from_millis(5));
    }
    between();
    drop(lock);
    let out = child.wait_with_output().unwrap();
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: out.stderr,
    }
}

/// §FS-workspace.2 items 1 and 2: a file is its path, mode and bytes, so a
/// mode that changes between the inventory and the append is a changed file:
/// `inventory_changed`, exit 1, nothing appended. A repeat that would match
/// an earlier record is checked the same.
#[test]
fn dispose_refuses_a_mode_changed_during_the_call() {
    if !has_git() || !Path::new("/proc/locks").is_file() {
        return;
    }
    let env = Env::new("dispose-mode");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let script = wt.join("run.sh");
    fs::write(&script, "#!/bin/sh\n").unwrap();
    let chmod = |m: u32| fs::set_permissions(&script, fs::Permissions::from_mode(m)).unwrap();
    chmod(0o755);
    env.scope("demo", &[], &[&app], &[]);
    let vault = env.vault("demo");
    let before = head(&vault);

    let r = dispose_around(&env, &vault, &wt, || chmod(0o644));
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "inventory_changed");
    let mode = format!("{} changed during the inventory: mode", script.display());
    assert_eq!(r.error()["detail"], mode.as_str());
    assert_eq!(head(&vault), before);
    assert!(script.is_file());

    let held = keep(&env, &["--dispose", wt.to_str().unwrap()]);
    assert_eq!(held.json()["status"], "held");
    let after = head(&vault);
    let r = dispose_around(&env, &vault, &wt, || chmod(0o755));
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "inventory_changed");
    assert_eq!(head(&vault), after);
}

/// Whether process `pid` holds `file` open.
fn holds_open(pid: u32, file: &Path) -> bool {
    fs::read_dir(format!("/proc/{pid}/fd"))
        .map(|d| {
            d.flatten()
                .any(|e| fs::read_link(e.path()).is_ok_and(|l| l == file))
        })
        .unwrap_or(false)
}

/// Runs a disposal of `wt` and calls `between` once the call opens `big`
/// for the last check of its bytes: after the inventory, held behind the
/// vault's lock, and after staging, the first reading under it.
fn dispose_during_last_read(
    env: &Env,
    vault: &Path,
    wt: &Path,
    big: &Path,
    between: impl FnOnce(),
) -> Run {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(vault.join("lock"))
        .unwrap();
    lock.lock().unwrap();
    let mut child = env
        .command(&["--json", "keep", "--dispose", wt.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let waiting = format!(" {} ", child.id());
    let deadline = Instant::now() + Duration::from_secs(120);
    while !fs::read_to_string("/proc/locks")
        .unwrap()
        .lines()
        .any(|l| l.contains("->") && l.contains(&waiting))
    {
        assert!(
            child.try_wait().unwrap().is_none(),
            "exited before the append"
        );
        assert!(Instant::now() < deadline, "never reached the append");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(lock);
    // Opened for staging, closed, opened again for the check.
    let (mut opens, mut open) = (0, false);
    while opens < 2 {
        let now = holds_open(child.id(), big);
        opens += usize::from(now && !open);
        open = now;
        assert!(
            child.try_wait().unwrap().is_none(),
            "exited before the check"
        );
        assert!(Instant::now() < deadline, "never reached the check");
        std::thread::sleep(Duration::from_millis(1));
    }
    between();
    let out = child.wait_with_output().unwrap();
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: out.stderr,
    }
}

/// §FS-workspace.2 item 2 §DF-dispose-lists-after-reading: the boundary is
/// listed again after its bytes are read for the last time, so a path that
/// appears, or a file already read that is written, while the last check
/// reads a large file refuses with `inventory_changed`, exit 1, nothing
/// appended; neither is left out of a `held` receipt.
#[test]
fn dispose_refuses_a_change_made_while_its_bytes_are_checked() {
    if !has_git() || !Path::new("/proc/locks").is_file() {
        return;
    }
    let env = Env::new("dispose-late-path");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let big = wt.join("big.bin");
    // 16 MiB of synthetic bytes, so reading them takes many polls, written
    // in blocks rather than held whole.
    let block: Vec<u8> = (0..=255u8).cycle().take(1 << 16).collect();
    let mut out = fs::File::create(&big).unwrap();
    for _ in 0..256 {
        std::io::Write::write_all(&mut out, &block).unwrap();
    }
    drop(out);
    fs::write(wt.join("a.txt"), "synthetic a\n").unwrap();
    env.scope("demo", &[], &[&app], &[]);
    let vault = env.vault("demo");
    let before = head(&vault);

    let r = dispose_during_last_read(&env, &vault, &wt, &big, || {
        fs::write(wt.join("added-during.txt"), "synthetic late\n").unwrap();
    });
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "inventory_changed");
    let added = wt.join("added-during.txt");
    let appeared = format!("{} changed during the inventory: appeared", added.display());
    assert_eq!(r.error()["detail"], appeared.as_str());
    assert_eq!(head(&vault), before);
    fs::remove_file(wt.join("added-during.txt")).unwrap();

    // `a.txt` sorts before `big.bin`, so its bytes were checked already.
    let r = dispose_during_last_read(&env, &vault, &wt, &big, || {
        fs::write(wt.join("a.txt"), "synthetic b\n").unwrap();
    });
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "inventory_changed");
    let written = format!(
        "{} changed during the inventory: written",
        wt.join("a.txt").display()
    );
    assert_eq!(r.error()["detail"], written.as_str());
    assert_eq!(head(&vault), before);
}

/// §FS-workspace.2 item 2 §FS-output.5: an `inventory_changed` refusal names
/// the path that changed and how, so the writer that was not excluded can be
/// found: a file whose bytes changed before the append says `bytes`, one
/// removed while the last check reads a large file says `vanished`.
#[test]
fn dispose_refusal_names_the_changed_path() {
    if !has_git() || !Path::new("/proc/locks").is_file() {
        return;
    }
    let env = Env::new("dispose-names-change");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let (a, big) = (wt.join("a.txt"), wt.join("big.bin"));
    fs::write(&a, "synthetic one\n").unwrap();
    let block: Vec<u8> = (0..=255u8).cycle().take(1 << 16).collect();
    let mut out = fs::File::create(&big).unwrap();
    for _ in 0..256 {
        std::io::Write::write_all(&mut out, &block).unwrap();
    }
    drop(out);
    env.scope("demo", &[], &[&app], &[]);
    let vault = env.vault("demo");
    let before = head(&vault);

    let r = dispose_around(&env, &vault, &wt, || {
        fs::write(&a, "synthetic two\n").unwrap();
    });
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "inventory_changed");
    let bytes = format!("{} changed during the inventory: bytes", a.display());
    assert_eq!(r.error()["detail"], bytes.as_str());
    assert_eq!(head(&vault), before);

    // `a.txt` sorts before `big.bin`, so it was read and listed already.
    let r = dispose_during_last_read(&env, &vault, &wt, &big, || {
        fs::remove_file(&a).unwrap();
    });
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "inventory_changed");
    let vanished = format!("{} changed during the inventory: vanished", a.display());
    assert_eq!(r.error()["detail"], vanished.as_str());
    assert_eq!(head(&vault), before);
}

/// Every file under `dir`, relative to it, sorted.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries.map(Result::unwrap) {
            if e.file_type().unwrap().is_dir() {
                todo.push(e.path());
            } else {
                out.push(e.path().strip_prefix(dir).unwrap().to_path_buf());
            }
        }
    }
    out.sort();
    out
}

/// §FS-append.1 §FS-cli.5 item 2 §FS-workspace.2 item 2: a disposal refused
/// with `inventory_changed` after staging its files' bytes leaves the vault
/// as it was: stdout empty, `HEAD` unmoved, no object file it wrote, so
/// verify finds no `unreferenced_object`.
#[test]
fn dispose_refused_after_staging_leaves_no_objects() {
    if !has_git() || !Path::new("/proc/locks").is_file() {
        return;
    }
    let env = Env::new("dispose-refused-objects");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::write(wt.join("n.txt"), "synthetic uncommitted bytes\n").unwrap();
    env.scope("demo", &[], &[&app], &[]);
    let vault = env.vault("demo");
    let before = head(&vault);
    let objects = files_under(&vault.join("objects"));

    let r = dispose_around(&env, &vault, &wt, || {
        fs::write(wt.join("late.txt"), "synthetic late bytes\n").unwrap();
    });
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "inventory_changed");
    assert!(r.stdout.is_empty(), "{}", r.out());
    assert_eq!(head(&vault), before);
    assert_eq!(files_under(&vault.join("objects")), objects);
    let v = env.histor(&["--scope", "demo", "--json", "verify"]).json();
    let unreferenced: Vec<&Value> = v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["code"] == "unreferenced_object")
        .collect();
    assert!(unreferenced.is_empty(), "{unreferenced:?}");
}

/// §FS-output.3 item 7 §FS-workspace.2 caller step 3 §DF-receipt-lists-omissions:
/// the receipt itself lists every omitted path with its reason, exactly as the
/// record's body does, and one read of its `tree` lists every held path with
/// mode, size and hash; a repeat that matches the record lists the same.
#[test]
fn dispose_receipt_lists_omissions_and_names_the_held_inventory() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-receipt");
    let app = repo(&env.dir.join("app"), "sha1");
    let tip = commit(&app, ".gitignore", "target/\n", "ignore");
    git(&app, &["update-ref", "refs/remotes/origin/main", &tip]);
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    fs::write(wt.join("n.txt"), "synthetic note\n").unwrap();
    fs::write(wt.join(".env"), "TOKEN=synthetic\n").unwrap();
    fs::create_dir_all(wt.join("target")).unwrap();
    fs::write(wt.join("target/x"), "cache").unwrap();
    env.scope("demo", &[], &[&app], &[]);

    let args = ["--dispose", wt.to_str().unwrap(), "--require-held"];
    let r = keep(&env, &args);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held");
    let record = v["receipt"].as_str().unwrap();
    assert_eq!(v["omitted"], body(&env, "demo", record)["omitted"]);
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let top = ws.replace('%', "%25").replace('/', "%2F");
    let reasons: Vec<(String, String)> = v["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["path"].as_str().unwrap().to_string(),
                o["reason"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        reasons,
        vec![
            (format!("{top}/.env"), "secret".to_string()),
            (format!("{top}/target"), "rebuildable-cache".to_string()),
        ]
    );

    let tree = v["items"][0]["tree"].as_str().unwrap();
    let shown = env.histor(&["--scope", "demo", "--json", "show", tree]);
    assert_eq!(shown.code, 0, "{}", String::from_utf8_lossy(&shown.stderr));
    let entries = shown.json()["entries"].as_array().unwrap().clone();
    let note = entries
        .iter()
        .find(|e| e["path"] == format!("{top}/n.txt"))
        .unwrap_or_else(|| panic!("{entries:?}"));
    assert_eq!(note["mode"], "100644");
    assert_eq!(note["bytes"], "15");
    assert_eq!(
        note["object"],
        format!("object:{}", sha256(b"synthetic note\n"))
    );

    let again = keep(&env, &args);
    assert_eq!(again.code, 0, "{}", String::from_utf8_lossy(&again.stderr));
    assert_eq!(again.json()["status"], "noop");
    assert_eq!(again.json()["omitted"], v["omitted"]);
}

/// §FS-workspace.2 item 2 §DF-dispose-refuses-nested-repositories: neither a
/// declaration of the nested repository nor `--allow-loss` lets the disposal
/// around it hold or lose it, and the refusal names the way out: dispose it
/// on its own, which its declaration allows, then remove it.
#[test]
fn dispose_names_the_way_out_of_a_nested_repository() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-nested-way-out");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let dep = wt.join("vendor/dep");
    fs::create_dir_all(&dep).unwrap();
    git(&dep, &["init", "-q", "-b", "main"]);
    commit(&dep, "lib.txt", "v1\n", "only-here");
    env.scope("demo", &[&env.dir.join("plans")], &[&app, &dep], &[]);
    let vault = env.vault("demo");
    let before = head(&vault);
    let outer = wt.to_str().unwrap();

    for flags in [&["--require-held"][..], &["--allow-loss", "accepted"]] {
        let r = keep(&env, &[&["--dispose", outer][..], flags].concat());
        assert_eq!(
            r.code,
            1,
            "{flags:?}: {}",
            String::from_utf8_lossy(&r.stdout)
        );
        assert_eq!(r.error()["code"], "ownership_unknown", "{flags:?}");
        let detail = r.error()["detail"].as_str().unwrap().to_string();
        assert!(
            detail.contains(&format!("histor keep --dispose {}", dep.display()))
                && detail.contains("--allow-loss")
                && !detail.contains("no scope declares"),
            "{flags:?}: {detail}"
        );
        assert_eq!(head(&vault), before, "{flags:?}: nothing appended");
    }

    let r = keep(
        &env,
        &["--dispose", dep.to_str().unwrap(), "--require-held"],
    );
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    fs::remove_dir_all(&dep).unwrap();
    let r = keep(&env, &["--dispose", outer, "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
}

/// §FS-workspace.2 item 2 §FS-scope-file.5 item 1
/// §DF-dispose-refuses-nested-repositories: the way out the refusal names
/// works as written once followed in full. Disposing an undeclared nested
/// repository on its own is `ownership_unknown`, since only a declaration
/// owns it, so the detail says the nested repository's own disposal needs
/// its path in a `[repositories.*]` block's `paths`; with that declared, the
/// disposal it names holds.
#[test]
fn the_nested_repository_way_out_names_its_declaration() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-nested-declare");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let dep = wt.join("vendor/dep");
    fs::create_dir_all(&dep).unwrap();
    git(&dep, &["init", "-q", "-b", "main"]);
    commit(&dep, "lib.txt", "v1\n", "only-here");
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 1, "{}", String::from_utf8_lossy(&r.stdout));
    let detail = r.error()["detail"].as_str().unwrap().to_string();
    let way = format!("histor keep --dispose {}", dep.display());
    assert!(
        detail.contains(&way) && detail.contains("[repositories.*]") && detail.contains("paths"),
        "{detail}"
    );

    let dp = dep.to_str().unwrap();
    let r = keep(&env, &["--dispose", dp, "--require-held"]);
    assert_eq!(r.error()["code"], "ownership_unknown");

    let file = env.scope_file("demo");
    let mut text = fs::read_to_string(&file).unwrap();
    text.push_str(&format!(
        "\n[repositories.dep]\nid            = \"local:{}\"\naliases       = []\n\
         paths         = [\"{dp}\"]\nobject_format = \"sha1\"\n",
        "9".repeat(32)
    ));
    fs::write(&file, text).unwrap();
    let r = keep(&env, &["--dispose", dp, "--require-held"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["status"], "held");
}

/// §FS-sources.5 item 3 §FS-coverage.1 §FS-acceptance.5 item 2: a root that
/// ran an agent but holds no recorded prompt grades `rhei-prompts` as a
/// `gap` with reason `missing_evidence`, and a root with no invocation record
/// grades `accounting` the same way; absence is no positive reason, so
/// neither is `not_applicable`, and a work whose other required sources are
/// present answers `partial`, strict exit 3. §DF-absent-evidence-is-a-gap
#[test]
fn a_root_that_recorded_no_prompt_is_a_gap() {
    if !has_git() {
        return;
    }
    let env = Env::new("prompts-gap");
    let app = repo(&env.dir.join("app"), "sha1");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    fs::remove_dir_all(root.join("runtime/evidence")).unwrap();
    env.scope("demo", &[&plans], &[&app], &[]);
    let rp = root.to_str().unwrap();
    let r = env.histor_in(&app, &["begin", "--rhei", rp], &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let work = r.out().trim().to_string();
    let ap = app.to_str().unwrap();
    for args in [
        &["--scope", "demo", "--all"][..],
        &["--scope", "demo", "--repo", ap, "HEAD", "--work", &work],
        &[
            "--scope", "demo", "--repo", ap, "HEAD", "--as", "reviewed", "--review", "o/r/t/1",
            "--work", &work,
        ],
    ] {
        let r = keep(&env, args);
        assert_eq!(
            r.code,
            0,
            "{args:?}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
    }
    let trace = |strict: bool| {
        let mut a = vec!["trace", "--scope", "demo", &work, "--format", "json"];
        if strict {
            a.push("--require-complete");
        }
        env.histor(&a)
    };
    let row = |v: &Value, source: &str| -> Value {
        let rows: Vec<&Value> = v["coverage"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["source"] == source)
            .collect();
        assert_eq!(rows.len(), 1, "{source}: {v}");
        json!([rows[0]["state"], rows[0]["reason"]])
    };
    let v = trace(false).json();
    assert_eq!(row(&v, "rhei-prompts"), json!(["gap", "missing_evidence"]));
    assert_eq!(row(&v, "accounting"), json!(["present", null]));
    let others = [
        "workspace",
        "accounting-transcripts",
        "reviewed-code",
        "produced-code",
    ];
    for source in others {
        assert_eq!(row(&v, source)[0], "present", "{source}: {v}");
    }
    assert_eq!(v["status"], "partial", "{v}");
    assert_eq!(trace(true).code, 3);

    fs::remove_dir_all(root.join("runtime/accounting")).unwrap();
    let r = keep(&env, &["--scope", "demo", rp]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = trace(false).json();
    assert_eq!(row(&v, "accounting"), json!(["gap", "missing_evidence"]));
    assert_eq!(v["status"], "partial", "{v}");
}

/// §FS-erase.3 item 1 §FS-trace.10 item 4 §FS-trace.9 item 8 §FS-restore.5:
/// erasing a capture's tree object leaves the record in the chain, so a query
/// by that record, or by the erased tree, still reaches it: trace is
/// `partial` with the gap `erased` for the tree, never `no_record`, and
/// restore names the tree as erased instead of saying nothing reaches it.
#[test]
fn a_record_whose_tree_is_erased_is_still_reached() {
    let (env, _plans, root) = setup("erase-tree");
    let r = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let rec = r.json()["record"].as_str().unwrap().to_string();
    let show = env.histor(&["--json", "show", &rec]);
    let tree = show.json()["tree"].as_str().unwrap().to_string();
    let e = env.histor(&["--json", "erase", &tree, "--reason", "synthetic"]);
    assert_eq!(e.code, 0, "{}", e.out());
    assert_eq!(env.histor(&["--json", "show", &rec]).code, 0, "kept");

    for sel in [&rec, &tree] {
        let t = env.histor(&["--json", "trace", sel]);
        let v = t.json();
        assert_eq!((t.code, &v["status"]), (0, &json!("partial")), "{v}");
        let erased = v["gaps"].as_array().unwrap().iter().any(|g| {
            g["code"] == "erased"
                && g["subject"] == tree.as_str()
                && g["evidence"]["record"] == rec.as_str()
        });
        assert!(erased, "{v}");
    }

    let out = env.dir.join("out");
    let r = env.histor(&["--json", "restore", &rec, "--to", out.to_str().unwrap()]);
    let err = r.error();
    assert_eq!(
        (r.code, &err["code"]),
        (1, &json!("bytes_missing")),
        "{err}"
    );
    assert!(err["detail"].as_str().unwrap().contains(&tree), "{err}");
    assert!(!out.exists(), "nothing is published");
    let r = env.histor(&[
        "--json",
        "restore",
        &rec,
        "--to",
        out.to_str().unwrap(),
        "--allow-partial",
    ]);
    assert_eq!(r.code, 0, "{}", r.out());
    let v = r.json();
    assert_eq!(v["items"][0]["status"], "unheld", "{v}");
    assert_eq!(v["findings"][0]["code"], "erased", "{v}");
    assert_eq!(v["findings"][0]["object"], tree.as_str(), "{v}");
    let m: Value = serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert!(m["gaps"].to_string().contains(&tree), "{m}");
}

/// §FS-trace.9 item 5 §FS-trace.5 §DF-newest-capture: a re-captured root's
/// artifacts are its newest capture's tree, so a changed file lists once and
/// a deleted one not at all; the older capture answers with `--at`.
#[test]
fn a_recaptured_root_lists_its_newest_capture() {
    let (env, _plans, root) = setup("newest-capture");
    fs::create_dir_all(root.join("runtime")).unwrap();
    fs::write(root.join("runtime/run.log"), "one\n").unwrap();
    fs::write(root.join("runtime/report.md"), "rep\n").unwrap();
    let first = keep(&env, &[root.to_str().unwrap()]);
    assert_eq!(first.code, 0, "{}", String::from_utf8_lossy(&first.stderr));
    let first = first.json()["record"].as_str().unwrap().to_string();
    fs::write(root.join("runtime/run.log"), "one\ntwo\n").unwrap();
    fs::remove_file(root.join("runtime/report.md")).unwrap();
    let target = root_selector(&env, &root);

    let rows = |extra: &[&str]| -> Vec<(String, String)> {
        let mut a = vec!["--json", "trace", "--scope", "demo", &target];
        a.extend_from_slice(extra);
        let t = env.histor(&a).json();
        t["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| {
                let p = r["path"].as_str()?;
                let tail = p.split_once('/')?.1;
                let object = r["object"].as_str()?;
                ["runtime/run.log", "runtime/report.md"]
                    .contains(&tail)
                    .then(|| (tail.to_string(), object.to_string()))
            })
            .collect()
    };
    let obj = |b: &[u8]| format!("object:{}", sha256(b));
    assert_eq!(
        rows(&[]),
        vec![("runtime/run.log".to_string(), obj(b"one\ntwo\n"))]
    );
    assert_eq!(
        rows(&["--at", &first]),
        vec![
            ("runtime/report.md".to_string(), obj(b"rep\n")),
            ("runtime/run.log".to_string(), obj(b"one\n")),
        ]
    );
    let text = env.histor(&["trace", "--scope", "demo", &target]);
    let text = String::from_utf8_lossy(&text.stdout);
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("/runtime/run.log ") || l.contains("/runtime/report.md "))
        .collect();
    assert_eq!(lines.len(), 1, "{text}");
    assert!(lines[0].contains("/runtime/run.log present file"), "{text}");
}

/// §FS-workspace.2 item 1 §DF-dispose-reads-flagged-files: git status trusts
/// a skip-worktree or assume-unchanged bit and never reads the file, so the
/// disposal compares each flagged file's mode and bytes on disk with the
/// index itself: an edit is held, an unchanged file is not, an
/// assume-unchanged file gone from disk is a deletion, and a skip-worktree
/// file absent from disk lies outside the sparse checkout, no deletion.
#[test]
fn dispose_holds_edits_git_status_is_told_to_skip() {
    if !has_git() {
        return;
    }
    let env = Env::new("dispose-flagged");
    let app = repo(&env.dir.join("app"), "sha1");
    for f in [
        "skip.txt",
        "assume.txt",
        "same.txt",
        "gone.txt",
        "sparse.txt",
    ] {
        commit(&app, f, "a\n", f);
    }
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    git(
        &wt,
        &["update-index", "--skip-worktree", "skip.txt", "sparse.txt"],
    );
    git(
        &wt,
        &[
            "update-index",
            "--assume-unchanged",
            "assume.txt",
            "same.txt",
            "gone.txt",
        ],
    );
    fs::write(wt.join("skip.txt"), "edited, only copy\n").unwrap();
    fs::write(wt.join("assume.txt"), "edited, only copy\n").unwrap();
    fs::remove_file(wt.join("gone.txt")).unwrap();
    fs::remove_file(wt.join("sparse.txt")).unwrap();
    env.scope("demo", &[], &[&app], &[]);

    let r = keep(&env, &["--dispose", wt.to_str().unwrap(), "--require-held"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let v = r.json();
    assert_eq!(v["status"], "held");
    assert_eq!(v["omitted"], json!([]), "{}", r.out());
    let rec = v["record"].as_str().unwrap().to_string();
    let ws = format!("workspace:{}", wt.display().to_string().replace('/', "%2F"));
    let top = format!("{}/", ws.replace('%', "%25").replace('/', "%2F"));
    let held: Vec<String> = tree(&env, "demo", &rec)
        .into_iter()
        .filter_map(|(p, _, _)| Some(p.strip_prefix(&top)?.to_string()))
        .collect();
    assert_eq!(held, vec!["assume.txt".to_string(), "skip.txt".to_string()]);
    let b = body(&env, "demo", &rec);
    let item = b["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["target"] == ws.as_str())
        .unwrap()
        .clone();
    assert_eq!(item["deleted"], json!([{"path": "gone.txt"}]));
}
