//! A reply appended to a held Claude Code session while a keep runs: its
//! model is read from the bytes the keep stages, so the block names it
//! exactly when the reply is held. §FS-sources.8 item 1 §DF-served-models
#![cfg(feature = "failpoints")]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::process::Stdio;

use crate::replica_wire::{paused, resume};
use crate::served::{lines, setup, write, OPUS, SONNET};

const POINT: &str = "keep.before_stage";

/// §FS-sources.8 item 1 §DF-served-models: a fallback reply appended after
/// the keep's walk found the transcript and before it staged the bytes is
/// held, and its model is named in the block that keep's record answers.
#[test]
fn a_reply_appended_while_a_keep_runs_is_named_once_held() {
    let Some(fx) = setup("served-race", &[("s-r", OPUS)]) else {
        return;
    };
    let transcript = fx.store.join("s-r.jsonl");
    write(&transcript, &lines(&[OPUS]));
    let root = fx.root.to_str().unwrap();
    let r = fx
        .env
        .histor(&["keep", "--scope", "demo", root, "--work", &fx.work]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let dir = fx.env.dir.join("pause");
    fs::create_dir_all(&dir).unwrap();
    let mut cmd = fx.env.command(&["keep", "--scope", "demo", "--all"]);
    cmd.env("HISTOR_FAILPOINT", format!("{POINT}=pause"))
        .env("HISTOR_FAILPOINT_PAUSE", &dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    paused(&dir, POINT);
    let mut t = OpenOptions::new().append(true).open(&transcript).unwrap();
    t.write_all(lines(&[SONNET]).as_bytes()).unwrap();
    drop(t);
    resume(&dir, POINT);
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let r = fx
        .env
        .histor(&["trace", "--scope", "demo", &fx.work, "--format", "pr"]);
    let want =
        format!("Histor-Model: implement {SONNET} claude-code 1 transcript requested {OPUS}\n");
    assert!(r.out().contains(&want), "{}", r.out());
}
