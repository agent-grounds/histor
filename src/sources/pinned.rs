//! The files of a live rhei root that its record's rows are read from: one
//! of them gone when it is staged refuses the call rather than leaving the
//! record, so no row is stated from bytes the record does not hold; any other
//! file gone by then is omitted as `vanished`. §FS-workspace.3
//! §DF-vanished-root-file-is-omitted

use std::collections::BTreeSet;

use serde_json::Value;

use super::capture::File;
use super::panta;
use super::rhei::{id_of, is_invocation};

const STARTS: &[u8] = b"runtime/evidence/runs/";
const OBJECTS: &[u8] = b"runtime/evidence/objects/sha256/";

/// Whether `n` names a stored object: 64 lowercase hex digits, never one of
/// the temporary names rhei writes an object under before it renames it.
fn object_name(n: &[u8]) -> bool {
    n.len() == 64 && n.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_start(p: &[u8]) -> bool {
    p.starts_with(STARTS) && p.ends_with(b".start.json")
}

/// Whether rows can be read from the root file at `path`: a plan at the
/// root's top, an invocation record, and a start record, a stored evidence
/// object or a spawn record, the root's own or a member's under `.panta/`.
fn rows_read_from(path: &[u8]) -> bool {
    let (at, p) = panta::split(path);
    let top = |n: &[u8]| !n.contains(&b'/');
    (at.is_empty() && top(p) && p.ends_with(b".rhei.md"))
        || (at.is_empty() && is_invocation(p))
        || is_start(p)
        || p.strip_prefix(OBJECTS).is_some_and(object_name)
        || p.strip_prefix(b"runtime/spawns/")
            .is_some_and(|n| top(n) && n.ends_with(b".json"))
}

fn invocation_id(f: &File) -> Option<String> {
    let v: Value = serde_json::from_slice(&f.body.read().ok()?).ok()?;
    id_of(&v["invocation_id"]).map(str::to_owned)
}

/// The paths of `files` the record's rows are read from. A start record is
/// one only when an invocation record among `files` names its invocation:
/// rhei deletes the start record of a spawn that never started, which no
/// invocation record names and no row is read from.
/// §FS-workspace.3 §DF-vanished-root-file-is-omitted
pub fn pinned(files: &[File]) -> BTreeSet<Vec<u8>> {
    let invoked: BTreeSet<String> = files
        .iter()
        .filter(|f| is_invocation(&f.path))
        .filter_map(invocation_id)
        .collect();
    files
        .iter()
        .filter(|f| rows_read_from(&f.path))
        .filter(|f| {
            !is_start(panta::split(&f.path).1)
                || invocation_id(f).is_some_and(|i| invoked.contains(&i))
        })
        .map(|f| f.path.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::trees::Mode;
    use crate::sources::capture::Body;

    fn file(path: &[u8], v: Value) -> File {
        File {
            path: path.to_vec(),
            kind: "file",
            mode: Mode::File,
            body: Body::Bytes(v.to_string().into_bytes()),
        }
    }

    #[test]
    fn rows_are_read_from_records_plans_and_stored_objects_only() {
        let object = format!("runtime/evidence/objects/sha256/{}", "ab".repeat(32));
        for p in [
            &b"index.rhei.md"[..],
            b"runtime/accounting/invocations/i1.json",
            b"runtime/evidence/runs/r1/k.start.json",
            b".panta/runtime/evidence/runs/r1/k.start.json",
            object.as_bytes(),
            format!(".panta/{object}").as_bytes(),
            b"runtime/spawns/task-t.json",
            b".panta/runtime/spawns/task-t.json",
        ] {
            assert!(rows_read_from(p), "{}", String::from_utf8_lossy(p));
        }
        let temporary = format!(
            "runtime/evidence/objects/sha256/.{}.0f8c2b1e-9d3a-4c5e-8f7b-1a2b3c4d5e6f.tmp",
            "ab".repeat(32)
        );
        for p in [
            &b"tasks/a.rhei.md"[..],
            b"runtime/accounting/invocations/i1.json.tmp",
            b"runtime/evidence/runs/r1/k.end.json",
            temporary.as_bytes(),
            b"runtime/evidence/objects/sha256/ab",
            format!("{object}0").as_bytes(),
            b"runtime/spawns/.tmpAb12",
            b"runtime/logs/task.log",
        ] {
            assert!(!rows_read_from(p), "{}", String::from_utf8_lossy(p));
        }
    }

    #[test]
    fn a_start_record_is_pinned_only_when_an_invocation_record_names_it() {
        let files = vec![
            file(
                b"runtime/accounting/invocations/i1.json",
                serde_json::json!({"invocation_id": "t::s::move-0::attempt-1"}),
            ),
            file(
                b"runtime/evidence/runs/r1/a.start.json",
                serde_json::json!({"invocation_id": "t::s::move-0::attempt-1"}),
            ),
            file(
                b".panta/runtime/evidence/runs/r1/b.start.json",
                serde_json::json!({"invocation_id": "t::s::move-1::attempt-1"}),
            ),
            file(b"runtime/logs/task.log", Value::Null),
        ];
        let want: BTreeSet<Vec<u8>> = [
            b"runtime/accounting/invocations/i1.json".to_vec(),
            b"runtime/evidence/runs/r1/a.start.json".to_vec(),
        ]
        .into();
        assert_eq!(pinned(&files), want);
    }
}
