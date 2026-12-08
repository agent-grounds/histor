//! The session's view of one scope's epoch vault, which admission checks a
//! unit against: built once from `HEAD`, extended by each committed unit,
//! and rechecked under the lock. §FS-replica.6 item 7 §AR-store item 4

use std::collections::{BTreeSet, HashMap};

use super::admit::Encoded;
use super::chain::{read_head, walk};
use super::kinds::Intents;
use super::records::{Kind, Record};
use super::vault::Vault;
use super::Error;
use crate::model::ids::{ObjectId, RecordId, ScopeId};

/// The most object ids the view keeps for the trees closure has read,
/// counting each tree as one more; past it, a tree is read again by the
/// next unit that names it.
const TREE_IDS: usize = 1 << 18;

/// What the owner pinned for a scope at enrollment, and the session's
/// limits. §FS-replica.2 item 4 §FS-replica.6 item 1
#[derive(Clone, Debug)]
pub struct Pins {
    /// The full scope id.
    pub scope: ScopeId,
    /// The policy object ids admission accepts.
    pub policies: BTreeSet<ObjectId>,
    /// The session's largest record: the smaller of the enrolled and the
    /// hello's.
    pub max_record_bytes: u64,
    /// The largest object, which also caps a tree read for closure.
    pub max_object_bytes: u64,
}

/// The session's view of one scope's epoch vault: the record at each `seq`,
/// the effective erasures and the head. It is built once from `HEAD`,
/// extended by each committed unit and rechecked under the lock; the
/// memoized `Store::erasures` is never used within a session.
/// §FS-replica.6 item 7
#[derive(Clone, Debug)]
pub struct SessionView {
    pins: Pins,
    /// The record id at each `seq`, genesis first.
    ids: Vec<RecordId>,
    head_record: Record,
    /// Every `erase-intent` target up to the head.
    targets: BTreeSet<ObjectId>,
    intents: Intents,
    /// The epoch's carried set, which its authenticated control names:
    /// withheld like an erasure target. Empty until the epoch's control
    /// fills it. §FS-replica.11 item 2
    pub carried: BTreeSet<ObjectId>,
    /// The epoch's rejected suffix, from the same control.
    /// §FS-replica.11 item 2
    pub rejected: BTreeSet<RecordId>,
    /// The object ids of each tree closure has read, by tree id, and how
    /// many ids they hold: a tree's entries are a fact of its id.
    trees: (HashMap<ObjectId, BTreeSet<ObjectId>>, usize),
}

impl SessionView {
    /// Builds the view from `HEAD`, walking the chain once. A record of
    /// another scope than the pin is `identity_conflict`.
    /// §FS-replica.6 item 7
    pub fn build(vault: &Vault, pins: Pins) -> Result<SessionView, Error> {
        let head = read_head(vault)?;
        let mut ids = Vec::new();
        let mut erasures = Vec::new();
        let mut head_record = None;
        for item in walk(vault, &head) {
            let (id, r) = item?;
            if r.scope != pins.scope {
                let d = format!(
                    "{id} is of scope {}, not the pinned {}",
                    r.scope, pins.scope
                );
                return Err(Error::new("identity_conflict", d));
            }
            if r.erasure.is_some() {
                erasures.push((id.clone(), r.clone()));
            }
            ids.push(id);
            head_record.get_or_insert(r);
        }
        ids.reverse();
        let mut view = SessionView {
            pins,
            ids,
            head_record: head_record.expect("a walk yields HEAD's record or fails"),
            targets: BTreeSet::new(),
            intents: Intents::default(),
            carried: BTreeSet::new(),
            rejected: BTreeSet::new(),
            trees: Default::default(),
        };
        for (id, r) in erasures.iter().rev() {
            view.take(id, r)
                .map_err(|d| Error::new("record_invalid", format!("{id}: {d}")))?;
        }
        Ok(view)
    }

    /// The view of an epoch whose vault does not exist yet: its genesis
    /// alone, derived from the pinned id, which the first unit's commit
    /// creates. §FS-replica.6 item 7 §FS-records.3
    pub fn genesis(pins: Pins) -> SessionView {
        let record = Record::genesis(pins.scope.clone());
        let (id, _) = record.encode();
        SessionView {
            pins,
            ids: vec![id],
            head_record: record,
            targets: BTreeSet::new(),
            intents: Intents::default(),
            carried: BTreeSet::new(),
            rejected: BTreeSet::new(),
            trees: Default::default(),
        }
    }

    /// Takes in a record's erasure, oldest first.
    fn take(&mut self, id: &RecordId, r: &Record) -> Result<(), &'static str> {
        if let (Kind::EraseIntent, Some(h)) = (r.kind, &r.erasure) {
            self.targets.extend(h.targets.iter().cloned());
        }
        self.intents.link(id, r, true)
    }

    /// Rechecks the view under the lock: when `HEAD` has moved since it was
    /// built, it is built again from the new `HEAD`, keeping the epoch's
    /// carried set, its rejected suffix and the trees read.
    /// §FS-replica.6 item 6 step 3
    pub(super) fn recheck(&mut self, vault: &Vault) -> Result<(), Error> {
        if &read_head(vault)? != self.head() {
            let fresh = SessionView::build(vault, self.pins.clone())?;
            *self = SessionView {
                carried: std::mem::take(&mut self.carried),
                rejected: std::mem::take(&mut self.rejected),
                trees: std::mem::take(&mut self.trees),
                ..fresh
            };
        }
        Ok(())
    }

    /// Extends the view by a committed unit's records, oldest first; their
    /// checks have passed. §FS-replica.6 item 7
    pub(super) fn extend(&mut self, unit: &[Encoded]) {
        for e in unit {
            let _ = self.take(&e.id, &e.record);
            self.ids.push(e.id.clone());
            self.head_record = e.record.clone();
        }
    }

    pub fn pins(&self) -> &Pins {
        &self.pins
    }

    /// The `erase-intent`s up to the head, for an `erase-complete`'s link.
    pub(super) fn intents(&self) -> &Intents {
        &self.intents
    }

    pub fn head(&self) -> &RecordId {
        self.ids.last().expect("a chain holds its genesis")
    }

    pub fn head_record(&self) -> &Record {
        &self.head_record
    }

    /// The record of the chain at `seq`.
    pub fn at(&self, seq: u64) -> Option<&RecordId> {
        usize::try_from(seq).ok().and_then(|s| self.ids.get(s))
    }

    /// The object ids `tree` lists, when closure read it this session and
    /// the view kept it. §FS-replica.6 item 6 step 5
    pub(super) fn tree(&self, tree: &ObjectId) -> Option<&BTreeSet<ObjectId>> {
        self.trees.0.get(tree)
    }

    /// Keeps the object ids a tree lists, within [`TREE_IDS`], so the
    /// session reads and parses it once.
    pub(super) fn keep_tree(&mut self, tree: ObjectId, objects: BTreeSet<ObjectId>) {
        let (map, ids) = &mut self.trees;
        let cost = objects.len() + 1;
        if *ids + cost <= TREE_IDS && !map.contains_key(&tree) {
            *ids += cost;
            map.insert(tree, objects);
        }
    }

    /// Whether the view withholds an object: an effective erasure target or
    /// a carried id. §FS-replica.6 item 3
    pub fn withheld(&self, id: &ObjectId) -> bool {
        self.targets.contains(id) || self.carried.contains(id)
    }
}
