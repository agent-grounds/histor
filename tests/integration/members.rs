//! A Panta member's own records in its project's `runtime/`, on a synthetic
//! project shaped like a plan ephor lays: `<project>/index.panta.md`, members
//! `<project>/<id>/index.rhei.md`, and rhei's start records, objects and
//! spawn records in `<project>/runtime/`. Every byte is made up here.
//! §FS-workspace.1 §FS-sources.5 item 3 §FS-keep.9 item 3

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common::{sha256, Env};
use crate::fixture::{body, tree};

pub const RUN: &str = "9463cc";

/// A member `id` of the project at `project`, with a plan, a task, its
/// machine, and one invocation record per `(task, state, session)`, each a
/// `cld` run of the claude-code family in run [`RUN`], the session's
/// transcript beside the project. Returns the member and its invocation ids.
pub fn member(
    project: &Path,
    id: &str,
    runs: &[(&str, &str, Option<&str>)],
) -> (PathBuf, Vec<String>) {
    let root = project.join(id);
    fs::create_dir_all(root.join("tasks")).unwrap();
    fs::write(project.join("index.panta.md"), "# Project\n").unwrap();
    fs::write(project.join("states.yaml"), "states: []\n").unwrap();
    fs::write(root.join("index.rhei.md"), "# Rhei: synthetic\n").unwrap();
    fs::write(root.join("tasks/ticket.md"), "task\n").unwrap();
    fs::write(root.join("states.yaml"), "states: []\n").unwrap();
    let inv = root.join("runtime/accounting/invocations");
    fs::create_dir_all(&inv).unwrap();
    let mut ids = Vec::new();
    for (n, (task, state, session)) in runs.iter().enumerate() {
        let task = format!("{id}.{task}");
        let i = format!(
            "{task}::{state}::cld-yolo-anthropic-claude-opus-5-5::visit-1::run-{RUN}::move-{n}::attempt-1"
        );
        let mut v = json!({"schema": "rhei.accounting.invocation.v1", "invocation_id": i,
            "run_id": RUN, "task_id": task, "state": state, "agent": "cld",
            "agent_family": "claude-code", "provider": "anthropic",
            "model": "claude-opus-5-5", "extraction_status": "measured"});
        if let Some(s) = session {
            let t = project.join(format!("../../sessions/{s}.jsonl"));
            fs::create_dir_all(t.parent().unwrap()).unwrap();
            let line = format!("{{\"synthetic\":true,\"sessionId\":\"{s}\"}}\n");
            fs::write(&t, line).unwrap();
            let t = fs::canonicalize(t).unwrap();
            v["cli_session"] = json!({"id": s, "store_path": t.to_str().unwrap()});
        }
        fs::write(inv.join(format!("{:032x}.json", n + 1)), v.to_string()).unwrap();
        ids.push(i);
    }
    (fs::canonicalize(root).unwrap(), ids)
}

/// Stores `bytes` as a rhei evidence object of the project and returns the
/// value a start record keeps of them.
pub fn retain(project: &Path, bytes: &[u8]) -> Value {
    let h = sha256(bytes);
    let dir = project.join("runtime/evidence/objects/sha256");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(&h), bytes).unwrap();
    json!({"bytes": bytes.len(), "sha256": h, "stored": "original"})
}

/// An agent start record of the project, keyed as rhei keys it by the
/// first 32 hex digits of its invocation id's SHA-256, with its end record;
/// returns the key.
pub fn agent_start(project: &Path, invocation: &str, prompt: Value, config: Value) -> String {
    let task = invocation.split("::").next().unwrap();
    let key = sha256(invocation.as_bytes())[..32].to_string();
    let dir = project.join("runtime/evidence/runs").join(RUN);
    fs::create_dir_all(&dir).unwrap();
    let start = json!({"schema": "rhei.evidence.invocation.v1", "phase": "start",
        "kind": "agent", "invocation_id": invocation, "run_id": RUN, "task_id": task,
        "state": "implement", "argv": ["cld", "--model", "claude-opus-5-5", "--"],
        "cwd": "/checkout", "prompt": prompt, "config": config, "grants": [],
        "seal": null, "snapshot": null, "agent_cli_version": null,
        "log_path": "runtime/logs/task.log", "started_at": "2026-12-02T09:27:30Z"});
    fs::write(dir.join(format!("{key}.start.json")), start.to_string()).unwrap();
    let end = json!({"schema": "rhei.evidence.invocation.v1", "phase": "end",
                     "invocation_id": invocation, "run_id": RUN, "exit_code": 0});
    fs::write(dir.join(format!("{key}.end.json")), end.to_string()).unwrap();
    key
}

/// A spawn record of the project, as rhei names and writes one.
pub fn spawn(project: &Path, task: &str, kind: &str) {
    let dir = project.join("runtime/spawns");
    fs::create_dir_all(&dir).unwrap();
    let v = json!({"task": task, "state": "implement", "moves": 0, "attempt": 1,
        "kind": kind, "worker": "cld", "log": "runtime/logs/task.log",
        "started": "2026-12-02T04:43:57Z", "code": 0, "ending": "exited"});
    fs::write(
        dir.join(format!("task-{task}-implement.json")),
        v.to_string(),
    )
    .unwrap();
}

/// `keep ROOT --json` in scope `demo`, asserted to succeed.
pub fn keep_root(env: &Env, root: &Path) -> Value {
    let r = env.histor(&["--json", "keep", "--scope", "demo", root.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    r.json()
}

/// The coverage row of `source` for `subject` in a record's body.
pub fn row(b: &Value, source: &str, subject: &str) -> Value {
    let rows = b["coverage"].as_array().unwrap();
    let found = rows
        .iter()
        .find(|c| c["source"] == source && c["subject"] == subject);
    found
        .cloned()
        .unwrap_or_else(|| panic!("no {source} row: {b}"))
}

/// §FS-workspace.1 §FS-keep.9 item 3 §FS-sources.5 item 3
/// §DF-member-evidence-from-the-project: a member holds, under `.panta/`,
/// the start records of its own tasks (an agent's and a callback's), the
/// objects they name and the spawn records of its tasks, so `rhei-prompts`
/// turns `present`; the project's end records, logs and run record and
/// every record of another member stay out, and the root's id is the one it
/// had before its project recorded anything.
#[test]
fn a_member_holds_its_own_records_from_its_project() {
    let env = Env::new("member-holds");
    let project = env.dir.join("plans/panta");
    let (root, ids) = member(
        &project,
        "m-1",
        &[("ticket.implement", "implement", Some("s-1"))],
    );
    let (_, other) = member(&project, "m-2", &[("ticket", "supervising", Some("s-2"))]);
    env.scope("demo", &[&env.dir.join("plans")], &[], &[]);
    let before = keep_root(&env, &root);
    let target = before["items"][0]["target"].as_str().unwrap().to_string();
    let b = body(&env, "demo", before["record"].as_str().unwrap());
    let prompts = row(&b, "rhei-prompts", &target);
    assert_eq!(
        (prompts["state"].as_str(), prompts["reason"].as_str()),
        (Some("gap"), Some("missing_evidence"))
    );

    let (p, c) = (
        retain(&project, b"prompt one\n"),
        retain(&project, b"{\"config\":1}\n"),
    );
    let key = agent_start(&project, &ids[0], p.clone(), c.clone());
    let cb = retain(&project, b"{\"callback\":1}\n");
    let callback = json!({"schema": "rhei.evidence.invocation.v1", "phase": "start",
        "kind": "callback", "callback_id": "229728a7-0906-4e7a-a777-1b46b422cd07",
        "callback_phase": "on_enter", "owner_invocation_ids": [ids[0]],
        "run_id": RUN, "task_id": "m-1.ticket", "config": cb, "seal": null});
    let runs = project.join("runtime/evidence/runs").join(RUN);
    fs::write(
        runs.join("229728a7-0906-4e7a-a777-1b46b422cd07.start.json"),
        callback.to_string(),
    )
    .unwrap();
    let theirs = retain(&project, b"another member's prompt\n");
    let their_key = agent_start(&project, &other[0], theirs.clone(), Value::Null);
    spawn(&project, "m-1.ticket.implement", "agent");
    spawn(&project, "m-1.ticket", "program");
    spawn(&project, "m-2.ticket", "agent");
    let secret = "task-m-1.ticket-rotate-credentials.json";
    let v = json!({"task": "m-1.ticket", "state": "rotate-credentials", "kind": "program"});
    fs::write(project.join("runtime/spawns").join(secret), v.to_string()).unwrap();
    fs::create_dir_all(project.join("runtime/logs")).unwrap();
    fs::write(project.join("runtime/logs/task.log"), "log\n").unwrap();
    fs::write(
        project.join("runtime/run.json"),
        format!(r#"{{"id":"{RUN}"}}"#),
    )
    .unwrap();

    let after = keep_root(&env, &root);
    assert_eq!(
        after["items"][0]["target"],
        json!(target),
        "the root's id is unchanged"
    );
    let rec = after["record"].as_str().unwrap();
    let top = format!("{}/", target.replace('%', "%25").replace('/', "%2F"));
    let held: Vec<(String, String)> = tree(&env, "demo", rec)
        .into_iter()
        .filter_map(|(p, k, _)| Some((p.strip_prefix(&top)?.to_string(), k)))
        .filter(|(p, _)| p.starts_with(".panta/"))
        .collect();
    let obj = |v: &Value| {
        format!(
            ".panta/runtime/evidence/objects/sha256/{}",
            v["sha256"].as_str().unwrap()
        )
    };
    let mut want = vec![
        (obj(&p), "prompt".to_string()),
        (obj(&c), "config".into()),
        (obj(&cb), "config".into()),
        (format!(".panta/runtime/evidence/runs/{RUN}/{key}.start.json"), "file".into()),
        (
            format!(".panta/runtime/evidence/runs/{RUN}/229728a7-0906-4e7a-a777-1b46b422cd07.start.json"),
            "file".into(),
        ),
        (".panta/runtime/spawns/task-m-1.ticket-implement.json".into(), "file".into()),
        (".panta/runtime/spawns/task-m-1.ticket.implement-implement.json".into(), "file".into()),
    ];
    want.sort();
    let mut got = held.clone();
    got.sort();
    assert_eq!(got, want, "only the member's own records, under .panta/");
    assert!(!held
        .iter()
        .any(|(p, _)| p.contains(&their_key) || p.contains("m-2")));
    let b = body(&env, "demo", rec);
    assert_eq!(row(&b, "rhei-prompts", &target)["state"], "present", "{b}");
    assert_eq!(row(&b, "accounting", &target)["state"], "present", "{b}");
    // A root with no `.panta` of its own names none; a secrets file's name
    // is omitted as the root's own would be. §FS-privacy.3
    let omitted: Vec<(&str, &str)> = b["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["path"].as_str().unwrap(), o["reason"].as_str().unwrap()))
        .collect();
    assert!(!omitted.iter().any(|o| o.1 == "reserved"), "{omitted:?}");
    let at = format!("{top}.panta/runtime/spawns/{secret}");
    assert!(omitted.contains(&(at.as_str(), "secret")), "{omitted:?}");
}

/// §FS-workspace.1 §DF-member-evidence-from-the-project: the project's
/// records are reached through no symbolic link, so a `runtime` that links
/// elsewhere brings nothing of what it points at into the member's capture,
/// whose `rhei-prompts` stays a gap.
#[test]
fn a_member_follows_no_link_into_its_project() {
    let env = Env::new("member-link");
    let project = env.dir.join("plans/panta");
    let (root, ids) = member(
        &project,
        "m-1",
        &[("ticket.implement", "implement", Some("s-1"))],
    );
    env.scope("demo", &[&env.dir.join("plans")], &[], &[]);
    let elsewhere = env.dir.join("elsewhere");
    let p = retain(
        &elsewhere,
        b"a prompt from elsewhere
",
    );
    agent_start(&elsewhere, &ids[0], p, Value::Null);
    spawn(&elsewhere, "m-1.ticket.implement", "agent");
    std::os::unix::fs::symlink(elsewhere.join("runtime"), project.join("runtime")).unwrap();

    let v = keep_root(&env, &root);
    let target = v["items"][0]["target"].as_str().unwrap().to_string();
    let rec = v["record"].as_str().unwrap();
    let paths: Vec<String> = tree(&env, "demo", rec).into_iter().map(|e| e.0).collect();
    assert!(!paths.iter().any(|p| p.contains("/.panta/")), "{paths:?}");
    let b = body(&env, "demo", rec);
    let prompts = row(&b, "rhei-prompts", &target);
    assert_eq!(prompts["reason"], "missing_evidence", "{b}");
}

/// §FS-workspace.1 §FS-sources.5 item 3 §DF-uncovered-agent-task-is-a-gap
/// §DF-member-evidence-from-the-project: what a member's project records
/// miss is named. An agent spawn of the member's task that no invocation
/// record covers is an `accounting` gap naming the task; an object a start
/// record names that the project no longer has is a `rhei-prompts` gap; a
/// start record that is no JSON object is not the member's; and the member's
/// own top-level `.panta` is never held, only omitted as `reserved`.
#[test]
fn a_member_names_what_its_project_records_miss() {
    let env = Env::new("member-misses");
    let project = env.dir.join("plans/panta");
    let (root, ids) = member(
        &project,
        "m-1",
        &[("ticket.implement", "implement", Some("s-1"))],
    );
    env.scope("demo", &[&env.dir.join("plans")], &[], &[]);
    let p = retain(&project, b"prompt one\n");
    let gone = json!({"bytes": 3, "sha256": "f".repeat(64), "stored": "original"});
    agent_start(&project, &ids[0], p, gone);
    let runs = project.join("runtime/evidence/runs").join(RUN);
    fs::write(runs.join("cut.start.json"), "{\"task_id\":\"m-1.ticket").unwrap();
    spawn(&project, "m-1.ticket.implement", "agent");
    spawn(&project, "m-1.ticket.green", "agent");
    fs::create_dir_all(root.join(".panta/runtime/spawns")).unwrap();
    fs::write(root.join(".panta/runtime/spawns/x.json"), "{}").unwrap();

    let v = keep_root(&env, &root);
    let target = v["items"][0]["target"].as_str().unwrap().to_string();
    let rec = v["record"].as_str().unwrap();
    let b = body(&env, "demo", rec);
    let acc = row(&b, "accounting", &target);
    assert_eq!(
        (acc["state"].as_str(), acc["reason"].as_str()),
        (
            Some("gap"),
            Some(
                "1 of 2 agent spawns without invocation records: \
                 .panta/runtime/spawns/task-m-1.ticket.green-implement.json"
            )
        )
    );
    let prompts = row(&b, "rhei-prompts", &target);
    assert_eq!(
        (prompts["state"].as_str(), prompts["reason"].as_str()),
        (Some("gap"), Some("1 recorded bytes missing"))
    );
    let paths: Vec<String> = tree(&env, "demo", rec).into_iter().map(|e| e.0).collect();
    assert!(
        !paths.iter().any(|p| p.ends_with("cut.start.json")),
        "{paths:?}"
    );
    assert!(
        !paths
            .iter()
            .any(|p| p.ends_with(".panta/runtime/spawns/x.json")),
        "{paths:?}"
    );
    let omitted: Vec<(&str, &str)> = b["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["path"].as_str().unwrap(), o["reason"].as_str().unwrap()))
        .collect();
    let top = target.replace('%', "%25").replace('/', "%2F");
    assert!(
        omitted.contains(&(&format!("{top}/.panta"), "reserved")),
        "{omitted:?}"
    );
}
