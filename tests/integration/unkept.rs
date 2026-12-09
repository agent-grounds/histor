//! A session a held invocation record names whose transcript no keep held,
//! on a synthetic Panta member: the trace grades it whatever keeps ran.
//! Every byte is made up here. §FS-trace.9 item 6 §DF-named-session-is-graded

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::common::Env;
use crate::fixture::{has_git, repo};
use crate::members::member;

/// A scope over `plans` whose policy requires only `accounting-transcripts`,
/// so an answer is `complete` exactly when every session is held.
pub fn scope(env: &Env, plans: &Path, repos: &[&Path]) {
    env.scope("demo", &[plans], repos, &[]);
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

/// The `(subject, code, detail)` of each gap of an answer, sorted.
pub fn gaps(t: &Value) -> Vec<(String, String, String)> {
    let f = |g: &Value, k: &str| g[k].as_str().unwrap_or_default().to_string();
    let mut v: Vec<_> = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| (f(g, "subject"), f(g, "code"), f(g, "detail")))
        .collect();
    v.sort();
    v
}

/// The `accounting-transcripts` coverage row of `subject` in an answer.
pub fn transcripts(t: &Value, subject: &str) -> Value {
    let rows = t["coverage"].as_array().unwrap();
    let found = rows
        .iter()
        .find(|c| c["source"] == "accounting-transcripts" && c["subject"] == subject);
    found.cloned().unwrap_or_default()
}

/// §FS-trace.9 item 6 §DF-named-session-is-graded: a member whose implement
/// and review sessions its accounting names, the review's transcript gone, is
/// kept as a root bound to its work and its implement session alone; the
/// single-target keep of the review session refuses and appends nothing. The
/// work still answers `partial`, naming the review session, whose
/// `accounting-transcripts` row the trace adds, although the one session a
/// capture holds is `present`: holding one session never covers another.
#[test]
fn a_named_session_no_capture_holds_is_a_gap() {
    if !has_git() {
        return;
    }
    let env = Env::new("unkept-session");
    let app = repo(&env.dir.join("app"), "sha1");
    let project = env.dir.join("plans/panta");
    let runs = [
        ("ticket.implement", "implement", Some("s-1")),
        ("ticket.review-1", "review", Some("s-2")),
    ];
    let (root, _) = member(&project, "m-1", &runs);
    fs::remove_file(env.dir.join("sessions/s-2.jsonl")).unwrap();
    scope(&env, &env.dir.join("plans"), &[&app]);
    let args = ["begin", "--scope", "demo", "--rhei", root.to_str().unwrap()];
    let r = env.histor_in(&app, &args, &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let w = r.out().trim().to_string();
    let keep = |target: &str| {
        let args = ["--json", "keep", "--scope", "demo", target, "--work", &w];
        env.histor(&args)
    };
    let r = keep(root.to_str().unwrap());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let (s1, s2) = (
        "session:local/claude-code/s-1",
        "session:local/claude-code/s-2",
    );
    assert_eq!(keep(s1).code, 0);
    let refused = keep(s2);
    assert_eq!(refused.code, 1, "{}", refused.out());
    assert_eq!(refused.error()["code"], "bytes_missing");

    let r = env.histor(&[
        "--json",
        "trace",
        "--scope",
        "demo",
        &w,
        "--require-complete",
    ]);
    assert_eq!(r.code, 3, "{}", r.out());
    let t = r.json();
    assert_eq!(t["status"], "partial", "{t}");
    assert_eq!(transcripts(&t, s1)["state"], "present", "{t}");
    let row = transcripts(&t, s2);
    assert_eq!(row["state"], "gap", "{t}");
    assert_eq!(row["reason"], "no retained capture holds its transcript");
    assert!(row["evidence"]["record"].is_string(), "{row}");
    let detail = "required source accounting-transcripts is gap";
    let want = vec![(
        s2.to_string(),
        "missing_required".to_string(),
        detail.to_string(),
    )];
    assert_eq!(gaps(&t), want, "{t}");
}
