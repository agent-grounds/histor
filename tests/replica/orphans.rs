//! The leftovers a crash may leave, and nothing else (§FS-replica.14 item
//! 5): in an epoch's vault, its own entries, staged files in `tmp/`,
//! object and record files `HEAD` may not reach; beside it, its ledger
//! files and `.acked`, which follow `HEAD`; under `incoming`, session
//! directories whose lock is free; at the sender, its state files and the
//! temporary file of a rename that did not happen. Each path that is none
//! of these is a stray. §FS-acceptance.7 item 3
#![warn(dead_code, unused_imports)]

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use crate::replica_pair::Pair;

/// A vault's own top-level entries. §FS-vault.1
const VAULT: [&str; 8] = [
    "VAULT_FORMAT",
    "lock",
    "HEAD",
    "objects",
    "records",
    "refs",
    "index",
    "tmp",
];

/// The files a sender keeps in its state directory and in each scope's,
/// and the directories whose every file is its own: a scope's evidence and
/// the private copy of a statement it verifies. §FS-replica.9 item 6
const SENDER: [&str; 9] = [
    "lock",
    "log.jsonl",
    "rotation",
    "faults.json",
    "state.json",
    "observations.json",
    "epoch.json",
    "epoch.json.sig",
    "scopes",
];
const SENDER_DIRS: [&str; 2] = ["evidence", "verify"];

fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `<32 hex>.e<N>`, an epoch's name.
fn epoch_name(s: &str) -> bool {
    s.split_once(".e").is_some_and(|(id, n)| {
        hex(id, 32) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
    })
}

fn entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = (fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    out.sort();
    out
}

/// Every file below `dir`.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (_, p) in entries(dir) {
        match fs::symlink_metadata(&p).map(|m| m.is_dir()) {
            Ok(true) => out.extend(walk(&p)),
            _ => out.push(p),
        }
    }
    out
}

/// A content-addressed file at `objects/sha256/<2>/<62>.zst` or
/// `records/sha256/<2>/<62>.json`.
fn addressed(rel: &Path, ext: &str) -> bool {
    let parts: Vec<String> = rel
        .iter()
        .map(|c| c.to_string_lossy().into_owned())
        .collect();
    match parts.as_slice() {
        [algo, two, file] => {
            let name = file.strip_suffix(ext).unwrap_or_default();
            algo == "sha256" && hex(two, 2) && hex(name, 62)
        }
        _ => false,
    }
}

fn vault(v: &Path, out: &mut Vec<String>) {
    for (name, p) in entries(v) {
        if !VAULT.contains(&name.as_str()) {
            out.push(p.display().to_string());
            continue;
        }
        let ext = match name.as_str() {
            "objects" => ".zst",
            "records" => ".json",
            // Derived, or staging a crash may leave and the next lock reclaims.
            _ => continue,
        };
        for f in walk(&p) {
            if !addressed(f.strip_prefix(&p).unwrap(), ext) {
                out.push(f.display().to_string());
            }
        }
    }
}

/// A side file beside the vaults: an epoch's or the tree's monthly ledger,
/// or an epoch's `.acked`. §FS-replica.3 item 2
fn side_file(name: &str) -> bool {
    let ledger = name.split_once(".ledger.").is_some_and(|(owner, rest)| {
        (owner == "sessions" || epoch_name(owner)) && rest.ends_with(".jsonl")
    });
    ledger || name.strip_suffix(".acked").is_some_and(epoch_name)
}

/// The strays at home: the tree and `incoming`.
fn home(p: &Pair, out: &mut Vec<String>) {
    for (name, path) in entries(&p.home.tree) {
        match (epoch_name(&name), path.is_dir()) {
            (true, true) => vault(&path, out),
            _ if side_file(&name) && path.is_file() => {}
            _ => out.push(path.display().to_string()),
        }
    }
    let incoming = p.home.tree.parent().unwrap().join("incoming");
    for (name, epoch) in entries(&incoming) {
        if !epoch_name(&name) || !epoch.is_dir() {
            out.push(epoch.display().to_string());
            continue;
        }
        for (session, dir) in entries(&epoch) {
            let free = File::open(&dir).is_ok_and(|f| f.try_lock().is_ok());
            if !hex(&session, 32) || !dir.is_dir() || !free {
                out.push(dir.display().to_string());
            }
        }
    }
}

/// The strays at the sender: a name it never writes, but the temporary
/// file of one it does. §FS-replica.14 item 5
fn sender(p: &Pair, out: &mut Vec<String>) {
    let mut todo = vec![p.o.state.clone()];
    while let Some(dir) = todo.pop() {
        for (name, path) in entries(&dir) {
            let parent = dir.file_name().map(|n| n.to_string_lossy().into_owned());
            let scope_dir = parent.as_deref() == Some("scopes") && hex(&name, 32);
            let known = SENDER.contains(&name.trim_end_matches(".tmp"));
            match (path.is_dir(), known || scope_dir) {
                (true, _) if SENDER_DIRS.contains(&name.as_str()) => {}
                (true, true) => todo.push(path),
                (false, true) => {}
                _ => out.push(path.display().to_string()),
            }
        }
    }
}

/// Every path at home and at the sender that is no leftover a crash may
/// leave.
pub fn strays(p: &Pair) -> Vec<String> {
    let mut out = Vec::new();
    home(p, &mut out);
    sender(p, &mut out);
    out
}
