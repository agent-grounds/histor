//! Every agent attempt of a Panta member is graded on its own: its prompt
//! by the start record of its invocation, its accounting by an invocation
//! record of its spawn's attempt. Synthetic data only, on the project shape
//! of [`crate::members`]. §FS-sources.5 item 3 §FS-workspace.1

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::common::Env;
use crate::fixture::body;
use crate::members::{agent_start, keep_root, member, retain, row, RUN};

/// §FS-sources.5 item 3 §DF-every-invocation-has-its-start-record: a member
/// laid before rhei recorded evidence and run again after holds start
/// records for its later invocations alone. `rhei-prompts` names the agent
/// invocations no start record names, beside any missing bytes, and is
/// `present` only once every invocation's start record is held.
#[test]
fn an_agent_invocation_without_a_start_record_is_a_prompts_gap() {
    let env = Env::new("member-unstarted");
    let project = env.dir.join("plans/panta");
    let (root, ids) = member(
        &project,
        "m-1",
        &[
            ("ticket.implement", "implement", Some("s-1")),
            ("ticket.review-1", "review", Some("s-2")),
        ],
    );
    env.scope("demo", &[&env.dir.join("plans")], &[], &[]);
    let p = retain(&project, b"the later prompt\n");
    let gone = json!({"bytes": 3, "sha256": "f".repeat(64), "stored": "original"});
    agent_start(&project, &ids[1], p.clone(), gone);
    let prompts = |env: &Env| {
        let v = keep_root(env, &root);
        let target = v["items"][0]["target"].as_str().unwrap().to_string();
        let b = body(env, "demo", v["record"].as_str().unwrap());
        row(&b, "rhei-prompts", &target)
    };
    let r = prompts(&env);
    assert_eq!(
        (r["state"].as_str(), r["reason"].as_str()),
        (
            Some("gap"),
            Some("1 recorded bytes missing; 1 of 2 agent invocations without a start record")
        )
    );

    let earlier = retain(&project, b"the earlier prompt\n");
    agent_start(&project, &ids[0], earlier, Value::Null);
    let r = prompts(&env);
    assert_eq!(r["reason"], "1 recorded bytes missing", "{r}");

    agent_start(&project, &ids[1], p, Value::Null);
    assert_eq!(prompts(&env)["state"], "present");
}

/// Writes the project's spawn record `name` of an agent attempt of task
/// `m-1.ticket` in state `supervising`.
fn supervising(project: &Path, name: &str, moves: u64, attempt: u64, ending: &str, killed: u64) {
    let v = json!({"task": "m-1.ticket", "state": "supervising", "moves": moves,
        "attempt": attempt, "kind": "agent", "worker": "cld", "ending": ending,
        "killed": killed, "started": "2026-12-02T04:43:57Z"});
    let dir = project.join("runtime/spawns");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), v.to_string()).unwrap();
}

/// §FS-sources.5 item 3 §DF-uncovered-agent-task-is-a-gap: spawns are
/// answered per attempt. Two visits of a task with invocation records do
/// not cover a third the records do not name, nor a fourth killed together
/// with its run, which writes no invocation record; once the visit resumes
/// and its record is written, the kill its spawn record counts stays named.
#[test]
fn an_attempt_killed_with_its_run_is_an_accounting_gap() {
    let env = Env::new("member-killed");
    let project = env.dir.join("plans/panta");
    let (root, ids) = member(
        &project,
        "m-1",
        &[
            ("ticket", "supervising", Some("s-1")),
            ("ticket", "supervising", Some("s-2")),
        ],
    );
    env.scope("demo", &[&env.dir.join("plans")], &[], &[]);
    supervising(
        &project,
        "task-m-1.ticket-supervising.json",
        0,
        1,
        "exited",
        0,
    );
    supervising(
        &project,
        "task-m-1.ticket-supervising-2.json",
        1,
        1,
        "exited",
        0,
    );
    supervising(
        &project,
        "task-m-1.ticket-supervising-3.json",
        2,
        1,
        "exited",
        0,
    );
    supervising(
        &project,
        "task-m-1.ticket-supervising-4.json",
        3,
        1,
        "killed",
        1,
    );
    let accounting = |env: &Env| {
        let v = keep_root(env, &root);
        let target = v["items"][0]["target"].as_str().unwrap().to_string();
        let b = body(env, "demo", v["record"].as_str().unwrap());
        row(&b, "accounting", &target)
    };
    let at = ".panta/runtime/spawns/task-m-1.ticket-supervising";
    assert_eq!(
        accounting(&env)["reason"],
        format!("2 of 4 agent spawns without invocation records: {at}-3.json, {at}-4.json")
    );

    let visit = ids[1].rsplit_once("::move-").unwrap().0;
    for (n, (moves, attempt)) in [(2, 1), (3, 2)].into_iter().enumerate() {
        let id = format!("{visit}::move-{moves}::attempt-{attempt}");
        let v = json!({"invocation_id": id, "run_id": RUN, "task_id": "m-1.ticket",
            "state": "supervising", "agent": "cld", "agent_family": "claude-code",
            "cli_session": {"id": format!("s-{}", n + 3)}});
        let inv = root.join(format!("runtime/accounting/invocations/r{n}.json"));
        fs::write(inv, v.to_string()).unwrap();
    }
    supervising(
        &project,
        "task-m-1.ticket-supervising-4.json",
        3,
        2,
        "exited",
        1,
    );
    assert_eq!(
        accounting(&env)["reason"],
        format!("1 of 4 agent spawns without invocation records: {at}-4.json")
    );
}
