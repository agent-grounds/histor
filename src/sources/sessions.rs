//! Accounting-named session blobs: phase 1 holds whole, authorized sessions,
//! each its transcript and the directory beside it, that an enrolled root's
//! accounting names, and nothing else.
//! §FS-sources.3 §FS-privacy.2 §AR-sources §DF-whole-session

use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::capture::{coverage, evidence, relation, Body, File, Hold, Part};
use super::rhei::{self, Root, Session};
use super::scope::Declarations;
use crate::model::ids::ObjectId;
use crate::model::trees::Mode;
use crate::store::Error;

/// Where a session's transcript is: the absolute path its accounting names, else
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

/// Why a transcript that is not a regular file is not taken.
pub const SPECIAL: &str = "its transcript is not a regular file";

/// Whether the transcript at `path`, as its symlinks resolve, stands but is
/// not a regular file (a directory, a FIFO, a socket, a device): histor never
/// opens one, so a FIFO cannot block it and `/dev/null` is not held as an
/// empty transcript. A path that does not stand is left to `readable`.
/// §FS-sources.3 §DF-special-transcript-is-not-opened
fn is_special(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| !m.is_file())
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

/// The session's directory beside its transcript, named by the transcript's
/// file name without its extension, with that name, when one stands there as
/// a directory; a link there is not followed. §FS-sources.3 §DF-whole-session
fn session_dir(path: &Path) -> Option<(PathBuf, std::ffi::OsString)> {
    path.extension()?; // without one, the stem is the transcript itself
    let stem = path.file_stem()?;
    let dir = path.with_file_name(stem);
    let is_dir = fs::symlink_metadata(&dir).ok()?.is_dir();
    is_dir.then(|| (dir, stem.to_os_string()))
}

/// Holds every regular file of a session directory's tree as a transcript
/// entry under `rel`, in byte order; a secrets file is a `secret` omission,
/// anything else neither a file nor a directory a `special-file` omission,
/// never followed. §FS-sources.3 §FS-privacy.3 §DF-whole-session
fn walk(dir: &Path, rel: &[u8], p: &mut Part) -> Result<(), Error> {
    for e in rhei::sorted_dir(dir) {
        let mut r = rel.to_vec();
        r.push(b'/');
        r.extend_from_slice(e.file_name().as_bytes());
        let ft = e.file_type().map_err(|e| Error::io("file type", e))?;
        if rhei::is_secret(e.file_name().as_bytes()) {
            p.omitted.push((r, "secret".into()));
        } else if ft.is_dir() {
            walk(&e.path(), &r, p)?;
        } else if ft.is_file() {
            readable(&e.path())?;
            p.files.push(File {
                path: r,
                kind: "transcript",
                mode: Mode::File,
                body: Body::Path(e.path()),
            });
        } else {
            p.omitted.push((r, "special-file".into()));
        }
    }
    Ok(())
}

/// Only readability is checked here: the bytes are read once, under the
/// lock, as they are staged. §FS-append.1 step 4
fn readable(path: &Path) -> Result<(), Error> {
    fs::File::open(path).map(drop).map_err(|e| {
        Error::new(
            "bytes_missing",
            format!("its transcript {} cannot be read: {e}", path.display()),
        )
    })
}

/// The part holding one named session whole, its transcript and the
/// directory beside it, or why it cannot be held: `None` when nothing locates
/// it (an unheld item under `--all`, §FS-keep.7 item 4), an `unheld` part with
/// a `secret` omission when the transcript is a secrets file, with a
/// `special-file` omission when it is not a regular file, `Err` when the
/// located bytes are missing.
/// §FS-sources.3 §DF-secret-transcript-is-not-taken §DF-whole-session
/// §DF-special-transcript-is-not-opened
pub fn part(d: &Declarations, root: &Root, s: &Session) -> Result<Option<Part>, Error> {
    let Some(path) = &locate(d, s) else {
        return Ok(None);
    };
    let refused = if is_secret(path) {
        Some((SECRET, "secret"))
    } else if is_special(path) {
        Some((SPECIAL, "special-file"))
    } else {
        None
    };
    if let Some((detail, reason)) = refused {
        let mut p = unheld(root, s, detail);
        p.omitted.push((record_name(s, path), reason.into()));
        return Ok(Some(p));
    }
    let target = s.selector(&root.origin);
    readable(path)?;
    let mut p = Part::new(target.clone(), Hold::Held);
    p.files.push(File {
        path: record_name(s, path),
        kind: "transcript",
        mode: Mode::File,
        body: Body::Path(path.clone()),
    });
    if let Some((dir, name)) = session_dir(path) {
        let mut rel = format!("{}/", s.harness).into_bytes();
        rel.extend_from_slice(name.as_bytes());
        walk(&dir, &rel, &mut p)?;
    }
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
    p.relations.push(part_of_root(root, s));
    if let Some(run) = &s.run {
        let to = root.run_selector(run);
        p.relations
            .push(relation(&p.target, "part-of", &to, "recorded", invoked(s)));
    }
}

/// The session `s` is `part-of` `root`, whose record `s` names it in.
/// §FS-sources.3 §DF-session-part-of-every-naming-root
pub fn part_of_root(root: &Root, s: &Session) -> Value {
    let from = s.selector(&root.origin);
    relation(&from, "part-of", &root.selector(), "recorded", invoked(s))
}

/// The evidence of the invocation record that names `s`.
fn invoked(s: &Session) -> Value {
    evidence(
        ObjectId::from_hex(&s.invocation_sha).as_ref(),
        Some(&s.invocation),
    )
}
