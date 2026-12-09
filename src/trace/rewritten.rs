//! Invocation records rhei writes once: the first bytes a reached capture of
//! a root holds at a record's path are the record, and a later capture that
//! holds other bytes there rewrote it. The rewrite is a gap, and the root's
//! model rows stay those held before it. §FS-sources.1 §FS-trace.6
//! §DF-held-record-is-not-rewritten

use std::collections::BTreeMap;

use serde_json::Value;

use super::{evidence, gap, node_kind, top_level, Loaded};
use crate::model::ids::ObjectId;
use crate::model::trees::Entry;
use crate::sources::capture::top;
use crate::sources::rhei::is_invocation;

/// The records each invocation record path was first held by, and the first
/// reached record, in chain order, that rewrote one of each root's.
#[derive(Default)]
pub struct Held {
    first: BTreeMap<Vec<u8>, (ObjectId, String)>,
    rewrote: BTreeMap<String, usize>,
}

impl Held {
    /// Reads the invocation records of root captures among `entries`, those
    /// of the reached record `l` at chain position `i`, and returns a
    /// `record_rewritten` gap for each that holds other bytes than the record
    /// that first held its path. §DF-held-record-is-not-rewritten
    pub fn read(&mut self, i: usize, l: &Loaded<'_>, entries: &[&Entry]) -> Vec<Value> {
        let mut gaps = Vec::new();
        for e in entries {
            let (Some(root), Some(o)) = (top_level(&e.path), &e.object) else {
                continue;
            };
            let rel = &e.path[(top(&root).len() + 1).min(e.path.len())..];
            if node_kind(&root) != Some("root") || !is_invocation(rel) {
                continue;
            }
            let (held, by) = self
                .first
                .entry(e.path.clone())
                .or_insert_with(|| (o.clone(), l.id.to_string()));
            if held == o {
                continue;
            }
            self.rewrote.entry(root.clone()).or_insert(i);
            let detail = format!(
                "{} holds other bytes than record {by} first held there",
                String::from_utf8_lossy(rel)
            );
            let ev = evidence(Some(l.id), Some(o), Value::Null);
            gaps.push(gap(&root, "record_rewritten", &detail, ev));
        }
        gaps
    }

    /// Whether the capture at chain position `i` rewrote, or came after one
    /// that rewrote, a record of `root`: its model rows are not the root's.
    pub fn after_rewrite(&self, root: &str, i: usize) -> bool {
        self.rewrote.get(root).is_some_and(|at| i >= *at)
    }
}
