//! An invocation record rewritten, before any keep held it, to name no start
//! record of its own, on a synthetic Panta member: rhei writes every record
//! with the `invocation_id`, `task_id` and `state` of the agent start record
//! it wrote before the spawn, so a record naming no invocation, a program's,
//! or another task's is a gap, and no model it names is claimed. Every byte
//! is made up here. §FS-sources.5 item 3 §DF-record-names-its-own-start-record

use std::fs;

use serde_json::{json, Value};

use crate::common::sha256;
use crate::fixture::body;
use crate::members::{agent_start, retain, row, RUN};
use crate::rewritten::{setup, Fx, HAIKU, OPUS};

/// Rewrites the member's record with `change`, as an agent of a later state
/// working in the checkout could.
fn rewrite(fx: &Fx, change: impl FnOnce(&mut Value)) {
    let mut v: Value = serde_json::from_slice(&fs::read(&fx.record).unwrap()).unwrap();
    change(&mut v);
    v["model"] = json!(HAIKU);
    fs::write(&fx.record, v.to_string()).unwrap();
}

/// Keeps the root and asserts its `accounting` row is a gap for `reason`,
/// naming the record; that the work answers `partial` on the root; and that
/// neither the answer nor the PR block names a model for the record.
/// Returns the keep's record body and the root's id.
fn is_judged(fx: &Fx, reason: &str) -> (Value, String) {
    let v = fx.keep();
    let target = v["items"][0]["target"].as_str().unwrap().to_string();
    let b = body(&fx.env, "demo", v["record"].as_str().unwrap());
    let accounting = row(&b, "accounting", &target);
    let reason = format!("{reason}: runtime/accounting/invocations/{:032x}.json", 1);
    assert_eq!(
        (accounting["state"].as_str(), accounting["reason"].as_str()),
        (Some("gap"), Some(reason.as_str()))
    );
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    let gap = |g: &Value| g["subject"] == target.as_str() && g["code"] == "missing_required";
    assert!(t["gaps"].as_array().unwrap().iter().any(gap), "{t}");
    assert_eq!(Fx::models(&t), ["implement null"], "no model is claimed");
    let args = ["trace", "--scope", "demo", &fx.work, "--format", "pr"];
    let pr = fx.env.histor(&args).out();
    assert!(
        pr.contains("Histor-Model: implement unknown claude-code 1\n"),
        "{pr}"
    );
    assert!(!pr.contains(HAIKU) && !pr.contains(OPUS), "{pr}");
    (b, target)
}

/// §FS-sources.5 item 3 §DF-record-names-its-own-start-record: a record whose
/// `invocation_id` was deleted, its model rewritten, is judged by no start
/// record, so it is a gap of its own, never a record that escapes them all.
#[test]
fn a_record_naming_no_invocation_id_is_a_gap() {
    let Some(fx) = setup("unowned-unnamed") else {
        return;
    };
    rewrite(&fx, |v| {
        v.as_object_mut().unwrap().remove("invocation_id");
    });
    is_judged(&fx, "1 of 1 invocation records name no invocation id");
}

/// §FS-sources.5 item 3 §DF-record-names-its-own-start-record
/// §DF-every-invocation-has-its-start-record: a record pointed at a
/// program's start record of its own task and state is judged by none: a
/// program hands no model and records no agent's prompt, so the record is a
/// gap of `accounting`, and of `rhei-prompts` as an invocation without a
/// start record.
#[test]
fn a_record_naming_a_programs_start_record_is_a_gap() {
    let Some(fx) = setup("unowned-program") else {
        return;
    };
    let project = fx.root.parent().unwrap();
    let task = "m-1.ticket.implement";
    let id = format!("{task}::implement::program::visit-1::run-{RUN}::move-0::attempt-1");
    let config = retain(project, b"{\"program\":{\"command\":[\"true\"]}}");
    let start = json!({"schema": "rhei.evidence.invocation.v1", "phase": "start",
        "kind": "program", "invocation_id": id, "run_id": RUN, "task_id": task,
        "state": "implement", "argv": ["true"], "cwd": "/elsewhere", "config": config,
        "grants": [], "seal": null});
    let key = &sha256(id.as_bytes())[..32];
    let runs = project.join("runtime/evidence/runs").join(RUN);
    fs::write(runs.join(format!("{key}.start.json")), start.to_string()).unwrap();
    rewrite(&fx, |v| v["invocation_id"] = json!(id));
    let (b, target) = is_judged(
        &fx,
        "1 of 1 invocation records name the start record of another invocation",
    );
    assert_eq!(
        row(&b, "rhei-prompts", &target)["reason"],
        "1 of 1 agent invocations without a start record"
    );
}

/// §FS-sources.5 item 3 §DF-record-names-its-own-start-record: a record
/// pointed at the agent start record of another task, whose configuration
/// handed the model the record was rewritten to name, is not answered by
/// that start record's model: it is a gap, and neither model is claimed.
#[test]
fn a_record_naming_another_invocations_start_record_is_a_gap() {
    let Some(fx) = setup("unowned-other") else {
        return;
    };
    let project = fx.root.parent().unwrap();
    let config = json!({"agent": "cld", "family": "claude-code", "model": HAIKU,
                        "model_name": HAIKU, "model_provider": "anthropic"});
    let config = retain(project, config.to_string().as_bytes());
    let id = format!(
        "m-1.ticket.describe::implement::cld-yolo-anthropic-claude-haiku-4-5::visit-1\
         ::run-{RUN}::move-1::attempt-1"
    );
    agent_start(project, &id, retain(project, b"prompt\n"), config);
    rewrite(&fx, |v| v["invocation_id"] = json!(id));
    is_judged(
        &fx,
        "1 of 1 invocation records name the start record of another invocation",
    );
}
