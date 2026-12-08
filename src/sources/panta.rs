//! A Panta member's own records in its project's `runtime/`: rhei writes a
//! directory member's start records, the objects they name and its spawn
//! records into the project, outside the root, so the root's capture holds
//! those of its own tasks under `.panta/`, its id unchanged.
//! §FS-workspace.1 §FS-sources.5 item 3 §DF-member-evidence-from-the-project

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::rhei::{omit_reason, sorted_dir, take, Inventory};

/// The tree prefix a member's project records are held under.
pub const PREFIX: &[u8] = b".panta/";

/// A tree path with the member prefix taken off, and the prefix it had: the
/// root's own paths have none. §FS-workspace.1
pub fn split(path: &[u8]) -> (&'static [u8], &[u8]) {
    match path.strip_prefix(PREFIX) {
        Some(rest) => (PREFIX, rest),
        None => (b"", path),
    }
}

/// The project directory and the rhei id of a directory member: a root
/// holding `index.rhei.md` whose parent holds `index.panta.md`, its id the
/// directory's name. §FS-workspace.1
pub fn member(root: &Path) -> Option<(PathBuf, String)> {
    if !root.join("index.rhei.md").is_file() {
        return None;
    }
    let project = root.parent()?;
    if !project.join("index.panta.md").is_file() {
        return None;
    }
    Some((
        project.to_path_buf(),
        root.file_name()?.to_str()?.to_owned(),
    ))
}

/// Whether task `task` is the rhei `id`'s: its id up to the first `.`, as
/// rhei qualifies a member's tasks. §FS-workspace.1
fn owns(id: &str, task: &Value) -> bool {
    task.as_str()
        .and_then(|t| t.split_once('.'))
        .is_some_and(|(r, _)| r == id)
}

/// The regular `*<suffix>` files directly in `dir`, in byte order.
fn files(dir: &Path, suffix: &[u8]) -> Vec<fs::DirEntry> {
    sorted_dir(dir)
        .into_iter()
        .filter(|e| e.file_name().as_bytes().ends_with(suffix))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .collect()
}

/// The JSON object a record holds, if it is one histor can read.
fn object(path: &Path) -> Option<Value> {
    let v: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    v.is_object().then_some(v)
}

/// The objects a start record names as stored copies: the `sha256` of a
/// `prompt` or `config` stored `original`, the `stored_sha256` of one stored
/// `redacted`; only 64 lowercase hex digits name one. §FS-workspace.1
fn stored(v: &Value) -> impl Iterator<Item = String> + '_ {
    ["prompt", "config"].into_iter().filter_map(|k| {
        let r = &v[k];
        let h = match r["stored"].as_str() {
            Some("original") => r["sha256"].as_str(),
            Some("redacted") => r["stored_sha256"].as_str(),
            _ => None,
        }?;
        let hex = h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        hex.then(|| h.to_owned())
    })
}

/// The directory `rel` under `base` when it and each directory on the way
/// to it is a real one, never a symbolic link. §FS-workspace.1
fn real_dir(base: &Path, rel: &str) -> Option<PathBuf> {
    let mut p = base.to_path_buf();
    for c in rel.split('/') {
        p.push(c);
        if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
            return None;
        }
    }
    Some(p)
}

/// The omission reason of a project directory histor cannot list through.
/// §DF-uncovered-agent-task-is-a-gap
pub const UNLISTED: &str = "unlisted";

/// Whether the project's directory `rel` is there but no real directory
/// histor can list: a symbolic link or another file on the way to it, or one
/// it cannot list. One that is not there is none. §FS-sources.5 item 3
/// §DF-uncovered-agent-task-is-a-gap
fn unlisted(base: &Path, rel: &str) -> bool {
    let mut p = base.to_path_buf();
    for c in rel.split('/') {
        p.push(c);
        match fs::symlink_metadata(&p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
            Ok(m) if m.is_dir() => {}
            _ => return true,
        }
    }
    fs::read_dir(&p).is_err()
}

/// Holds one project file at `.panta/<rel>` as a root's own is taken: one a
/// root would omit at that path, a secrets file among them, is omitted with
/// that reason, one gone since it was listed is omitted as `vanished`, one
/// whose bytes cannot be read is lost alone. §FS-workspace.1 §FS-privacy.3
/// §FS-workspace.3 §DF-vanished-root-file-is-omitted
fn hold(inv: &mut Inventory, path: &Path, rel: &str) {
    let r = [PREFIX, rel.as_bytes()].concat();
    if let Some(reason) = omit_reason(rel.as_bytes(), false) {
        inv.omitted.push((r, reason.into()));
        return;
    }
    if let Ok(m) = fs::metadata(path).and_then(|m| m.modified()) {
        inv.latest = inv.latest.max(Some(m));
    }
    if let Err(e) = take(inv, path, r.clone()) {
        inv.lost.push((r, e));
    }
}

/// Adds a member's own project records to its inventory: the start records
/// of its tasks, the objects they name and the spawn records of its tasks,
/// through no symbolic link, a spawn directory it cannot list omitted as
/// `unlisted`; its own top-level `.panta`, when its walk listed one, is
/// omitted as `reserved`. A root that is no member is left as it is.
/// §FS-workspace.1 §DF-member-evidence-from-the-project
pub fn add(root: &Path, inv: &mut Inventory) {
    let Some((project, id)) = member(root) else {
        return;
    };
    let own = |p: &[u8]| p == b".panta" || p.starts_with(PREFIX);
    let listed = inv.files.iter().any(|f| own(&f.path))
        || inv.omitted.iter().any(|(p, _)| own(p))
        || inv.lost.iter().any(|(p, _)| own(p));
    inv.files.retain(|f| !own(&f.path));
    inv.omitted.retain(|(p, _)| !own(p));
    inv.lost.retain(|(p, _)| !own(p));
    if listed {
        inv.omitted.push((b".panta".to_vec(), "reserved".into()));
    }
    let mut objects = BTreeSet::new();
    let runs = real_dir(&project, "runtime/evidence/runs");
    for run in runs.as_deref().map(sorted_dir).unwrap_or_default() {
        if !run.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let run_id = String::from_utf8_lossy(run.file_name().as_bytes()).into_owned();
        for e in files(&run.path(), b".start.json") {
            let Some(v) = object(&e.path()).filter(|v| owns(&id, &v["task_id"])) else {
                continue;
            };
            objects.extend(stored(&v));
            let name = String::from_utf8_lossy(e.file_name().as_bytes()).into_owned();
            hold(
                inv,
                &e.path(),
                &format!("runtime/evidence/runs/{run_id}/{name}"),
            );
        }
    }
    // One no file holds stays missing: `rhei-prompts` counts it. §FS-sources.5 item 3
    let store = real_dir(&project, "runtime/evidence/objects/sha256");
    for (store, h) in store
        .iter()
        .flat_map(|d| objects.iter().map(move |h| (d, h)))
    {
        if fs::symlink_metadata(store.join(h)).is_ok_and(|m| m.is_file()) {
            let rel = format!("runtime/evidence/objects/sha256/{h}");
            hold(inv, &store.join(h), &rel);
        }
    }
    if unlisted(&project, "runtime/spawns") {
        let r = [PREFIX, b"runtime/spawns"].concat();
        inv.omitted.push((r, UNLISTED.into()));
    }
    let spawns = real_dir(&project, "runtime/spawns");
    for e in spawns.map(|d| files(&d, b".json")).unwrap_or_default() {
        if object(&e.path()).is_some_and(|v| owns(&id, &v["task"])) {
            let name = String::from_utf8_lossy(e.file_name().as_bytes()).into_owned();
            hold(inv, &e.path(), &format!("runtime/spawns/{name}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_task_is_the_members_up_to_its_first_dot() {
        assert!(owns("m-1", &json!("m-1.ticket.review-1")));
        assert!(!owns("m-1", &json!("m-10.ticket")));
        assert!(!owns("m", &json!("m")));
        assert!(!owns("m", &json!(7)));
    }

    #[test]
    fn only_stored_copies_named_by_full_hex_are_objects() {
        let h = "a".repeat(64);
        let v = json!({"prompt": {"sha256": h, "stored": "original"},
                       "config": {"sha256": "b".repeat(64), "stored": "none"}});
        assert_eq!(stored(&v).collect::<Vec<_>>(), std::slice::from_ref(&h));
        let r = json!({"config": {"sha256": "c".repeat(64), "stored": "redacted",
                                  "stored_sha256": h}});
        assert_eq!(stored(&r).collect::<Vec<_>>(), [h]);
        let bad = json!({"prompt": {"sha256": "../../x", "stored": "original"}});
        assert_eq!(stored(&bad).count(), 0);
    }

    #[test]
    fn a_member_path_splits_off_its_prefix() {
        assert_eq!(split(b".panta/runtime/x"), (PREFIX, &b"runtime/x"[..]));
        assert_eq!(split(b"runtime/x"), (&b""[..], &b"runtime/x"[..]));
    }
}
