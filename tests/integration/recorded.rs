//! A work is recorded only by a record that retains a policy: a link, a
//! declaration or a trailer never records one, and a work with no readable
//! policy is a gap. Synthetic data only.

use std::fs;

use serde_json::{json, Value};

use crate::common::*;
use crate::fixture::has_git;
use crate::works::{gaps, gate, run, unrecorded_trailer, PR, UNRECORDED};

/// §FS-link item 2 §FS-trace.9 item 6 §DF-a-work-is-recorded-by-a-policy: the
/// work only a commit's trailer names cannot be linked into the scope, and a
/// declaration an older histor wrote, naming it in its `work` array, records
/// it neither for trace, nor for a block line, nor for `begin --work`: the
/// pull request stays `partial` with the same `work_unrecorded` gap.
#[test]
fn no_link_or_declaration_records_a_work_a_trailer_alone_names() {
    if !has_git() {
        return;
    }
    let env = Env::new("works-unrecorded-link");
    let w = unrecorded_trailer(&env);
    let (_, t) = gate(&env, PR);
    let g = gaps(&t, UNRECORDED);
    let refused = |r: &Run| (r.code, r.error()["code"].as_str().unwrap().to_string());
    let link = ["--json", "link", "--scope", "demo", "--as", "part-of"];
    let r = env.histor(&[&link[..], &[UNRECORDED, &w]].concat());
    assert_eq!(refused(&r), (2, "selector_invalid".into()), "{}", r.out());
    assert!(r.error()["detail"]
        .as_str()
        .unwrap()
        .contains("recorded no such work"));

    let rel = json!([{"from": UNRECORDED, "type": "part-of", "to": w, "basis": "declared",
                      "evidence": null}]);
    let vault = env.vault("demo");
    let body = put_object(&vault, &canonical(&event(rel, json!({}))));
    let mut both = [UNRECORDED, w.as_str()];
    both.sort();
    append_record(
        &vault,
        "declare",
        &both,
        None,
        Some(&body),
        &[],
        Value::Null,
    );
    let (code, t) = gate(&env, PR);
    assert_eq!((code, gaps(&t, UNRECORDED)), (3, g), "{t}");
    // The pull request's own block names it; spliced back, it joins nothing.
    let json = env.dir.join("pull.json");
    let mut pr: Value = serde_json::from_slice(&fs::read(&json).unwrap()).unwrap();
    pr["body"] = json!(run(&env, &["trace", PR, "--format", "pr"]));
    fs::write(&json, pr.to_string()).unwrap();
    run(
        &env,
        &[
            "keep",
            PR,
            "--work",
            &w,
            "--from-json",
            json.to_str().unwrap(),
        ],
    );
    let (code, t) = gate(&env, PR);
    let claim = format!(
        "claim_unrecognized the block names {UNRECORDED}, but the scope has recorded no such work"
    );
    assert_eq!((code, gaps(&t, PR)), (3, vec![claim]), "{t}");
    let app = env.dir.join("app");
    let begin = ["--json", "begin", "--scope", "demo", "--work", UNRECORDED];
    let r = env.histor(&[&begin[..], &["--repo", app.to_str().unwrap()]].concat());
    assert_eq!(refused(&r), (2, "selector_invalid".into()), "{}", r.out());
}

/// §FS-trace.9 item 6 §DF-each-work-is-graded-on-its-own: a capture binds
/// [`WORK_A`] under a policy object that is not a policy, so nothing says
/// what the work requires: its answer is `partial` with a `missing_required`
/// gap on the work, never `complete`.
#[test]
fn a_work_whose_policy_cannot_be_read_is_a_gap() {
    let env = Env::new("works-policy-unreadable");
    let vault = env.init("demo");
    let policy = put_object(&vault, b"not a policy\n");
    let parent = head(&vault);
    let p = read_record(&vault, &parent);
    let seq: u64 = p["seq"].as_str().unwrap().parse().unwrap();
    let v = json!({"schema": "histor.record.v1", "scope": p["scope"],
                   "seq": (seq + 1).to_string(), "parent": parent, "kind": "capture",
                   "work": [WORK_A], "policy": policy, "tree": null, "body": null,
                   "objects": [policy], "erasure": null});
    set_head(&vault, &write_bytes(&vault, &canonical(&v)));
    let (code, t) = gate(&env, WORK_A);
    let unread = "missing_required the policy retained for the work cannot be read, \
                  so nothing says what it requires";
    assert_eq!(
        (code, gaps(&t, WORK_A)),
        (3, vec![unread.to_string()]),
        "{t}"
    );
}
