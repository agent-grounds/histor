//! A reply appended to a held Claude Code session while a keep runs: its
//! model is read from the bytes the keep stages, so the block names it
//! exactly when the reply is held. §FS-sources.8 item 1 §DF-served-models

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use crate::served::{lines, setup, write, OPUS, SONNET};
use crate::vanished::around;

/// §FS-sources.8 item 1 §DF-served-models: a fallback reply appended after
/// the keep's walk found the transcript and before it staged the bytes is
/// held, and its model is named in the block that keep's record answers.
/// The keep waits on the vault's lock between the two.
#[test]
fn a_reply_appended_while_a_keep_runs_is_named_once_held() {
    if !Path::new("/proc/locks").is_file() {
        return;
    }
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
    let vault = fx.env.vault("demo");
    let args = ["keep", "--scope", "demo", "--all"];
    let r = around(&fx.env, &vault, &args, || {
        let mut t = OpenOptions::new().append(true).open(&transcript).unwrap();
        t.write_all(lines(&[SONNET]).as_bytes()).unwrap();
    });
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let r = fx
        .env
        .histor(&["trace", "--scope", "demo", &fx.work, "--format", "pr"]);
    let want =
        format!("Histor-Model: implement {SONNET} claude-code 1 transcript requested {OPUS}\n");
    assert!(r.out().contains(&want), "{}", r.out());
}
