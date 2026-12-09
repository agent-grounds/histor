//! Whether a session's held capture still answers for it when a keep cannot
//! hold its transcript now. A transcript its harness cleaned up leaves the
//! held capture standing, but only one whose held bytes are the session's: a
//! held transcript that is empty or erased answers for nothing, and one whose
//! files are now ambiguous, or lie where its start record rules them out, is
//! not settled by the bytes held before. §FS-keep.7 item 4
//! §DF-held-session-source-may-vanish §DF-held-transcript-is-judged

use std::collections::BTreeSet;

use super::capture::top;
use super::locate::{self, AMBIGUOUS, EMPTY, FOREIGN, OUTSIDE};
use crate::model::ids::ObjectId;
use crate::model::trees::{Entry, Tree};
use crate::store::Store;

/// The entry a held capture's tree holds a session's transcript as: the
/// `transcript` at `<top>/<harness>/<file name>`, beside which the session's
/// directory is held deeper. §FS-sources.3 §DF-whole-session
pub fn transcript<'a>(tree: &'a Tree, target: &str) -> Option<&'a Entry> {
    let top = top(target);
    tree.entries.iter().find(|e| {
        let rel = e.path.strip_prefix(top.as_bytes());
        let rel = rel.and_then(|r| r.strip_prefix(b"/"));
        e.kind == "transcript" && rel.is_some_and(|r| r.iter().filter(|b| **b == b'/').count() == 1)
    })
}

/// Whether the transcript `held` a session's newest held capture holds
/// still answers for the session of native id `id` that a keep cannot hold
/// now, `why` the reason its part is `unheld`, if it has one. A held
/// transcript that is empty or erased never does; nor does one of a session
/// whose files are now ambiguous or outside what its start record names. One
/// whose file is now empty or another's does only when its held bytes name
/// the session; one no locator finds any more does, as before. A capture
/// whose tree shows no transcript is judged as before.
/// §DF-held-transcript-is-judged
pub fn answers(
    store: &Store,
    erased: &BTreeSet<ObjectId>,
    held: Option<&Entry>,
    why: Option<&str>,
    id: &str,
) -> bool {
    let Some(e) = held else {
        return true;
    };
    let Some(o) = e
        .object
        .as_ref()
        .filter(|o| e.bytes > 0 && !erased.contains(o))
    else {
        return false;
    };
    match why {
        Some(r) if r == AMBIGUOUS || r == OUTSIDE => false,
        Some(r) if r == EMPTY || r == FOREIGN => store
            .open_object(o)
            .is_ok_and(|r| locate::holds(r, id.as_bytes())),
        _ => true,
    }
}
