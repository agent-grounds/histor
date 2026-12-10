//! Publishing a checkpoint outward: appended as one canonical line under
//! `append-only`, committed as `histor-witness.json` under `git-backup`, and
//! recorded in `witness/last-published.json`. A failure is reported after
//! custody, never instead of it. §FS-witness.3 §AR-witness

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde_json::Value;

use super::checkpoint::{payload, State};
use crate::git;
use crate::model::ids::RecordId;
use crate::model::trees::parse_decimal;
use crate::store::chain::walk;
use crate::store::{canonical, lock, publish_file, Store};

/// The file a `git-backup` witness repository holds.
pub const GIT_FILE: &str = "histor-witness.json";

fn last_line(text: &str) -> Option<(u64, String)> {
    let line = text.lines().rev().find(|l| !l.is_empty())?;
    let v: Value = serde_json::from_str(line).ok()?;
    Some((
        v["seq"].as_str().and_then(parse_decimal)?,
        v["head"].as_str()?.to_string(),
    ))
}

/// The publishing chain's record id at a `seq` no later than its head's.
type At<'a> = &'a dyn Fn(u64) -> Result<String, String>;

/// An endpoint rejects a decreasing sequence and a conflicting head: its last
/// checkpoint must name the publishing chain's own record at that `seq`, so a
/// forked chain never publishes past another's checkpoint. Returns whether
/// the checkpoint is new. §FS-witness.2 item 3
fn admit(existing: Option<(u64, String)>, seq: u64, head: &str, at: At) -> Result<bool, String> {
    let Some((s, h)) = existing else {
        return Ok(true);
    };
    if s > seq {
        return Err(format!("the witness is at seq {s}, beyond {seq}"));
    }
    let ours = if s == seq { head.to_string() } else { at(s)? };
    if h != ours {
        return Err(format!(
            "the witness holds {h} at seq {s}, which this chain does not"
        ));
    }
    Ok(s < seq)
}

fn append_only(path: &Path, line: &[u8], seq: u64, head: &str, at: At) -> Result<(), String> {
    let existing = fs::read_to_string(path).ok().and_then(|t| last_line(&t));
    if !admit(existing, seq, head, at)? {
        return Ok(());
    }
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(line)
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The checkpoint file committed at the repository's `HEAD`, if any: the
/// working tree's copy may hold one whose commit failed. §FS-witness.3 item 3
fn committed(repo: &Path) -> Result<Option<Vec<u8>>, String> {
    // An unborn `HEAD` has committed nothing yet.
    if git::cli::run(repo, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]).is_err() {
        return Ok(None);
    }
    if git::cli::run(repo, &["ls-tree", "HEAD", "--", GIT_FILE])?.is_empty() {
        return Ok(None);
    }
    git::cli::run(repo, &["cat-file", "blob", &format!("HEAD:{GIT_FILE}")]).map(Some)
}

fn git_backup(repo: &Path, line: &[u8], seq: u64, head: &str, at: At) -> Result<(), String> {
    let file = repo.join(GIT_FILE);
    let existing = committed(repo)?.and_then(|b| last_line(&String::from_utf8_lossy(&b)));
    if !admit(existing, seq, head, at)? {
        return Ok(());
    }
    fs::write(&file, line).map_err(|e| format!("{}: {e}", file.display()))?;
    git::cli::run(repo, &["add", "--", GIT_FILE])?;
    let msg = format!("histor witness {seq}");
    git::cli::run(
        repo,
        &[
            "-c",
            "user.name=histor",
            "-c",
            "user.email=histor@localhost",
            "commit",
            "-q",
            "--no-verify",
            "-m",
            &msg,
            "--",
            GIT_FILE,
        ],
    )?;
    Ok(())
}

/// Publishes the checkpoint of the current `HEAD`. With the witness off the
/// state is `not_configured`. §FS-witness.3
pub fn publish(store: &Store, mode: &str, path: Option<&str>) -> Result<State, String> {
    if mode == "off" {
        return Ok(State {
            state: "not_configured",
            seq: None,
            head: None,
            authenticated: false,
        });
    }
    let path = path.ok_or_else(|| format!("witness mode {mode} needs a path"))?;
    // It stages in `tmp/`, which only the lock's holder may.
    // §FS-append.2 item 1
    let _lock = lock::exclusive(&store.vault).map_err(|e| e.detail)?;
    let head = store.head().map_err(|e| e.detail)?;
    let record = store.record(&head).map_err(|e| e.detail)?;
    let scope = store.scope_id().map_err(|e| e.detail)?;
    let last_file = store
        .vault
        .root()
        .join("witness")
        .join("last-published.json");
    let last = fs::read(&last_file)
        .ok()
        .and_then(|b| canonical::parse(&b).ok());
    let id = |v: &serde_json::Value| v.as_str().and_then(RecordId::parse);
    // The head published before; at that same head, the same checkpoint
    // again, its `previous` included. §FS-witness.1 §FS-witness.3 item 3
    let previous = match last.as_ref().and_then(|v| id(&v["head"])) {
        Some(p) if p == head => last.as_ref().and_then(|v| id(&v["previous"])),
        p => p,
    };
    let v = payload(&scope, record.seq, &head, previous.as_ref());
    let line = canonical::to_bytes(&v)?;
    let h = head.to_string();
    let at = |s: u64| match walk(&store.vault, &head).nth((record.seq - s) as usize) {
        Some(Ok((id, _))) => Ok(id.to_string()),
        Some(Err(e)) => Err(e.detail),
        None => Err(format!("the chain holds no record at seq {s}")),
    };
    match mode {
        "append-only" => append_only(Path::new(path), &line, record.seq, &h, &at)?,
        "git-backup" => git_backup(Path::new(path), &line, record.seq, &h, &at)?,
        other => return Err(format!("unknown witness mode {other}")),
    }
    publish_file(&store.vault, &last_file, &line).map_err(|e| e.detail)?;
    Ok(State {
        state: "published",
        seq: Some(record.seq),
        head: Some(head),
        authenticated: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_refuse_going_back_or_forking() {
        let h = "record:a".to_string();
        let at: At = &|_| Ok("record:a".to_string());
        assert_eq!(admit(None, 1, &h, at), Ok(true));
        assert_eq!(admit(Some((1, h.clone())), 1, &h, at), Ok(false));
        assert!(admit(Some((2, h.clone())), 1, &h, at).is_err());
        assert!(admit(Some((1, "record:b".into())), 1, &h, at).is_err());
        assert_eq!(admit(Some((1, h.clone())), 2, "record:c", at), Ok(true));
        // Another chain's checkpoint at an earlier seq is a conflicting head.
        assert!(admit(Some((1, "record:b".into())), 2, "record:c", at).is_err());
    }
}
