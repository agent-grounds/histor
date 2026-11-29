//! Accounting-named sessions whose accounting carries no transcript path,
//! located by harness and native id through the scope's session locators.
//! §FS-sources.3 §FS-scope-file.2 §DF-sessions-located-by-id

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::common::Env;
use crate::fixture::{body, rhei_root, tree};

fn keep(env: &Env, args: &[&str]) -> crate::common::Run {
    let mut a = vec!["--json", "keep"];
    a.extend_from_slice(args);
    env.histor(&a)
}

/// An invocation record naming a session by id only, as rhei writes it.
fn name_session(root: &Path, file: &str, family: &str, id: &str) {
    fs::write(
        root.join("runtime/accounting/invocations").join(file),
        format!(r#"{{"agent":"slot-1","agent_family":"{family}","cli_session":{{"id":"{id}"}}}}"#),
    )
    .unwrap();
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// §FS-sources.3 §FS-scope-file.2: `init --sources rhei` writes a locator for
/// each harness whose store it knows, and `--all` finds a session its
/// accounting names by id alone in that store and holds its bytes.
#[test]
fn all_holds_sessions_located_by_native_id() {
    let env = Env::new("sessions-located");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[], &[]);
    let text = fs::read_to_string(env.scope_file("demo")).unwrap();
    assert!(text.contains("[agents.claude-code]"), "{text}");
    assert!(text.contains("[agents.codex]"), "{text}");
    name_session(&root, "i2.json", "claude-code", "s-cld");
    name_session(&root, "i3.json", "codex", "s-cdx");
    let home = env.dir.join("home");
    write(
        &home.join(".claude-2/projects/-srv-work-app/s-cld.jsonl"),
        b"{\"synthetic\":\"claude\"}\n",
    );
    write(
        &home.join(".codex/sessions/2026/01/02/rollout-2026-01-02T03-04-05-s-cdx.jsonl"),
        b"{\"synthetic\":\"codex\"}\n",
    );
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let a = all.json();
    assert_eq!(a["status"], "held", "{a}");
    assert_eq!(a["findings"], Value::Array(vec![]));
    let rec = a["record"].as_str().unwrap();
    let held: Vec<String> = tree(&env, "demo", rec)
        .into_iter()
        .map(|e| e.0)
        .filter(|p| p.starts_with("session:"))
        .collect();
    for want in [
        "/claude-code/s-cld.jsonl",
        "/codex/rollout-2026-01-02T03-04-05-s-cdx.jsonl",
    ] {
        assert!(held.iter().any(|p| p.ends_with(want)), "{want} in {held:?}");
    }
    let b = body(&env, "demo", rec);
    let gaps: Vec<&Value> = b["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["source"] == "accounting-transcripts" && c["state"] != "present")
        .collect();
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// §FS-scope-file.3 item 4: a declared locator replaces init's, and a
/// single-target keep of a session finds it the same way.
#[test]
fn a_declared_locator_finds_a_single_session() {
    let env = Env::new("sessions-declared");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    let store = env.dir.join("store");
    let home = env.dir.join("home");
    let old = format!(
        "locators = [\"{}/.claude*/projects/*/{{id}}.jsonl\"]",
        home.display()
    );
    let new = format!("locators = [\"{}/*/{{id}}.log\"]", store.display());
    env.scope("demo", &[&plans], &[], &[(&old, &new)]);
    name_session(&root, "i2.json", "claude-code", "s-cld");
    write(&store.join("a/s-cld.log"), b"synthetic\n");
    let sel = keep(&env, &[root.to_str().unwrap()]).json()["items"][0]["target"]
        .as_str()
        .unwrap()
        .to_string();
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let one = keep(&env, &[&format!("session:{origin}/claude-code/s-cld")]);
    assert_eq!(one.code, 0, "{}", String::from_utf8_lossy(&one.stderr));
    assert_eq!(one.json()["status"], "held");
}

/// §FS-sources.3 §FS-keep.7 items 1 and 3: a session several invocation
/// records name, in one root and across roots, is one session. It is held
/// from the record that names its transcript path, whichever record named
/// it first, and the dry run counts it once.
#[test]
fn a_session_named_twice_is_held_from_the_record_that_locates_it() {
    let env = Env::new("sessions-named-twice");
    let plans = env.dir.join("plans");
    let p1 = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    // p1 names s-9 by id only; p2 names it first by id only, then with a path.
    name_session(&p1, "i2.json", "claude-code", "s-9");
    let p2 = rhei_root(
        &plans.join("p2"),
        "s-9",
        &env.dir.join("sessions/s-9.jsonl"),
    );
    name_session(&p2, "i0.json", "claude-code", "s-9");
    env.scope("demo", &[&plans], &[], &[]);
    let dry = keep(&env, &["--all", "--dry-run"]).json();
    assert_eq!(dry["locators"][0]["sessions"], "2", "{dry}");
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let a = all.json();
    assert_eq!(a["status"], "held", "{a}");
    assert_eq!(a["findings"], Value::Array(vec![]), "{a}");
    let rec = a["record"].as_str().unwrap();
    let held: Vec<String> = tree(&env, "demo", rec)
        .into_iter()
        .map(|e| e.0)
        .filter(|p| p.starts_with("session:"))
        .collect();
    assert!(
        held.iter().any(|p| p.ends_with("/claude-code/s-9.jsonl")),
        "{held:?}"
    );
    let sel = keep(&env, &[p2.to_str().unwrap()]).json()["items"][0]["target"]
        .as_str()
        .unwrap()
        .to_string();
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let s9 = format!("session:{origin}/claude-code/s-9");
    let b = body(&env, "demo", rec);
    let roots: Vec<&Value> = b["relations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["from"] == s9.as_str() && r["type"] == "part-of")
        .collect();
    assert!(
        roots.iter().any(|r| r["to"] == sel.as_str()),
        "{s9} part-of {sel}: {roots:?}"
    );
    // Kept alone, the session is the item `--all` already holds. §FS-keep.4
    let one = keep(&env, &[&s9]);
    assert_eq!(one.code, 0, "{}", String::from_utf8_lossy(&one.stderr));
    assert_eq!(one.json()["status"], "noop", "{}", one.out());
    assert_eq!(one.json()["receipt"], rec);
}
