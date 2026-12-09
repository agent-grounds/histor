//! Invocation records rhei writes once, under a name it never reuses, and
//! never moves or removes: the first bytes a reached capture of a root holds
//! at a record's path are the record. A later capture of the root that holds
//! other bytes there, no longer holds the path, or holds the record's
//! invocation at another path rewrote it. The rewrite is a gap, and the
//! root's model rows stay those held before it. §FS-sources.1 §FS-trace.6
//! §DF-held-record-is-not-rewritten §DF-held-record-is-not-moved

use std::collections::BTreeMap;

use serde_json::Value;

use super::{evidence, gap, node_kind, top_level, Loaded, Walk};
use crate::model::ids::ObjectId;
use crate::model::trees::Entry;
use crate::sources::capture::top;
use crate::sources::rhei::{id_of, is_invocation};

/// What the reached captures of one root held first: each invocation record
/// path with its object and the record that first held it, and each
/// invocation id with the path and record that first held it.
#[derive(Default)]
struct Records {
    paths: BTreeMap<Vec<u8>, (ObjectId, String)>,
    ids: BTreeMap<String, (Vec<u8>, String)>,
}

/// The records each root's captures held first, and the first reached
/// record, in chain order, that rewrote one of each root's.
#[derive(Default)]
pub struct Held {
    roots: BTreeMap<String, Records>,
    rewrote: BTreeMap<String, usize>,
}

/// The `invocation_id` a held invocation record names, when histor can read
/// its bytes.
fn invocation(w: &Walk<'_>, o: &ObjectId) -> Option<String> {
    let bytes = w.store?.object(o).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    id_of(&v["invocation_id"]).map(String::from)
}

impl Held {
    /// Reads the invocation records of each root the reached record `l` at
    /// chain position `i` captures, among `entries`, and returns a
    /// `record_rewritten` gap for each that holds other bytes than the record
    /// that first held its path, each path an older capture held that it no
    /// longer holds, and each path it holds first that names an invocation an
    /// older capture held at another path. §DF-held-record-is-not-rewritten
    /// §DF-held-record-is-not-moved
    pub fn read(
        &mut self,
        i: usize,
        w: &Walk<'_>,
        l: &Loaded<'_>,
        entries: &[&Entry],
    ) -> Vec<Value> {
        // A capture of a root holds its whole tree, so a path it lacks is gone.
        let mut now: BTreeMap<String, BTreeMap<Vec<u8>, &ObjectId>> = BTreeMap::new();
        for e in entries {
            let Some(root) = top_level(&e.path).filter(|r| node_kind(r) == Some("root")) else {
                continue;
            };
            let rel = &e.path[(top(&root).len() + 1).min(e.path.len())..];
            let records = now.entry(root).or_default();
            if let (true, Some(o)) = (is_invocation(rel), &e.object) {
                records.insert(rel.to_vec(), o);
            }
        }
        let mut gaps = Vec::new();
        let name = |rel: &[u8]| String::from_utf8_lossy(rel).into_owned();
        for (root, records) in now {
            let held = self.roots.entry(root.clone()).or_default();
            let mut found: Vec<(String, Option<&ObjectId>)> = Vec::new();
            for (rel, (_, by)) in &held.paths {
                if !records.contains_key(rel) {
                    let detail = format!(
                        "{} is no longer held, though record {by} held it",
                        name(rel)
                    );
                    found.push((detail, None));
                }
            }
            for (rel, o) in records {
                if let Some((first, by)) = held.paths.get(&rel) {
                    if first != o {
                        let detail = format!(
                            "{} holds other bytes than record {by} first held there",
                            name(&rel)
                        );
                        found.push((detail, Some(o)));
                    }
                    continue;
                }
                let id = invocation(w, o);
                let again = id.as_ref().and_then(|id| Some((id, held.ids.get(id)?)));
                if let Some((id, (at, by))) = again {
                    let detail = format!(
                        "{} names invocation {id}, which record {by} first held at {}",
                        name(&rel),
                        name(at)
                    );
                    found.push((detail, Some(o)));
                }
                if let Some(id) = id {
                    let first = (rel.clone(), l.id.to_string());
                    held.ids.entry(id).or_insert(first);
                }
                held.paths.insert(rel, (o.clone(), l.id.to_string()));
            }
            if !found.is_empty() {
                self.rewrote.entry(root.clone()).or_insert(i);
            }
            for (detail, o) in found {
                let ev = evidence(Some(l.id), o, Value::Null);
                gaps.push(gap(&root, "record_rewritten", &detail, ev));
            }
        }
        gaps
    }

    /// Whether the capture at chain position `i` rewrote, or came after one
    /// that rewrote, a record of `root`: its model rows are not the root's.
    pub fn after_rewrite(&self, root: &str, i: usize) -> bool {
        self.rewrote.get(root).is_some_and(|at| i >= *at)
    }
}
