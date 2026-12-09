//! A Claude Code session's subagent files that cannot be held as they
//! stand: a symlink is never followed, and it, a file histor cannot read and
//! a subagent's metadata without its transcript are each a gap of its
//! session. §FS-sources.3 §DF-whole-session
//! §DF-unreadable-session-file-is-a-gap §DF-subagent-is-part-of-its-session

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};

use serde_json::Value;

use crate::common::Run;
use crate::served::{held, lines, omitted, setup, write, Fx, HAIKU, OPUS, SONNET};

/// §FS-sources.3 §DF-whole-session §DF-subagent-is-part-of-its-session: a
/// symlinked `subagents` directory, a symlink standing where a session's
/// directory would, and a symlinked subagent transcript are not followed:
/// each is a `special-file` omission, the models behind them are not read,
/// and each makes its session a gap rather than `present`.
#[test]
fn a_symlinked_subagents_directory_is_not_followed_and_is_a_gap() {
    let sessions = [("s-l", OPUS), ("s-m", OPUS), ("s-n", OPUS)];
    let Some(fx) = setup("served-symlink", &sessions) else {
        return;
    };
    let elsewhere = fx.env.dir.join("elsewhere");
    write(&elsewhere.join("agent-9.jsonl"), &lines(&[SONNET]));
    write(&fx.store.join("s-l.jsonl"), &lines(&[OPUS]));
    fs::create_dir_all(fx.store.join("s-l")).unwrap();
    symlink(&elsewhere, fx.store.join("s-l/subagents")).unwrap();
    write(&fx.store.join("s-m.jsonl"), &lines(&[OPUS]));
    symlink(&elsewhere, fx.store.join("s-m")).unwrap();
    write(&fx.store.join("s-n.jsonl"), &lines(&[OPUS]));
    let sub = fx.store.join("s-n/subagents");
    write(
        &sub.join("agent-1.meta.json"),
        "{\"agentType\":\"general\"}\n",
    );
    symlink(elsewhere.join("agent-9.jsonl"), sub.join("agent-1.jsonl")).unwrap();
    let all = fx.keep();
    assert_eq!(held(&fx, &all, "s-l"), ["claude-code/s-l.jsonl"]);
    assert_eq!(held(&fx, &all, "s-m"), ["claude-code/s-m.jsonl"]);
    let special = |p: &str| vec![(p.to_string(), "special-file".to_string())];
    assert_eq!(omitted(&all, "s-l"), special("claude-code/s-l/subagents"));
    assert_eq!(omitted(&all, "s-m"), special("claude-code/s-m"));
    let link = "claude-code/s-n/subagents/agent-1.jsonl";
    assert_eq!(omitted(&all, "s-n"), special(link));
    let models: Vec<Value> = fx.models().iter().map(|r| r["model"].clone()).collect();
    assert_eq!(models, [Value::from(OPUS)]);
    let linked = |p: &str| {
        gap(&format!(
            "1 link or special file where its subagents would be kept, not followed: {p}"
        ))
    };
    assert_eq!(
        graded(&fx, &all, "s-l"),
        linked("claude-code/s-l/subagents")
    );
    assert_eq!(graded(&fx, &all, "s-m"), linked("claude-code/s-m"));
    assert_eq!(graded(&fx, &all, "s-n"), linked(link));
}

/// §FS-sources.3 §FS-keep.7 item 4 §DF-unreadable-session-file-is-a-gap: a
/// subagent transcript that cannot be read is held nowhere, named
/// `unreadable`, and makes its session a gap with a `bytes_missing` finding
/// and no receipt, the first time and once the scope holds the session.
#[test]
fn an_unreadable_subagent_file_is_a_gap_of_its_session() {
    let Some(fx) = setup("served-unreadable", &[("s-u", OPUS), ("s-v", OPUS)]) else {
        return;
    };
    write(&fx.store.join("s-u.jsonl"), &lines(&[OPUS]));
    write(
        &fx.store.join("s-u/subagents/agent-1.jsonl"),
        &lines(&[OPUS]),
    );
    let locked = fx.store.join("s-u/subagents/agent-2.jsonl");
    write(&locked, &lines(&[HAIKU]));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&locked).is_ok() {
        return; // permissions do not bind this user
    }
    write(&fx.store.join("s-v.jsonl"), &lines(&[OPUS]));
    let path = "claude-code/s-u/subagents/agent-2.jsonl";
    let gap = format!("1 of 2 files beside its transcript cannot be read: {path}");
    let check = |all: &Run, sel: &str| {
        assert_eq!(all.code, 0, "{}", all.out());
        let a = all.json();
        assert_eq!(a["receipt"], Value::Null, "{a}");
        let found = a["findings"].as_array().unwrap().iter();
        let found: Vec<&Value> = found.filter(|f| f["code"] == "bytes_missing").collect();
        assert_eq!(found.len(), 1, "{a}");
        assert!(found[0]["detail"]
            .as_str()
            .unwrap()
            .ends_with(&format!("{path} cannot be read")));
        assert_eq!(
            omitted(&a, "s-u"),
            [(path.to_string(), "unreadable".to_string())]
        );
        let t = fx
            .env
            .histor(&["--json", "trace", "--scope", "demo", sel])
            .json();
        let rows = t["coverage"].as_array().unwrap().iter();
        let row = rows
            .filter(|c| c["subject"] == sel && c["source"] == "accounting-transcripts")
            .collect::<Vec<_>>();
        assert_eq!(row.len(), 1, "{t}");
        assert_eq!(
            (&row[0]["state"], &row[0]["reason"]),
            (&Value::from("gap"), &Value::from(gap.as_str()))
        );
    };
    let first = fx.keep_all();
    let rec = first.json();
    let items = rec["items"].as_array().unwrap().iter();
    let sel = items
        .filter_map(|i| i["target"].as_str())
        .find(|t| t.ends_with("/claude-code/s-u"))
        .expect("the session is an item")
        .to_string();
    check(&first, &sel);
    assert_eq!(held(&fx, &rec, "s-v"), ["claude-code/s-v.jsonl"]);
    // Held once, a later subagent it cannot read is still a gap, never dropped.
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
    let ok = fx.keep_all();
    assert_eq!(ok.code, 0, "{}", ok.out());
    let later = fx.store.join("s-u/subagents/agent-3.jsonl");
    write(&later, &lines(&[HAIKU]));
    fs::set_permissions(&later, fs::Permissions::from_mode(0o000)).unwrap();
    let again = fx.keep_all();
    let path3 = "claude-code/s-u/subagents/agent-3.jsonl";
    let a = again.json();
    assert_eq!(
        omitted(&a, "s-u"),
        [(path3.to_string(), "unreadable".to_string())],
        "{a}"
    );
    assert_eq!(a["receipt"], Value::Null, "{a}");
    fs::set_permissions(&later, fs::Permissions::from_mode(0o644)).unwrap();
}

/// The `(state, reason)` of the `accounting-transcripts` row trace gives the
/// session `id` that the keep result `rec` holds.
fn graded(fx: &Fx, rec: &Value, id: &str) -> (String, String) {
    let items = rec["items"].as_array().unwrap().iter();
    let end = format!("/claude-code/{id}");
    let sel = items
        .filter_map(|i| i["target"].as_str())
        .find(|t| t.ends_with(&end))
        .expect("the session is an item");
    let t = fx
        .env
        .histor(&["--json", "trace", "--scope", "demo", sel])
        .json();
    let rows = t["coverage"].as_array().unwrap().iter();
    let rows: Vec<&Value> = rows
        .filter(|c| c["subject"] == sel && c["source"] == "accounting-transcripts")
        .collect();
    assert_eq!(rows.len(), 1, "{t}");
    let field = |k: &str| rows[0][k].as_str().unwrap_or_default().to_string();
    (field("state"), field("reason"))
}

fn gap(reason: &str) -> (String, String) {
    ("gap".to_string(), reason.to_string())
}

fn present() -> (String, String) {
    ("present".to_string(), String::new())
}

/// §FS-sources.3 §FS-sources.8 item 6 §DF-subagent-is-part-of-its-session: a
/// subagent's `.meta.json` with no transcript beside it, at the top of
/// `subagents/` or in a workflow, makes its session a gap naming each, with no
/// finding, so the receipt stands, and a repeat keeps the same record.
#[test]
fn a_meta_file_without_its_transcript_is_a_gap() {
    let Some(fx) = setup("subagents-lone", &[("s-g", OPUS)]) else {
        return;
    };
    write(&fx.store.join("s-g.jsonl"), &lines(&[OPUS]));
    let sub = fx.store.join("s-g/subagents");
    write(
        &sub.join("agent-a.meta.json"),
        "{\"agentType\":\"general\"}\n",
    );
    write(&sub.join("agent-b.jsonl"), &lines(&[HAIKU]));
    write(
        &sub.join("agent-b.meta.json"),
        "{\"agentType\":\"general\"}\n",
    );
    let wf = sub.join("workflows/wf_1");
    write(
        &wf.join("agent-c.meta.json"),
        "{\"agentType\":\"worker\"}\n",
    );
    let first = fx.keep_all();
    assert_eq!(first.code, 0, "{}", first.out());
    let a = first.json();
    assert!(a["receipt"].is_string(), "the receipt stands: {a}");
    let findings = a["findings"].as_array().unwrap();
    assert!(findings.iter().all(|f| f["code"] != "bytes_missing"), "{a}");
    assert!(held(&fx, &a, "s-g").contains(&"claude-code/s-g/subagents/agent-a.meta.json".into()));
    let reason = "2 subagents without a transcript: agent-a, workflows/wf_1/agent-c";
    assert_eq!(graded(&fx, &a, "s-g"), gap(reason));
    let again = fx.keep_all().json();
    assert_eq!(again["record"], a["record"], "a repeat: {again}");
    assert_eq!(graded(&fx, &again, "s-g"), gap(reason));
}

/// §FS-sources.3 §DF-subagent-is-part-of-its-session: a session whose every
/// meta file has its transcript beside it is present, and so is one with no
/// directory beside its transcript; a lone meta file is a gap only until its
/// transcript is written beside it.
#[test]
fn a_meta_file_with_its_transcript_stays_present() {
    let sessions = [("s-p", OPUS), ("s-o", OPUS), ("s-q", OPUS)];
    let Some(fx) = setup("subagents-paired", &sessions) else {
        return;
    };
    for id in ["s-p", "s-o", "s-q"] {
        write(&fx.store.join(format!("{id}.jsonl")), &lines(&[OPUS]));
    }
    let sub = fx.store.join("s-p/subagents");
    for at in ["agent-1", "workflows/wf_1/agent-2"] {
        write(&sub.join(format!("{at}.jsonl")), &lines(&[HAIKU]));
        write(
            &sub.join(format!("{at}.meta.json")),
            "{\"agentType\":\"general\"}\n",
        );
    }
    let lone = fx.store.join("s-q/subagents/agent-3.meta.json");
    write(&lone, "{\"agentType\":\"general\"}\n");
    let first = fx.keep_all();
    assert_eq!(first.code, 0, "{}", first.out());
    let a = first.json();
    assert_eq!(graded(&fx, &a, "s-p"), present());
    assert_eq!(graded(&fx, &a, "s-o"), present());
    let reason = "1 subagent without a transcript: agent-3";
    assert_eq!(graded(&fx, &a, "s-q"), gap(reason));
    write(&lone.with_file_name("agent-3.jsonl"), &lines(&[HAIKU]));
    let later = fx.keep_all().json();
    assert_eq!(graded(&fx, &later, "s-q"), present());
}
