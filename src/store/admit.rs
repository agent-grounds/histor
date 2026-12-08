//! Admission of a foreign unit into a replica epoch's vault: each record's
//! checks in their order against the session's view, and, under the lock,
//! coverage, tree closure and the re-stage of each buffer.
//! `chain::admit` runs these and then publishes, so `HEAD` moves only in
//! `chain.rs`. Nothing here decodes a frame a peer chose: buffers are
//! plaintext, and the only frame read is a tree the vault already holds.
//! §FS-replica.6 §AR-store item 4

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use super::kinds::{self, Intents};
use super::lock::{self, Lock};
use super::objects::{self, Staged};
use super::records::{self, Kind, Record, RECORD_SCHEMA};
use super::vault::Vault;
use super::view::SessionView;
use super::{canonical, checked, reclaim_staging, safe, Error};
use crate::model::ids::{ObjectId, RecordId};
use crate::model::trees::Tree;

/// A record with its canonical bytes and the id they hash to, as it is
/// published.
#[derive(Clone, Debug)]
pub struct Encoded {
    pub id: RecordId,
    pub bytes: Vec<u8>,
    pub record: Record,
}

/// Removes the record files of `unit`, published by a call that then
/// failed, and each shard directory that leaves empty: `HEAD` does not reach
/// them, and a refusal leaves no orphan. §FS-replica.14 item 5
pub(super) fn unpublish(vault: &Vault, unit: &[Encoded]) {
    for e in unit {
        let p = records::path(vault, &e.id);
        let _ = std::fs::remove_file(&p);
        if let Some(dir) = p.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

/// One commit unit, as the session hands it to admission.
/// §FS-replica.5 item 1
#[derive(Clone, Debug, Default)]
pub struct Unit {
    /// Its records' bytes as they arrived, oldest first.
    pub records: Vec<Vec<u8>>,
    /// Each object buffered for it: its declared id and its buffer file.
    pub buffers: Vec<(ObjectId, PathBuf)>,
    /// The ids the sender answered `gone`.
    pub gone: BTreeSet<ObjectId>,
}

/// The checks of a unit's records, run one by one as they arrive against
/// the view and the unit's earlier records. Admission runs them all again
/// under the lock. §FS-replica.6 item 1
pub struct UnitCheck<'v> {
    view: &'v SessionView,
    intents: Intents,
    /// The targets of the unit's own `erase-intent`s.
    targets: BTreeSet<ObjectId>,
    records: Vec<Encoded>,
}

impl<'v> UnitCheck<'v> {
    pub fn new(view: &'v SessionView) -> UnitCheck<'v> {
        UnitCheck {
            view,
            intents: view.intents().clone(),
            targets: BTreeSet::new(),
            records: Vec::new(),
        }
    }

    /// Checks the unit's next record in the order of §FS-replica.6 item 1
    /// and keeps it; the first check it fails is the refusal. No detail holds
    /// the peer's bytes. §FS-replica.14 item 4
    pub fn push(&mut self, bytes: Vec<u8>) -> Result<&Encoded, Error> {
        let pins = self.view.pins();
        // 1. the session's record limit, named as the typed `limit`.
        if bytes.len() as u64 > pins.max_record_bytes {
            return Err(Error::new("unit_too_large", "record"));
        }
        let id = records::id_of(&bytes);
        let fail = |code, d: &str| Err(Error::new(code, format!("{id}: {d}")));
        let Ok(value) = canonical::parse(&bytes) else {
            return fail("record_noncanonical", "its bytes are not canonical");
        };
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .and_then(Kind::parse);
        let schema = value.get("schema").and_then(Value::as_str);
        if schema != Some(RECORD_SCHEMA) || kind.is_none_or(|k| k == Kind::Observe) {
            return fail("protocol_unsupported", "an unknown record schema or kind");
        }
        let r = match Record::from_value(&value) {
            Ok(r) => r,
            Err(d) => return fail("record_invalid", &d),
        };
        if r.scope != pins.scope {
            return fail("scope_mismatch", "its scope is not the pinned id");
        }
        let (prev, prev_seq) = match self.records.last() {
            Some(e) => (&e.id, e.record.seq),
            None => (self.view.head(), self.view.head_record().seq),
        };
        if r.parent.as_ref() != Some(prev) || prev_seq.checked_add(1) != Some(r.seq) {
            return fail(
                "sequence_invalid",
                "it does not extend the head or the unit",
            );
        }
        if self.view.rejected.contains(&id) {
            return fail("record_rejected", "it is in the epoch's rejected suffix");
        }
        kinds::admission_rule(&r, &pins.policies)?;
        if let Err(d) = self.intents.link(&id, &r, true) {
            return fail("record_invalid", d);
        }
        if let (Kind::EraseIntent, Some(h)) = (r.kind, &r.erasure) {
            self.targets.extend(h.targets.iter().cloned());
        }
        self.records.push(Encoded {
            id,
            bytes,
            record: r,
        });
        Ok(self.records.last().expect("just pushed"))
    }

    /// The records checked so far, oldest first.
    pub fn records(&self) -> &[Encoded] {
        &self.records
    }

    /// Whether the unit may leave an object out: an effective erasure of
    /// the chain through the unit, or the epoch's carried set, withholds it.
    /// §FS-replica.6 item 6 step 4
    pub fn withheld(&self, id: &ObjectId) -> bool {
        self.view.withheld(id) || self.targets.contains(id)
    }
}

/// A unit whose every check passed, its buffers re-staged.
pub(super) struct Ready {
    pub records: Vec<Encoded>,
    pub staged: Vec<Staged>,
}

/// Steps 1 to 6 of §FS-replica.6 item 6: takes the lock within `limit`,
/// reclaims `tmp/`, which no writer can hold now, and [`prepare`]s the unit
/// under it. §FS-replica.13 item 1 §FS-append.2 item 1
pub(super) fn locked(
    vault: &Vault,
    view: &mut SessionView,
    unit: &Unit,
    limit: Duration,
) -> Result<(Lock, Ready), Error> {
    let lock = lock::exclusive_bounded(vault, limit)?;
    failpoint_io!("admit.after_lock").map_err(|e| Error::io("admit", e))?;
    reclaim_staging(vault);
    Ok((lock, prepare(vault, view, unit)?))
}

/// Steps 3 to 6 of §FS-replica.6 item 6, under the lock: recheck `HEAD`
/// and the view and run every record check again against it, then
/// coverage, tree closure, and last the re-stage of each buffer. Every check
/// that does not depend on the re-staged bytes runs before the re-stage; a
/// refusal at or after it is the bounded exposure of §FS-replica.3 item 7.
/// §FS-replica.6 item 6
fn prepare(vault: &Vault, view: &mut SessionView, unit: &Unit) -> Result<Ready, Error> {
    view.recheck(vault)?;
    let mut check = UnitCheck::new(view);
    for bytes in &unit.records {
        check.push(bytes.clone())?;
    }
    if check.records.is_empty() {
        return Err(Error::new(
            "record_invalid",
            "a unit holds at least one record",
        ));
    }
    cover(vault, &check, unit)?;
    let read = close_trees(vault, &check, unit)?;
    let records = check.records;
    read.into_iter().for_each(|(t, o)| view.keep_tree(t, o));
    let staged = restage(vault, &unit.buffers, view.pins().max_object_bytes)?;
    failpoint_io!("admit.after_restage").map_err(|e| Error::io("re-stage", e))?;
    Ok(Ready { records, staged })
}

/// Step 4, coverage: every object the unit's records name is held, as
/// `lstat` finds it, buffered for the unit, or withheld; every `gone` id is
/// withheld; and no buffer is withheld or of an id no record of the unit
/// names. §FS-replica.6 item 6 step 4 §FS-replica.11
fn cover(vault: &Vault, check: &UnitCheck<'_>, unit: &Unit) -> Result<(), Error> {
    let named: BTreeSet<&ObjectId> = check
        .records
        .iter()
        .flat_map(|e| &e.record.objects)
        .collect();
    let buffered: BTreeSet<&ObjectId> = unit.buffers.iter().map(|(id, _)| id).collect();
    for id in &buffered {
        if check.withheld(id) {
            return Err(Error::new("erased", format!("{id} is withheld")));
        }
        if !named.contains(id) {
            let d = format!("{id}: no record of the unit names it");
            return Err(Error::new("object_mismatch", d));
        }
    }
    if let Some(id) = unit.gone.iter().find(|id| !check.withheld(id)) {
        let d = format!("{id} is gone and no erasure withholds it");
        return Err(Error::new("bytes_missing", d));
    }
    let missing = named
        .into_iter()
        .find(|id| !(buffered.contains(id) || check.withheld(id) || objects::held(vault, id)));
    match missing {
        Some(id) => Err(Error::new(
            "bytes_missing",
            format!("{id} is neither held nor sent"),
        )),
        None => Ok(()),
    }
}

/// Step 5, tree closure: each tree a record names lists only objects in
/// that record's `objects`, read from its buffer or, when the vault holds
/// it, through the store's checked reader, both capped. A withheld tree has
/// no bytes to read, and no body is parsed. A tree's entries are a fact of
/// its id, so each is read and parsed once per unit, and not again while
/// the view keeps it; returns the trees this unit read.
/// §FS-replica.6 item 6 step 5 §FS-records.4
fn close_trees(
    vault: &Vault,
    check: &UnitCheck<'_>,
    unit: &Unit,
) -> Result<HashMap<ObjectId, BTreeSet<ObjectId>>, Error> {
    let cap = check.view.pins().max_object_bytes;
    let mut read = HashMap::new();
    for e in &check.records {
        let Some(tree) = e.record.tree.as_ref().filter(|t| !check.withheld(t)) else {
            continue;
        };
        if check.view.tree(tree).is_none() && !read.contains_key(tree) {
            let bytes = match unit.buffers.iter().find(|(id, _)| id == tree) {
                Some((_, path)) => read_buffer(path, tree, cap)?,
                None => read_held(vault, tree, cap)?,
            };
            let t = canonical::parse(&bytes)
                .and_then(|v| Tree::from_value(&v))
                .map_err(|d| Error::new("record_invalid", format!("{}: its tree: {d}", e.id)))?;
            read.insert(tree.clone(), t.objects());
        }
        let entries = check.view.tree(tree).or_else(|| read.get(tree));
        if let Some(o) = entries
            .into_iter()
            .flatten()
            .find(|o| e.record.objects.binary_search(o).is_err())
        {
            let d = format!("{}: its tree names {o}, which its objects lack", e.id);
            return Err(Error::new("record_invalid", d));
        }
    }
    Ok(read)
}

/// Opens a buffer through the safe opener: a regular file with one link,
/// else `object_mismatch` naming the case, and at most `cap` bytes by
/// `fstat`, else `unit_too_large`. §FS-replica.3 item 3 §FS-replica.13 item 2
fn open_buffer(path: &Path, id: &ObjectId, cap: u64) -> Result<File, Error> {
    let rule = safe::Rule {
        owner: None,
        one_link: true,
    };
    match safe::open(path, rule) {
        Ok((_, m)) if m.len() > cap => Err(Error::new("unit_too_large", "object")),
        Ok((f, _)) => Ok(f),
        Err(safe::Refusal::Case(c)) => {
            let d = format!("{id}: its buffer is refused, {}", c.as_str());
            Err(Error::new("object_mismatch", d))
        }
        Err(safe::Refusal::Io(e)) => Err(Error::io("open buffer", e)),
    }
}

/// A buffer's bytes, read capped, which must hash to its declared id.
fn read_buffer(path: &Path, id: &ObjectId, cap: u64) -> Result<Vec<u8>, Error> {
    let bytes =
        safe::read_capped(open_buffer(path, id, cap)?, cap).map_err(|e| match e.kind() {
            std::io::ErrorKind::FileTooLarge => Error::new("unit_too_large", "object"),
            _ => Error::io("read buffer", e),
        })?;
    if &objects::hash(&bytes) != id {
        return Err(Error::new(
            "object_mismatch",
            format!("{id}: its buffer is other bytes"),
        ));
    }
    Ok(bytes)
}

/// An object the vault holds, read through the checked reader, capped.
fn read_held(vault: &Vault, id: &ObjectId, cap: u64) -> Result<Vec<u8>, Error> {
    let mut r = checked::open(vault, id).map_err(|(c, d)| Error::new(c, d))?;
    let mut out = Vec::new();
    (&mut r)
        .take(cap.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| Error::new("object_mismatch", e.to_string()))?;
    if out.len() as u64 > cap {
        return Err(Error::new("unit_too_large", "object"));
    }
    Ok(out)
}

/// Step 6: re-stages each buffer into the vault's `tmp/` through the append
/// path, opened safely, capped, hashed and compressed again. Every buffer is
/// opened and judged before the first byte is staged, and again by the open
/// it is staged from, one at a time. An id other than the declared one is
/// `object_mismatch`; on any refusal every staging of the call is removed.
/// §FS-replica.3 item 4 §FS-replica.6 item 6 step 6
pub(super) fn restage(
    vault: &Vault,
    buffers: &[(ObjectId, PathBuf)],
    cap: u64,
) -> Result<Vec<Staged>, Error> {
    for (id, path) in buffers {
        open_buffer(path, id, cap)?;
    }
    let mut out = Vec::with_capacity(buffers.len());
    for (id, path) in buffers {
        let s = objects::stage_capped(vault, open_buffer(path, id, cap)?, cap)?;
        if &s.id != id {
            let d = format!("{id}: its re-staged bytes are other bytes");
            return Err(Error::new("object_mismatch", d));
        }
        out.push(s);
    }
    Ok(out)
}
