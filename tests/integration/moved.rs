//! An invocation record a later capture of its root no longer holds at the
//! path histor held it at: renamed, copied under another name, or removed
//! and replaced by one of another invocation. rhei writes each record once,
//! under a name it never reuses, and never moves or removes one, so each is
//! reported as a rewrite instead of answered from. Every byte is made up
//! here. §FS-sources.1 §DF-held-record-is-not-moved

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::rewritten::{setup, Fx};

/// The record's bytes, rewritten to name session `s-9`, whose transcript
/// names it, as another plan's session.
fn repointed(fx: &Fx) -> Value {
    let foreign = fx.env.dir.join("other/s-9.jsonl");
    fs::create_dir_all(foreign.parent().unwrap()).unwrap();
    fs::write(&foreign, "{\"sessionId\":\"s-9\"}\n").unwrap();
    let mut v: Value = serde_json::from_slice(&fs::read(&fx.record).unwrap()).unwrap();
    v["cli_session"] = json!({"id": "s-9", "store_path": foreign.to_str().unwrap()});
    v
}

/// Keeps the root, has `change` move its held record, keeps it again, and
/// returns the root, the exit of `trace --require-complete`, its
/// `record_rewritten` details and the sessions its model rows name.
fn after(
    tag: &str,
    change: impl Fn(&Fx, &Path),
) -> Option<(String, i32, Vec<String>, Vec<String>)> {
    let fx = setup(tag)?;
    let v = fx.keep();
    let root = v["items"][0]["target"].as_str().unwrap().to_string();
    let (code, _) = fx.trace();
    assert_eq!(code, 0, "complete before the change");
    let other = fx.record.with_file_name(format!("{:032x}.json", 0x7f3e));
    change(&fx, &other);
    fx.keep();
    let (code, t) = fx.trace();
    let rewritten = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["code"] == "record_rewritten" && g["subject"] == root.as_str())
        .map(|g| g["detail"].as_str().unwrap().to_string())
        .collect();
    let sessions = t["models"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["transcripts"].as_array().unwrap().clone())
        .filter_map(|s| s.as_str().map(String::from))
        .collect();
    Some((root, code, rewritten, sessions))
}

fn name(n: u32) -> String {
    format!("runtime/accounting/invocations/{n:032x}.json")
}

/// §FS-sources.1 §DF-held-record-is-not-moved: a held record removed and
/// written again under another name, its session repointed at another
/// plan's, is a `record_rewritten` gap of its root on the path it is gone
/// from and on the path that holds its invocation, and the rows still name
/// the session rhei recorded.
#[test]
fn a_held_record_renamed_and_repointed_is_a_conflict() {
    let Some((_, code, gaps, sessions)) = after("moved-renamed", |fx, other| {
        fs::write(other, repointed(fx).to_string()).unwrap();
        fs::remove_file(&fx.record).unwrap();
    }) else {
        return;
    };
    assert_eq!(code, 3);
    assert_eq!(gaps.len(), 2, "{gaps:?}");
    assert!(
        gaps[0].starts_with(&format!("{} is no longer held", name(1))),
        "{gaps:?}"
    );
    assert!(
        gaps[1].starts_with(&format!("{} names invocation ", name(0x7f3e))),
        "{gaps:?}"
    );
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    assert!(sessions[0].ends_with("/s-1"), "{sessions:?}");
}

/// §FS-sources.1 §DF-held-record-is-not-moved: a copy of a held record under
/// another name, naming another session, beside the record left as it was,
/// is a gap on the path that holds the invocation again.
#[test]
fn a_held_record_copied_under_another_name_is_a_conflict() {
    let Some((_, code, gaps, sessions)) = after("moved-copied", |fx, other| {
        fs::write(other, repointed(fx).to_string()).unwrap();
    }) else {
        return;
    };
    assert_eq!(code, 3);
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!(
        gaps[0].starts_with(&format!("{} names invocation ", name(0x7f3e))),
        "{gaps:?}"
    );
    assert!(sessions.iter().all(|s| s.ends_with("/s-1")), "{sessions:?}");
}

/// §FS-sources.1 §DF-held-record-is-not-moved: a held record removed, and
/// one of another invocation written in its place, is a gap on the path it
/// is gone from, so the record that replaced it never stands for it.
#[test]
fn a_held_record_replaced_by_another_invocation_is_a_conflict() {
    let Some((_, code, gaps, sessions)) = after("moved-replaced", |fx, other| {
        let mut v = repointed(fx);
        v["invocation_id"] = json!("m-1.ticket.implement::implement::forged::visit-1");
        fs::write(other, v.to_string()).unwrap();
        fs::remove_file(&fx.record).unwrap();
    }) else {
        return;
    };
    assert_eq!(code, 3);
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!(
        gaps[0].starts_with(&format!("{} is no longer held", name(1))),
        "{gaps:?}"
    );
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    assert!(sessions[0].ends_with("/s-1"), "{sessions:?}");
}
