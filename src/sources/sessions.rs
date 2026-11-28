//! Accounting-named session blobs: phase 1 holds whole, authorized session
//! files that an enrolled root's accounting names, and nothing else.
//! §FS-sources.3 §FS-privacy.2 §AR-sources

use std::fs;
use std::os::unix::ffi::OsStrExt;

use serde_json::json;

use super::capture::{coverage, evidence, relation, File, Hold, Part};
use super::rhei::{Root, Session};
use crate::model::ids::ObjectId;
use crate::model::trees::Mode;
use crate::store::Error;

/// The part holding one named session's transcript, or why it cannot be
/// held: `None` when its accounting gives no locator (a coverage gap, not a
/// refusal), `Err` when the named bytes are missing. §FS-sources.3
pub fn part(root: &Root, s: &Session) -> Result<Option<Part>, Error> {
    let Some(path) = &s.store_path else {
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
    let object = ObjectId::from_hex(&s.invocation_sha);
    p.relations.push(relation(
        &target,
        "part-of",
        &root.selector(),
        "recorded",
        evidence(object.as_ref(), Some(&s.invocation)),
    ));
    Ok(Some(p))
}
