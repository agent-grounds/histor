//! Every agent attempt of a Panta member is graded on its own: its prompt
//! by the start record of its invocation, its accounting by an invocation
//! record of its spawn's attempt. Synthetic data only, on the project shape
//! of [`crate::members`]. §FS-sources.5 item 3 §FS-workspace.1

use serde_json::{json, Value};

use crate::common::Env;
use crate::fixture::body;
use crate::members::{agent_start, keep_root, member, retain, row};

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
