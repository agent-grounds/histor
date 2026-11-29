//! Accounting-named session blobs: phase 1 holds whole, authorized session
//! files that an enrolled root's accounting names, and nothing else.
//! §FS-sources.3 §FS-privacy.2 §AR-sources

use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::capture::{coverage, evidence, relation, Body, File, Hold, Part};
use super::rhei::{self, Root, Session};
use super::scope::Declarations;
use crate::model::ids::ObjectId;
use crate::model::trees::Mode;
use crate::store::Error;

/// Where a session's transcript is: the path its accounting names, else
/// the first file a locator of its harness finds by its native id.
/// §FS-sources.3 §FS-scope-file.3 item 4 §DF-sessions-located-by-id
pub fn locate(d: &Declarations, s: &Session) -> Option<PathBuf> {
    if let Some(path) = &s.store_path {
        return Some(path.clone());
    }
    let id = &s.native_id;
    if id.is_empty() || id.starts_with('.') || id.contains(['/', '*', '?', '{', '}']) {
        return None;
    }
    d.locators(&s.harness).iter().find_map(|l| {
        rhei::expand_files(&l.replace("{id}", id))
            .into_iter()
            .next()
    })
}

/// A session the scope names, with the index of the root whose record names it.
pub struct Named {
    pub root: usize,
    pub session: Session,
}

/// Every session the accounting of these roots names, once each, from the
/// first naming record that carries its transcript path, else the first:
/// roots in the order given, records in byte order. §FS-sources.3
/// §DF-session-named-once
pub fn named(roots: &[Root]) -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    for (i, r) in roots.iter().enumerate() {
        for s in rhei::accounting_sessions(&r.path) {
            let kept = out.iter_mut().find(|k| {
                roots[k.root].origin == r.origin
                    && k.session.harness == s.harness
                    && k.session.native_id == s.native_id
            });
            match kept {
                None => out.push(Named {
                    root: i,
                    session: s,
                }),
                Some(k) if k.session.store_path.is_none() && s.store_path.is_some() => {
                    *k = Named {
                        root: i,
                        session: s,
                    };
                }
                Some(_) => {}
            }
        }
    }
    out
}

/// Why a transcript that names a secrets file is not taken.
pub const SECRET: &str = "its transcript is a secrets file";

/// Whether the transcript at `path` is a secrets file by its whole name, as
/// named or as its symlinks resolve: histor never takes one, whatever path
/// leads to it. §FS-privacy.3 §DF-secret-transcript-is-not-taken
fn is_secret(path: &Path) -> bool {
    let named = path.file_name().map(|n| n.to_os_string());
    let resolved = fs::canonicalize(path)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_os_string()));
    [named, resolved]
        .iter()
        .flatten()
        .any(|n| rhei::is_secret(n.as_bytes()))
}

/// The transcript's name in the record: under the harness, the second path
/// component restore places it by. §FS-keep.9 item 3 §FS-restore.2
fn record_name(s: &Session, path: &Path) -> Vec<u8> {
    let mut name = format!("{}/", s.harness).into_bytes();
    name.extend(
        path.file_name()
            .map_or(&b"transcript"[..], |n| n.as_bytes()),
    );
    name
}

/// The part holding one named session's transcript, or why it cannot be
/// held: `None` when nothing locates it (an unheld item under `--all`,
/// §FS-keep.7 item 4), an `unheld` part with a `secret` omission when the
/// transcript is a secrets file, `Err` when the located bytes are missing.
/// §FS-sources.3 §DF-secret-transcript-is-not-taken
pub fn part(d: &Declarations, root: &Root, s: &Session) -> Result<Option<Part>, Error> {
    let Some(path) = &locate(d, s) else {
        return Ok(None);
    };
    if is_secret(path) {
        let mut p = unheld(root, s, SECRET);
        p.omitted.push((record_name(s, path), "secret".into()));
        return Ok(Some(p));
    }
    let target = s.selector(&root.origin);
    // The transcript is read once, under the lock, as it is staged; here only
    // its readability is checked. §FS-append.1 step 4
    fs::File::open(path).map_err(|e| {
        Error::new(
            "bytes_missing",
            format!(
                "{target}: its transcript {} cannot be read: {e}",
                path.display()
            ),
        )
    })?;
    let mut p = Part::new(target.clone(), Hold::Held);
    p.files.push(File {
        path: record_name(s, path),
        kind: "transcript",
        mode: Mode::File,
        body: Body::Path(path.clone()),
    });
    p.inventory = json!({"harness": s.harness, "native_id": s.native_id});
    p.details.insert("kind".into(), json!("session"));
    p.details.insert("harness".into(), json!(s.harness));
    p.details.insert("native_id".into(), json!(s.native_id));
    p.details
        .insert("path".into(), json!(path.to_string_lossy()));
    p.coverage
        .push(coverage(&target, "accounting-transcripts", "present", ""));
    part_of(&mut p, root, s);
    Ok(Some(p))
}

/// What a session's accounting cannot locate: an `unheld` part, `part-of`
/// its root, with an `accounting-transcripts` gap. §FS-keep.7 item 4
pub fn unheld(root: &Root, s: &Session, detail: &str) -> Part {
    let target = s.selector(&root.origin);
    let mut p = Part::new(target.clone(), Hold::Unheld);
    p.inventory = json!({"harness": s.harness, "native_id": s.native_id, "unheld": detail});
    p.details.insert("kind".into(), json!("session"));
    p.details.insert("harness".into(), json!(s.harness));
    p.details.insert("native_id".into(), json!(s.native_id));
    p.details.insert("unheld".into(), json!(detail));
    p.coverage
        .push(coverage(&target, "accounting-transcripts", "gap", detail));
    part_of(&mut p, root, s);
    p
}

/// The session is `part-of` the root whose accounting names it, and of the
/// run that accounting names. §DF-runs-from-accounting
fn part_of(p: &mut Part, root: &Root, s: &Session) {
    let object = ObjectId::from_hex(&s.invocation_sha);
    let to = std::iter::once(root.selector()).chain(s.run.iter().map(|r| root.run_selector(r)));
    for to in to {
        p.relations.push(relation(
            &p.target,
            "part-of",
            &to,
            "recorded",
            evidence(object.as_ref(), Some(&s.invocation)),
        ));
    }
}
