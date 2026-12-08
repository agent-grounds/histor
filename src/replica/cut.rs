//! The cut: one safe read of an origin's `HEAD` and its chain to genesis,
//! with the effective erasures computed afresh from it, never from a cache.
//! `HEAD` is read again before each object and before `commit`; a chain
//! that moved on is extended, and one that left the cut's chain is
//! `origin_rewritten`. §FS-replica.5 item 2 §FS-replica.9 item 5

use std::collections::{BTreeMap, BTreeSet};

use super::origin::{Fault, Origin};
use super::proto::Head;
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::store::records::{Kind, Record};

/// An origin's chain at a cut, indexed by `seq`.
#[derive(Clone, Debug)]
pub struct Chain {
    ids: Vec<RecordId>,
    records: Vec<Record>,
    /// Each object a record names, with the lowest `seq` that names it.
    named: BTreeMap<ObjectId, u64>,
    /// Each erasure target, with the lowest `seq` of an intent naming it.
    erased: BTreeMap<ObjectId, u64>,
    /// Each intent the chain completes, with its `erase-complete`'s `seq`.
    completes: BTreeMap<RecordId, u64>,
}

impl Chain {
    /// Reads the cut and the chain under it. A genesis that is not `scope`
    /// is `identity_conflict`. §FS-replica.5 item 2 §FS-replica.9 item 1
    pub fn read(origin: &Origin, scope: &ScopeId) -> Result<Chain, Fault> {
        let head = origin.head()?;
        let walked = origin.walk(&head, None)?;
        if walked.last().map(|(_, g)| &g.scope) != Some(scope) {
            return Err(Fault::Identity);
        }
        let mut c = Chain {
            ids: Vec::new(),
            records: Vec::new(),
            named: BTreeMap::new(),
            erased: BTreeMap::new(),
            completes: BTreeMap::new(),
        };
        c.push(walked)?;
        Ok(c)
    }

    /// Appends records given newest first, indexing what they name and erase.
    /// Each must sit at the next `seq`, so every index the chain keeps is one
    /// of its records. §FS-replica.5 item 2
    fn push(&mut self, newest_first: Vec<(RecordId, Record)>) -> Result<(), Fault> {
        let next = self.ids.len() as u64;
        let at = newest_first.iter().rev().zip(next..);
        if !at.into_iter().all(|((_, r), seq)| r.seq == seq) {
            return Err(Fault::Unreadable);
        }
        for (id, r) in newest_first.into_iter().rev() {
            for o in &r.objects {
                self.named.entry(o.clone()).or_insert(r.seq);
            }
            match (r.kind, &r.erasure) {
                (Kind::EraseIntent, Some(h)) => {
                    for t in &h.targets {
                        self.erased.entry(t.clone()).or_insert(r.seq);
                    }
                }
                (Kind::EraseComplete, Some(h)) => {
                    if let Some(intent) = &h.intent {
                        self.completes.entry(intent.clone()).or_insert(r.seq);
                    }
                }
                _ => {}
            }
            self.ids.push(id);
            self.records.push(r);
        }
        Ok(())
    }

    /// Reads `HEAD` again. When it moved, the chain is extended by the new
    /// records, which must descend from the cut, and the targets their
    /// intents name are returned. §FS-replica.5 item 2
    pub fn reread(&mut self, origin: &Origin) -> Result<BTreeSet<ObjectId>, Fault> {
        let head = origin.head()?;
        let cut = self.head();
        if head == cut.head {
            return Ok(BTreeSet::new());
        }
        let new = origin.walk(&head, Some((cut.seq, &cut.head)))?;
        let mut targets = BTreeSet::new();
        for (_, r) in &new {
            if let (Kind::EraseIntent, Some(h)) = (r.kind, &r.erasure) {
                targets.extend(h.targets.iter().cloned());
            }
        }
        self.push(new)?;
        Ok(targets)
    }

    /// The cut's head.
    pub fn head(&self) -> Head {
        let seq = self.ids.len() as u64 - 1;
        Head {
            seq,
            head: self.ids[seq as usize].clone(),
        }
    }

    /// The record id at `seq`, if the chain reaches it.
    pub fn at(&self, seq: u64) -> Option<&RecordId> {
        usize::try_from(seq).ok().and_then(|i| self.ids.get(i))
    }

    pub fn record(&self, seq: u64) -> &Record {
        &self.records[seq as usize]
    }

    /// Whether `h` is on this chain.
    pub fn holds(&self, h: &Head) -> bool {
        self.at(h.seq) == Some(&h.head)
    }

    /// The lowest `seq` of a record naming `id`.
    pub fn named_at(&self, id: &ObjectId) -> Option<u64> {
        self.named.get(id).copied()
    }

    /// The lowest `seq` of an intent erasing `id`: its bytes are withheld
    /// from that record on. §FS-erase.2 step 3
    pub fn erased_at(&self, id: &ObjectId) -> Option<u64> {
        self.erased.get(id).copied()
    }

    /// The targets of the erase-intents at or below `last`.
    /// §FS-replica.11 item 3
    pub fn erased_through(&self, last: u64) -> impl Iterator<Item = &ObjectId> {
        self.erased
            .iter()
            .filter(move |(_, s)| **s <= last)
            .map(|(o, _)| o)
    }

    /// The objects the records `first..=last` name.
    pub fn named_by(&self, first: u64, last: u64) -> BTreeSet<ObjectId> {
        (first..=last)
            .flat_map(|s| self.record(s).objects.iter().cloned())
            .collect()
    }

    /// The objects the records `first..=last` are the first on the chain to
    /// name and no erasure through `last` withholds: the bytes a unit
    /// brings to a home that has lost none. §FS-replica.5 item 4
    pub fn new_in(&self, first: u64, last: u64) -> BTreeSet<ObjectId> {
        self.named_by(first, last)
            .into_iter()
            .filter(|o| self.named_at(o).is_some_and(|n| n >= first))
            .filter(|o| self.erased_at(o).is_none_or(|e| e > last))
            .collect()
    }

    /// The sorted kinds of the records `first..=last`, each once.
    /// §FS-replica.4 item 2
    pub fn kinds(&self, first: u64, last: u64) -> Vec<Kind> {
        let mut out: Vec<Kind> = (first..=last).map(|s| self.record(s).kind).collect();
        out.sort_by_key(|k| k.as_str());
        out.dedup();
        out
    }

    /// Where the erasure whose intent is at `seq` ends: its
    /// `erase-complete` when the chain holds one, else the intent.
    fn through(&self, seq: u64) -> u64 {
        let intent = &self.ids[seq as usize];
        self.completes.get(intent).copied().unwrap_or(seq)
    }

    /// The unit that starts at `first`: that record, extended through the
    /// `erase-intent` and `erase-complete` of each erasure that withholds an
    /// object it names, until no object of the unit is erased past it.
    /// `None` when the unit would pass `last`, the session's offer.
    /// §FS-replica.5 items 1-2
    pub fn unit(&self, first: u64, last: u64) -> Option<(u64, u64)> {
        let mut end = first;
        loop {
            let reach = self
                .named_by(first, end)
                .iter()
                .filter_map(|o| self.erased_at(o))
                .filter(|s| *s >= first)
                .map(|s| self.through(s))
                .max()
                .unwrap_or(end);
            match reach > end {
                true => end = reach,
                false => break,
            }
        }
        (end <= last).then_some((first, end))
    }
}
