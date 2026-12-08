//! An agent invocation that names no session, on a synthetic Panta member
//! shaped like a laid plan's: its accounting records as rhei writes them, one
//! of them an attempt killed before its harness reported the session. Every
//! byte is made up here. §FS-sources.3 §FS-identifiers.1

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::common::Env;
use crate::fixture::{body, has_git, repo};
use crate::members::{keep_root, member, RUN};

/// A scope over `plans` whose policy requires only `accounting-transcripts`,
/// so an answer is `complete` exactly when every session is held.
fn scope(env: &Env, plans: &Path, repos: &[&Path], edits: &[(&str, &str)]) {
    env.scope("demo", &[plans], repos, edits);
    let file = env.scope_file("demo");
    let text: String = fs::read_to_string(&file)
        .unwrap()
        .lines()
        .map(|l| match l.starts_with("require ") {
            true => "require = [\"accounting-transcripts\"]\n".to_string(),
            false => format!("{l}\n"),
        })
        .collect();
    fs::write(&file, text).unwrap();
}

/// A member with a named implement session and a review attempt killed
/// before it reported one, plus records of an older rhei: a codex attempt
/// with no family and no session, and a program with neither.
fn laid(env: &Env) -> (std::path::PathBuf, String) {
    let project = env.dir.join("plans/panta");
    let (root, ids) = member(
        &project,
        "m-1",
        &[
            ("ticket.implement", "implement", Some("s-1")),
            ("ticket.review-1", "review", None),
        ],
    );
    let inv = root.join("runtime/accounting/invocations");
    let old = json!({"schema": "rhei.accounting.invocation.v1",
        "invocation_id": "m-1.ticket.fix-1::fix::codex::visit-1::run-old::move-0::attempt-2",
        "run_id": "old", "task_id": "m-1.ticket.fix-1", "state": "fix",
        "agent": "codex", "agent_family": null, "extraction_status": "no-usage-emitted"});
    fs::write(inv.join(format!("{:032x}.json", 9)), old.to_string()).unwrap();
    let program = json!({"schema": "rhei.accounting.invocation.v1",
        "invocation_id": "m-1.ticket::collect::make::visit-1", "run_id": RUN,
        "task_id": "m-1.ticket", "state": "collect", "agent": "make"});
    fs::write(inv.join(format!("{:032x}.json", 10)), program.to_string()).unwrap();
    (root, ids[1].clone())
}

fn trace(env: &Env, q: &str) -> Value {
    env.histor(&["--json", "trace", "--scope", "demo", q])
        .json()
}

/// §FS-sources.3 §FS-identifiers.1 §DF-unnamed-session-is-a-gap: a keep of
/// the member records each session-bearing invocation with no session id,
/// its family read from `agent` when the record names none, as an
/// `invocation` node `part-of` the root and its run with an
/// `accounting-transcripts` gap whose subject it is. The work bound to the
/// root answers `partial`, one `missing_required` gap per such invocation,
/// although its one named session is held; the keep still has its receipt,
/// and the program's record adds nothing.
#[test]
fn an_invocation_without_a_session_id_is_a_gap_of_its_own() {
    if !has_git() {
        return;
    }
    let env = Env::new("unnamed-gap");
    let app = repo(&env.dir.join("app"), "sha1");
    let (root, killed) = laid(&env);
    scope(&env, &env.dir.join("plans"), &[&app], &[]);
    let args = ["begin", "--scope", "demo", "--rhei", root.to_str().unwrap()];
    let r = env.histor_in(&app, &args, &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let w = r.out().trim().to_string();
    let r = env.histor(&["--json", "keep", "--scope", "demo", "--all"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let r = env.histor(&[
        "--json",
        "keep",
        "--scope",
        "demo",
        root.to_str().unwrap(),
        "--work",
        &w,
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert!(v["receipt"].is_string(), "the receipt stands: {v}");
    let target = v["items"][0]["target"].as_str().unwrap().to_string();
    let inv = |n: u32| format!("{target}/invocation/{n:032x}");
    let (review, fix) = (inv(2), inv(9));

    let b = body(&env, "demo", v["record"].as_str().unwrap());
    let mut gaps: Vec<(&str, &str)> = b["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["source"] == "accounting-transcripts" && c["state"] == "gap")
        .map(|c| {
            (
                c["subject"].as_str().unwrap(),
                c["reason"].as_str().unwrap(),
            )
        })
        .collect();
    gaps.sort();
    let want = [
        (review.as_str(), "no session id"),
        (fix.as_str(), "no session id"),
    ];
    assert_eq!(gaps, want);

    let t = trace(&env, &w);
    assert_eq!(t["status"], "partial", "{t}");
    let held = t["coverage"].as_array().unwrap().iter().any(|c| {
        c["source"] == "accounting-transcripts"
            && c["state"] == "present"
            && c["subject"] == "session:local/claude-code/s-1"
    });
    assert!(held, "the named session is held: {t}");
    let node = |id: &str| {
        let nodes = t["nodes"].as_array().unwrap();
        nodes
            .iter()
            .find(|n| n["id"] == id)
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(node(&review)["kind"], "invocation", "{t}");
    let attrs = &node(&review)["attributes"];
    assert_eq!(attrs["invocation_id"], killed.as_str());
    let at = |k: &str| attrs[k].as_str();
    assert_eq!(
        (at("task_id"), at("state"), at("harness")),
        (
            Some("m-1.ticket.review-1"),
            Some("review"),
            Some("claude-code")
        )
    );
    assert_eq!(node(&fix)["attributes"]["harness"], "codex");
    let part_of = |from: &str, to: &str| {
        let rels = t["relations"].as_array().unwrap();
        rels.iter()
            .any(|r| r["from"] == from && r["type"] == "part-of" && r["to"] == to)
    };
    let run = format!("{target}/run/{RUN}");
    assert!(part_of(&review, &target) && part_of(&review, &run), "{t}");
    let mut missing: Vec<&str> = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["code"] == "missing_required")
        .filter_map(|g| g["subject"].as_str())
        .collect();
    missing.sort();
    assert_eq!(missing, [review.as_str(), fix.as_str()], "{t}");
    assert!(node(&inv(10)).is_null(), "a program names no session: {t}");
}

/// §FS-sources.3 §DF-unnamed-session-is-a-gap: with sessions not enrolled,
/// no session is held or sought, and an invocation without one adds nothing.
#[test]
fn an_unnamed_invocation_is_no_gap_where_sessions_are_not_enrolled() {
    let env = Env::new("unnamed-unenrolled");
    let edit = [("sessions          = \"accounting\"\n", "")];
    scope(&env, &env.dir.join("plans"), &[], &edit);
    let (root, _) = laid(&env);
    let v = keep_root(&env, &root);
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert!(!b.to_string().contains("/invocation/"), "{b}");
}
