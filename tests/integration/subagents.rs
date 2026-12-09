//! A Claude Code session's subagent files that cannot be held as they
//! stand: a symlink is never followed and a file histor cannot read is a gap
//! of its session. §FS-sources.3 §DF-whole-session
//! §DF-unreadable-session-file-is-a-gap

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};

use serde_json::Value;

use crate::common::Run;
use crate::served::{held, lines, omitted, setup, write, HAIKU, OPUS, SONNET};

/// §FS-sources.3 §DF-whole-session: a symlinked `subagents` directory, and a
/// symlink standing where a session's directory would, are not followed:
/// each is a `special-file` omission, and the models behind them are not read.
#[test]
fn a_symlinked_subagents_directory_is_not_followed() {
    let Some(fx) = setup("served-symlink", &[("s-l", OPUS), ("s-m", OPUS)]) else {
        return;
    };
    let elsewhere = fx.env.dir.join("elsewhere");
    write(&elsewhere.join("agent-9.jsonl"), &lines(&[SONNET]));
    write(&fx.store.join("s-l.jsonl"), &lines(&[OPUS]));
    fs::create_dir_all(fx.store.join("s-l")).unwrap();
    symlink(&elsewhere, fx.store.join("s-l/subagents")).unwrap();
    write(&fx.store.join("s-m.jsonl"), &lines(&[OPUS]));
    symlink(&elsewhere, fx.store.join("s-m")).unwrap();
    let all = fx.keep();
    assert_eq!(held(&fx, &all, "s-l"), ["claude-code/s-l.jsonl"]);
    assert_eq!(held(&fx, &all, "s-m"), ["claude-code/s-m.jsonl"]);
    let special = |p: &str| vec![(p.to_string(), "special-file".to_string())];
    assert_eq!(omitted(&all, "s-l"), special("claude-code/s-l/subagents"));
    assert_eq!(omitted(&all, "s-m"), special("claude-code/s-m"));
    let models: Vec<Value> = fx.models().iter().map(|r| r["model"].clone()).collect();
    assert_eq!(models, [Value::from(OPUS)]);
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
