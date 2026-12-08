//! Every agent attempt of a Panta member is graded on its own: its prompt
//! by the start record of its invocation, its accounting by an invocation
//! record of its spawn's attempt. Synthetic data only, on the project shape
//! of [`crate::members`]. §FS-sources.5 item 3 §FS-workspace.1

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::common::Env;
use crate::fixture::{body, has_git, repo};
use crate::members::{agent_start, keep_root, member, retain, row, RUN};

const KILLED: &str = "killed together with its run";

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
        let kill = format!("{target}/spawn/task-m-1.ticket-supervising-4");
        (row(&b, "accounting", &target), row(&b, "accounting", &kill))
    };
    let at = ".panta/runtime/spawns/task-m-1.ticket-supervising";
    let (r, kill) = accounting(&env);
    assert_eq!(
        r["reason"],
        format!("1 of 4 agent spawns without invocation records: {at}-3.json")
    );
    assert_eq!(
        (kill["state"].as_str(), kill["reason"].as_str()),
        (Some("gap"), Some(KILLED))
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
    let (r, kill) = accounting(&env);
    assert_eq!(r["state"], "present", "{r}");
    assert_eq!(kill["reason"], KILLED, "{kill}");
}

/// §FS-sources.5 item 3 §DF-uncovered-agent-task-is-a-gap: a killed visit
/// is a node of its own whose `accounting` gap no later capture closes. A
/// work bound to the member stays `partial` after `rhei reset` sweeps the
/// task's spawn records but keeps its invocation records, and a project
/// `runtime/spawns` histor cannot list through is a gap on the root's row.
#[test]
fn a_killed_visit_stays_a_gap_after_its_spawn_record_is_swept() {
    if !has_git() {
        return;
    }
    let env = Env::new("member-swept");
    let app = repo(&env.dir.join("app"), "sha1");
    let project = env.dir.join("plans/panta");
    let (root, _) = member(&project, "m-1", &[("ticket", "supervising", Some("s-1"))]);
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &[]);
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let text: Vec<String> = text
        .lines()
        .map(|l| match l.starts_with("require ") {
            true => "require = [\"accounting\"]".to_string(),
            false => l.to_string(),
        })
        .collect();
    fs::write(&file, text.join("\n") + "\n").unwrap();
    let first = "task-m-1.ticket-supervising.json";
    supervising(&project, first, 0, 1, "exited", 0);
    supervising(
        &project,
        "task-m-1.ticket-supervising-2.json",
        1,
        1,
        "killed",
        1,
    );
    let args = ["begin", "--scope", "demo", "--rhei", root.to_str().unwrap()];
    let r = env.histor_in(&app, &args, &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let w = r.out().trim().to_string();
    let target = keep_root(&env, &root)["items"][0]["target"]
        .as_str()
        .unwrap()
        .to_string();
    let kill = format!("{target}/spawn/task-m-1.ticket-supervising-2");
    let gaps = |env: &Env| {
        let t = env
            .histor(&["--json", "trace", "--scope", "demo", &w])
            .json();
        assert_eq!(t["status"], "partial", "{t}");
        let rows = t["gaps"].as_array().unwrap().iter();
        rows.map(|g| g["subject"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(gaps(&env), std::slice::from_ref(&kill));

    fs::remove_dir_all(project.join("runtime/spawns")).unwrap();
    let v = keep_root(&env, &root);
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert_eq!(row(&b, "accounting", &target)["state"], "present");
    assert_eq!(gaps(&env), std::slice::from_ref(&kill));
    let r = env.histor(&["trace", "--scope", "demo", &w, "--require-complete"]);
    assert_eq!(r.code, 3, "{}", r.out());

    let elsewhere = env.dir.join("spawns");
    fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, project.join("runtime/spawns")).unwrap();
    let v = keep_root(&env, &root);
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    let r = row(&b, "accounting", &target);
    assert_eq!(
        r["reason"], ".panta/runtime/spawns is not a directory histor can list",
        "{r}"
    );
}
