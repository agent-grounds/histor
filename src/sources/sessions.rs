//! Accounting-named session blobs: phase 1 holds whole, authorized session
//! files that an enrolled root's accounting names, and nothing else.
//! §FS-sources.3 §FS-privacy.2 §AR-sources

use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use serde_json::json;

use super::capture::{coverage, evidence, relation, File, Hold, Part};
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

/// The part holding one named session's transcript, or why it cannot be
/// held: `None` when nothing locates it (an unheld item under `--all`,
/// §FS-keep.7 item 4), `Err` when the located bytes are missing.
/// §FS-sources.3
pub fn part(d: &Declarations, root: &Root, s: &Session) -> Result<Option<Part>, Error> {
    let Some(path) = &locate(d, s) else {
        return Ok(None);
    };
    let target = s.selector(&root.origin);
    let bytes = fs::read(path).map_err(|e| {
        Error::new(
            "bytes_missing",
            format!(
                "{target}: its transcript {} cannot be read: {e}",
                path.display()
            ),
        )
    })?;
    // Under the harness, the second path component restore places it by.
    // §FS-keep.9 item 3 §FS-restore.2
    let mut name = format!("{}/", s.harness).into_bytes();
    name.extend(
        path.file_name()
            .map_or(&b"transcript"[..], |n| n.as_bytes()),
    );
    let mut p = Part::new(target.clone(), Hold::Held);
    p.files.push(File {
        path: name,
        kind: "transcript",
        mode: Mode::File,
        bytes,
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
