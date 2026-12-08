//! `HEAD`, walking parents, the durable append and idempotent reuse.
//! Every append goes through [`append`], and a foreign unit through
//! [`admit`] beside it; both publish through one helper, and no other code
//! writes `HEAD`; a refused first commit unlinks its genesis `HEAD` here.
//! §FS-append §AR-store item 4

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::time::Duration;

use super::admit::{self, Encoded, Unit};
use super::records::{self, ErasureHeader, Kind, Record};
use super::vault::Vault;
use super::view::SessionView;
use super::withheld::Withheld;
use super::{
    canonical, fsync_dir, index, lock, objects, publish_file, reclaim_staging, replace_file, Error,
    Finding, Store,
};
use crate::model::ids::{ObjectId, RecordId, ScopeId, WorkId};
use crate::model::trees::Tree;

/// The path of a vault's `HEAD`, for a reader that opens it itself, as the
/// sender's safe opener does; only this file writes it. §AR-store item 1
/// §FS-replica.9 item 2
pub fn head_path(vault: &Vault) -> std::path::PathBuf {
    vault.head_file()
}

/// Reads `HEAD`: exactly `record:<64hex>` and a LF, else `head_missing`.
/// §FS-vault.1
pub fn read_head(vault: &Vault) -> Result<RecordId, Error> {
    let bytes = fs::read(vault.head_file())
        .map_err(|e| Error::new("head_missing", format!("HEAD: {e}")))?;
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .and_then(RecordId::parse)
        .ok_or_else(|| Error::new("head_missing", "HEAD is not record:<64hex> and a LF"))
}

/// Whether the vault has no `HEAD` at all, as a replica epoch has before
/// its genesis is admitted: home's head is then null. §FS-replica.4 item 3
pub fn head_absent(vault: &Vault) -> bool {
    matches!(fs::symlink_metadata(vault.head_file()), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// Unlinks `HEAD` while it names `genesis`, durably: the first step of
/// removing what a refused first commit made, so a crash after it leaves a
/// vault with no `HEAD`. `true` once `HEAD` is absent; a `HEAD` that names
/// anything else, or does not read, stays. §FS-replica.6 item 7
pub fn unlink_genesis_head(vault: &Vault, genesis: &RecordId) -> bool {
    if head_absent(vault) {
        return true;
    }
    read_head(vault).ok().as_ref() == Some(genesis)
        && fs::remove_file(vault.head_file()).is_ok()
        && fsync_dir(vault.root()).is_ok()
}

/// Walks from a record to genesis, newest first, checking each record and
/// that every `seq` is its parent's plus one. §FS-records.3
pub struct Walk<'a> {
    vault: &'a Vault,
    next: Option<RecordId>,
    first: bool,
    expect_seq: Option<u64>,
}

pub fn walk<'a>(vault: &'a Vault, from: &RecordId) -> Walk<'a> {
    Walk {
        vault,
        next: Some(from.clone()),
        first: true,
        expect_seq: None,
    }
}

impl Iterator for Walk<'_> {
    type Item = Result<(RecordId, Record), Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let id = self.next.take()?;
        let first = std::mem::replace(&mut self.first, false);
        match records::read(self.vault, &id) {
            Ok((r, _)) => {
                if self.expect_seq.is_some_and(|s| s != r.seq) {
                    return Some(Err(Error::new(
                        "sequence_invalid",
                        format!("{id}: seq is not its child's minus one"),
                    )));
                }
                self.expect_seq = r.seq.checked_sub(1);
                self.next = r.parent.clone();
                Some(Ok((id, r)))
            }
            Err(("record_missing", d)) => {
                let code = if first {
                    "bytes_missing"
                } else {
                    "parent_missing"
                };
                Some(Err(Error::new(code, d)))
            }
            Err((code, d)) => Some(Err(Error::new(code, d))),
        }
    }
}

/// The erasures recorded up to a head. §FS-erase.3
#[derive(Clone, Debug, Default)]
pub struct Erasures {
    /// Every `erase-intent` target: withheld from every reader.
    pub targets: BTreeSet<ObjectId>,
    /// Each `erase-intent` and its targets, newest first.
    pub intents: Vec<(RecordId, Vec<ObjectId>)>,
    /// Each `erase-complete` and the intent it completes.
    pub completions: Vec<(RecordId, RecordId)>,
    /// The epoch's carried set, also in `targets`. §FS-replica.11 item 5
    pub withheld: BTreeSet<ObjectId>,
}

impl Erasures {
    /// Collects the erasures of a chain given newest first, and the epoch's
    /// carried set `w`. §FS-replica.11 item 5
    pub fn of(chain: &[(RecordId, Record)], w: &Withheld) -> Erasures {
        let mut e = Erasures::default();
        for (id, r) in chain {
            match (r.kind, &r.erasure) {
                (Kind::EraseIntent, Some(h)) => {
                    e.targets.extend(h.targets.iter().cloned());
                    e.intents.push((id.clone(), h.targets.clone()));
                }
                (
                    Kind::EraseComplete,
                    Some(ErasureHeader {
                        intent: Some(i), ..
                    }),
                ) => {
                    e.completions.push((id.clone(), i.clone()));
                }
                _ => {}
            }
        }
        e.with(w)
    }

    /// The intents no `erase-complete` names: pending erasures. One set of
    /// the completed intents, so a chain of many pairs costs linear time.
    pub fn pending(&self) -> impl Iterator<Item = &(RecordId, Vec<ObjectId>)> {
        let done: HashSet<&RecordId> = self.completions.iter().map(|(_, i)| i).collect();
        self.intents.iter().filter(move |(i, _)| !done.contains(i))
    }
}

/// The erasures of the chain ending at `head`, with the carried set `w`.
pub fn erasures(vault: &Vault, head: &RecordId, w: &Withheld) -> Result<Erasures, Error> {
    let chain: Vec<_> = walk(vault, head).collect::<Result<_, _>>()?;
    Ok(Erasures::of(&chain, w))
}

/// Writes a fresh vault's genesis record and `HEAD`; a replica epoch's
/// waits for the lock within the bound. §FS-init.1 item 1
/// §FS-replica.13 item 1
pub fn genesis(vault: &Vault, scope: &ScopeId) -> Result<RecordId, Error> {
    genesis_within(vault, scope, crate::failpoint::scaled(lock::BOUND))
}

/// [`genesis`], whose lock a replica vault waits for at most `limit`.
pub(super) fn genesis_within(
    vault: &Vault,
    scope: &ScopeId,
    limit: Duration,
) -> Result<RecordId, Error> {
    let _lock = lock::exclusive_for(vault, limit)?;
    if vault.head_file().exists() {
        return Err(Error::new(
            "identity_conflict",
            "the vault already has a HEAD",
        ));
    }
    let record = Record::genesis(scope.clone());
    let (id, bytes) = record.encode();
    publish_file(vault, &records::path(vault, &id), &bytes)?;
    failpoint!("epoch.after_genesis_record" if vault.modes().is_some());
    publish_file(vault, &vault.head_file(), format!("{id}\n").as_bytes())?;
    index::after_append(vault, None, &id, &record);
    Ok(id)
}

/// What a caller asks the chain to append. The chain fills `scope`, `seq`
/// and `parent`, sorts the arrays, and adds `policy`, `tree`, `body` and the
/// tree's entries to `objects`. §FS-records.4
#[derive(Clone, Debug)]
pub struct Draft {
    pub kind: Kind,
    pub work: Vec<WorkId>,
    pub policy: Option<ObjectId>,
    pub tree: Option<ObjectId>,
    pub body: Option<ObjectId>,
    /// Any further dependency the body references.
    pub objects: Vec<ObjectId>,
    pub erasure: Option<ErasureHeader>,
}

impl Draft {
    pub fn new(kind: Kind) -> Draft {
        Draft {
            kind,
            work: Vec::new(),
            policy: None,
            tree: None,
            body: None,
            objects: Vec::new(),
            erasure: None,
        }
    }
}

/// The caller's decision under the lock.
pub enum Plan {
    /// Publish a new record.
    Append(Draft),
    /// The same observation is already recorded: reuse its receipt.
    /// §FS-append.3
    Reuse(RecordId),
    /// Append nothing (a dry run, or nothing to hold).
    Nothing,
}

/// The appended or reused record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Appended {
    pub record: RecordId,
    /// False when an existing record was reused.
    pub new: bool,
    /// Set when `HEAD` names the new record but fsyncing it failed: the store
    /// changed, and custody is not yet durable. §FS-append.2 item 4
    pub unsynced: Option<Error>,
}

/// The state an append decides on, under the lock.
pub struct Txn<'a> {
    vault: &'a Vault,
    head: RecordId,
    head_record: Record,
    erasures: Erasures,
    /// The object files this call wrote that were not there before.
    created: Vec<ObjectId>,
}

impl Drop for Txn<'_> {
    /// A call that published no record removes the object files it created,
    /// before the lock goes, so the store is as it was. A file that was
    /// already there stays. §FS-append.1 §DF-refusal-leaves-no-objects
    fn drop(&mut self) {
        for id in &self.created {
            let p = objects::path(self.vault, id);
            let _ = fs::remove_file(&p);
            if let Some(dir) = p.parent() {
                let _ = fs::remove_dir(dir);
            }
        }
    }
}

impl Txn<'_> {
    pub fn head(&self) -> &RecordId {
        &self.head
    }

    pub fn head_record(&self) -> &Record {
        &self.head_record
    }

    pub fn erasures(&self) -> &Erasures {
        &self.erasures
    }

    /// Stages, hashes and stores an object durably. Erased bytes are never
    /// re-imported. §FS-append.1 steps 4-5 §FS-append.3 item 2
    pub fn put_object(&mut self, bytes: &[u8]) -> Result<ObjectId, Error> {
        let id = objects::hash(bytes);
        if self.erasures.targets.contains(&id) {
            return Err(Error::new(
                "erased",
                format!("{id} is erased and is not re-imported"),
            ));
        }
        let fresh = fs::symlink_metadata(objects::path(self.vault, &id)).is_err();
        let id = objects::put(self.vault, bytes)?;
        if fresh {
            self.created.push(id.clone());
        }
        Ok(id)
    }

    /// Stages the bytes `src` yields, hashed as they are staged; nothing is
    /// published until [`Txn::publish`]. §FS-append.1 step 4
    pub fn stage(&self, src: impl std::io::Read) -> Result<objects::Staged, Error> {
        objects::stage(self.vault, src)
    }

    /// Publishes a staged object, refusing erased bytes. One it creates is
    /// removed again if no record follows. §FS-append.3 item 2
    /// §DF-refusal-leaves-no-objects
    pub fn publish(&mut self, s: objects::Staged) -> Result<ObjectId, Error> {
        if self.erasures.targets.contains(&s.id) {
            return Err(Error::new(
                "erased",
                format!("{} is erased and is not re-imported", s.id),
            ));
        }
        let fresh = fs::symlink_metadata(objects::path(self.vault, &s.id)).is_err();
        let id = objects::publish(self.vault, s)?;
        if fresh {
            self.created.push(id.clone());
        }
        Ok(id)
    }

    /// Publishes a repeat's staged copy in place of a held copy that is
    /// missing or corrupt; a sound copy is left alone and the staged one
    /// discarded, and erased bytes are never re-imported.
    /// §FS-append.3 items 2 and 4 §DF-corrupt-is-not-missing
    pub fn repair(&mut self, s: objects::Staged) -> Result<(), Error> {
        if self.erasures.targets.contains(&s.id) {
            return Ok(());
        }
        self.publish(s).map(drop)
    }

    /// Checks an object is present and sound without holding it, withholding
    /// erased bytes. §FS-append.1 step 4
    pub fn check_object(&self, id: &ObjectId) -> Result<(), Error> {
        if self.erasures.targets.contains(id) {
            return Err(Error::new("erased", format!("{id} is erased")));
        }
        objects::check(self.vault, id).map_err(|(c, d)| Error::new(c, d))
    }

    /// Stores a structured object in its canonical bytes.
    pub fn put_json(&mut self, value: &serde_json::Value) -> Result<ObjectId, Error> {
        let bytes = canonical::to_bytes(value).map_err(|d| Error::new("record_invalid", d))?;
        self.put_object(&bytes)
    }

    /// Reads an object, withholding erased bytes.
    pub fn read_object(&self, id: &ObjectId) -> Result<Vec<u8>, Error> {
        if self.erasures.targets.contains(id) {
            return Err(Error::new("erased", format!("{id} is erased")));
        }
        objects::read(self.vault, id).map_err(|(c, d)| Error::new(c, d))
    }

    /// The newest record in the chain that `pred` accepts: how a caller finds
    /// a repeat of the same observation. §FS-append.3
    pub fn find<F>(&self, mut pred: F) -> Result<Option<RecordId>, Error>
    where
        F: FnMut(&RecordId, &Record) -> bool,
    {
        for item in walk(self.vault, &self.head) {
            let (id, r) = item?;
            if pred(&id, &r) {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// A receipt is reused only when its record is in the chain and its
    /// whole object closure is present, sound and not erased. An object a
    /// repair put back is named by the record, so it stays.
    /// §FS-append.3 items 1 and 4
    fn verify_reuse(&mut self, id: &RecordId) -> Result<(), Error> {
        let record = self
            .find(|r, _| r == id)?
            .map(|_| ())
            .ok_or_else(|| Error::new("bytes_missing", format!("{id} is not in the chain")));
        record?;
        let (r, _) = records::read(self.vault, id).map_err(|(c, d)| Error::new(c, d))?;
        for o in &r.objects {
            self.check_object(o)?;
        }
        self.created.retain(|o| !r.objects.contains(o));
        Ok(())
    }
}

#[cfg(test)]
thread_local! {
    /// Stops an append after its record is published and before `HEAD`.
    pub static CRASH_BEFORE_HEAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The durable append. Takes the lock, reads and verifies `HEAD` and the
/// effective erasures, lets the caller stage objects and decide, publishes
/// and fsyncs the record, then atomically publishes and fsyncs `HEAD`. Only
/// then is a receipt returned; `refs/` and `index/` follow. A crash before
/// `HEAD` leaves an orphan that confers nothing. §FS-append.1 §FS-append.2
pub fn append<E, F>(store: &Store, plan: F) -> Result<Option<Appended>, E>
where
    E: From<Error>,
    F: FnOnce(&mut Txn<'_>) -> Result<Plan, E>,
{
    let vault = &store.vault;
    let _lock = lock::exclusive(vault)?;
    // No writer can hold what `tmp/` holds now. §FS-append.2 item 1
    reclaim_staging(vault);
    let head = read_head(vault)?;
    let (head_record, _) = records::read(vault, &head).map_err(|(c, d)| Error::new(c, d))?;
    let erasures = erasures(vault, &head, &store.withheld)?;
    let mut txn = Txn {
        vault,
        head,
        head_record,
        erasures,
        created: Vec::new(),
    };
    let draft = match plan(&mut txn)? {
        Plan::Nothing => return Ok(None),
        Plan::Reuse(id) => {
            txn.verify_reuse(&id)?;
            // A retry after a failed `HEAD` fsync makes `HEAD` durable before
            // the receipt is reused. §FS-append.2 items 2 and 4
            fsync_dir(vault.root())?;
            return Ok(Some(Appended {
                record: id,
                new: false,
                unsynced: None,
            }));
        }
        Plan::Append(d) => d,
    };
    let record = build(&txn, draft)?;
    let (id, bytes) = record.encode();
    let built = Encoded { id, bytes, record };
    Ok(Some(publish(&mut txn, Vec::new(), &[built], false)?))
}

/// The publish both entries share, §FS-append.1's order written once: the
/// staged objects not yet held, the records in `seq` order, `HEAD` last,
/// then the derived files. A record that fails takes itself and the call's
/// earlier ones along, and an admission whose `HEAD` fails takes all its
/// records and the objects it created; `admitting` also arms admission's
/// failpoints. §FS-replica.6 item 6 steps 7-10 §FS-replica.14 item 5
fn publish(
    txn: &mut Txn<'_>,
    staged: Vec<objects::Staged>,
    unit: &[Encoded],
    admitting: bool,
) -> Result<Appended, Error> {
    let vault = txn.vault;
    for s in staged.into_iter().filter(|s| !objects::held(vault, &s.id)) {
        // Named before its rename, so one whose fsync fails is still removed.
        txn.created.push(s.id.clone());
        objects::place(vault, s)?;
    }
    failpoint_io!("admit.after_object_publish" if admitting)
        .map_err(|e| Error::io("publish", e))?;
    for (n, e) in unit.iter().enumerate() {
        if let Err(err) = publish_file(vault, &records::path(vault, &e.id), &e.bytes) {
            // Record n too: its rename may stand though its fsync failed.
            admit::unpublish(vault, &unit[..=n]);
            return Err(err);
        }
    }
    failpoint!("admit.after_records_publish" if admitting);
    #[cfg(test)]
    if CRASH_BEFORE_HEAD.with(|c| c.get()) {
        txn.created.clear();
        return Err(Error::new("io_failed", "simulated crash before HEAD"));
    }
    if !admitting {
        // A local append's records name their objects now: they stay, even
        // if `HEAD` fails. §FS-append.2
        txn.created.clear();
    }
    let last = &unit.last().expect("a unit holds a record").id;
    // Once `HEAD` is renamed the store has changed, even when fsyncing it
    // fails. §FS-append.2 item 4
    let unsynced = replace_file(vault, &vault.head_file(), format!("{last}\n").as_bytes())
        .inspect_err(|_| {
            // A refused unit leaves no orphan: `HEAD` did not move. §FS-replica.14 item 5
            if admitting {
                admit::unpublish(vault, unit);
            }
        })?;
    txn.created.clear();
    failpoint!("admit.after_head_rename" if admitting);
    let mut old = txn.head.clone();
    for e in unit {
        index::after_append(vault, Some(&old), &e.id, &e.record);
        old = e.id.clone();
    }
    failpoint!("admit.after_head" if admitting);
    Ok(Appended {
        record: last.clone(),
        new: true,
        unsynced,
    })
}

/// Foreign admission beside [`append`]: [`admit::locked`] takes the lock
/// within `lock_limit` and checks and re-stages the unit against `view`,
/// then the unit publishes as one append and `view` follows `HEAD`.
/// §FS-replica.6 item 6 §AR-store item 4
pub fn admit(
    store: &Store,
    view: &mut SessionView,
    unit: Unit,
    lock_limit: Duration,
) -> Result<Appended, Error> {
    let (_lock, ready) = admit::locked(&store.vault, view, unit, lock_limit)?;
    let mut txn = Txn {
        vault: &store.vault,
        head: view.head().clone(),
        head_record: view.head_record().clone(),
        erasures: Erasures::default(),
        created: Vec::new(),
    };
    let done = publish(&mut txn, ready.staged, &ready.records, true)?;
    view.extend(&ready.records);
    Ok(done)
}

/// Builds and validates the record a draft describes, checking that every
/// object it depends on is present, sound and not erased.
fn build(txn: &Txn<'_>, d: Draft) -> Result<Record, Error> {
    let mut objects: BTreeSet<ObjectId> = d.objects.into_iter().collect();
    objects.extend([&d.policy, &d.tree, &d.body].into_iter().flatten().cloned());
    if let Some(tree) = &d.tree {
        let bytes = txn.read_object(tree)?;
        let v = canonical::parse(&bytes).map_err(|e| Error::new("record_invalid", e))?;
        let t = Tree::from_value(&v).map_err(|e| Error::new("record_invalid", e))?;
        objects.extend(t.objects());
    }
    for o in &objects {
        txn.check_object(o)?;
    }
    let work: BTreeSet<WorkId> = d.work.into_iter().collect();
    let record = Record {
        scope: txn.head_record.scope.clone(),
        seq: txn.head_record.seq + 1,
        parent: Some(txn.head.clone()),
        kind: d.kind,
        work: work.into_iter().collect(),
        policy: d.policy,
        tree: d.tree,
        body: d.body,
        objects: objects.into_iter().collect(),
        erasure: d.erasure,
    };
    Record::from_value(&record.to_value()).map_err(|e| Error::new("record_invalid", e))
}

/// The scope id a vault verified without a configured scope carries: its
/// genesis's, never `HEAD`'s. The walk follows each record's stored `parent`
/// from `start`, so a record that fails its own checks does not hide the
/// genesis behind it, and answers the scope of the oldest record that reads
/// as a record; a missing or unparseable record ends it (the chain is
/// broken). `None` when no record on the way reads. §FS-verify.2 item 2
pub fn identity(vault: &Vault, start: &RecordId) -> Option<ScopeId> {
    let mut seen = HashSet::new();
    let mut next = Some(start.clone());
    let mut scope = None;
    while let Some(id) = next.take().filter(|id| seen.insert(id.clone())) {
        let Some(value) = fs::read(records::path(vault, &id))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        else {
            break;
        };
        if let Ok(r) = Record::from_value(&value) {
            scope = Some(r.scope);
        }
        next = value
            .get("parent")
            .and_then(serde_json::Value::as_str)
            .and_then(RecordId::parse);
    }
    scope
}

/// The chain checks of verify, from `start` to genesis: hash, canonical
/// bytes, shape, scope against `expected_scope` (the configured id or
/// [`identity`]), parent and `seq`. Returns the records it could read,
/// newest first, and its findings. §FS-verify.2 item 1
pub fn check(
    vault: &Vault,
    start: &RecordId,
    expected_scope: Option<&ScopeId>,
) -> (Vec<(RecordId, Record)>, Vec<Finding>) {
    let mut out = Vec::new();
    let mut findings = Vec::new();
    let mut seen = HashSet::new();
    let mut next = Some(start.clone());
    let mut child: Option<(RecordId, u64)> = None;
    while let Some(id) = next.take() {
        if !seen.insert(id.clone()) {
            findings.push(Finding::new(
                "record_invalid",
                Some(&id),
                None,
                "the chain loops",
            ));
            break;
        }
        let bytes = match fs::read(records::path(vault, &id)) {
            Ok(b) => b,
            Err(e) => {
                let (code, at) = match &child {
                    None => ("head_missing", &id),
                    Some((c, _)) => ("parent_missing", c),
                };
                findings.push(Finding::new(code, Some(at), None, format!("{id}: {e}")));
                break;
            }
        };
        if records::id_of(&bytes) != id {
            findings.push(Finding::new(
                "record_hash_mismatch",
                Some(&id),
                None,
                "bytes do not hash to the name",
            ));
        }
        let value = match canonical::parse(&bytes) {
            Ok(v) => v,
            Err(d) => {
                findings.push(Finding::new("record_noncanonical", Some(&id), None, d));
                match serde_json::from_slice(&bytes) {
                    Ok(v) => v,
                    Err(_) => break,
                }
            }
        };
        let r = match Record::from_value(&value) {
            Ok(r) => r,
            Err(d) => {
                findings.push(Finding::new("record_invalid", Some(&id), None, d));
                break;
            }
        };
        if let Some((c, cseq)) = &child {
            if r.seq.checked_add(1) != Some(*cseq) {
                findings.push(Finding::new(
                    "sequence_invalid",
                    Some(c),
                    None,
                    "seq is not its parent's plus one",
                ));
            }
        }
        child = Some((id.clone(), r.seq));
        next = r.parent.clone();
        out.push((id, r));
    }
    // The identity is the caller's: the configured scope or [`identity`]. §FS-verify.2 item 2
    if let Some(expected) = expected_scope {
        for (id, r) in &out {
            if &r.scope != expected {
                findings.push(Finding::new(
                    "scope_mismatch",
                    Some(id),
                    None,
                    format!("scope {}", r.scope),
                ));
            }
        }
    }
    (out, findings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::testing::TempDir;
    use crate::store::vault::Vault;

    fn fresh(tag: &str) -> (TempDir, Store, RecordId) {
        let t = TempDir::new(tag);
        let v = Vault::create(&t.0.join("v")).unwrap();
        let g = genesis(&v, &ScopeId::from_hex(&"7".repeat(32)).unwrap()).unwrap();
        let s = Store::open(v.root()).unwrap();
        (t, s, g)
    }

    fn work() -> WorkId {
        WorkId::from_hex(&"9".repeat(32)).unwrap()
    }

    /// Appends a capture of `bytes`, reusing an earlier record with the same body.
    fn capture(s: &Store, bytes: &[u8]) -> Result<Option<Appended>, Error> {
        append(s, |t| {
            let body = t.put_object(bytes)?;
            if let Some(id) = t.find(|_, r| r.body.as_ref() == Some(&body))? {
                return Ok(Plan::Reuse(id));
            }
            let mut d = Draft::new(Kind::Capture);
            d.work = vec![work()];
            d.body = Some(body);
            Ok(Plan::Append(d))
        })
    }

    #[test]
    fn append_publishes_head_and_repeats_reuse_the_receipt() {
        let (_t, s, g) = fresh("append");
        let a = capture(&s, b"one").unwrap().unwrap();
        assert!(a.new);
        assert_eq!(s.head().unwrap(), a.record);
        let r = s.record(&a.record).unwrap();
        assert_eq!((r.seq, r.parent.clone()), (1, Some(g)));
        assert_eq!(r.objects, vec![objects::hash(b"one")]);
        let again = capture(&s, b"one").unwrap().unwrap();
        assert_eq!(
            again,
            Appended {
                record: a.record.clone(),
                new: false,
                unsynced: None,
            }
        );
        assert_eq!(s.head().unwrap(), a.record, "a repeat appends nothing");
        let refs = s.vault.refs_work().join(work().hex());
        assert_eq!(fs::read_to_string(refs).unwrap(), format!("{}\n", a.record));
    }

    #[test]
    fn a_crash_before_head_confers_nothing_and_a_retry_recovers() {
        let (_t, s, g) = fresh("crash");
        CRASH_BEFORE_HEAD.with(|c| c.set(true));
        let err = capture(&s, b"torn").unwrap_err();
        CRASH_BEFORE_HEAD.with(|c| c.set(false));
        assert_eq!(err.code, "io_failed");
        assert_eq!(s.head().unwrap(), g, "HEAD did not move");
        assert_eq!(records::list(&s.vault).len(), 2, "an orphan record exists");
        assert_eq!(s.chain(&g).unwrap().len(), 1);
        let a = capture(&s, b"torn").unwrap().unwrap();
        assert!(a.new, "the orphan was no receipt");
        assert_eq!(s.head().unwrap(), a.record);
    }

    #[test]
    fn missing_dependencies_and_erased_bytes_refuse() {
        let (_t, s, _) = fresh("refuse");
        let err = append::<Error, _>(&s, |_| {
            let mut d = Draft::new(Kind::Capture);
            d.body = Some(objects::hash(b"never stored"));
            Ok(Plan::Append(d))
        })
        .unwrap_err();
        assert_eq!(err.code, "object_missing");

        let target = capture(&s, b"secret").unwrap().unwrap();
        let secret = objects::hash(b"secret");
        append::<Error, _>(&s, |_| {
            let mut d = Draft::new(Kind::EraseIntent);
            d.erasure = Some(ErasureHeader {
                targets: vec![secret.clone()],
                reason_code: "owner_request".into(),
                authority_ref: None,
                intent: None,
            });
            Ok(Plan::Append(d))
        })
        .unwrap();
        let s = Store::open(s.vault.root()).unwrap();
        assert_eq!(s.object(&secret).unwrap_err().code, "erased");
        let err = capture(&s, b"secret").unwrap_err();
        assert_eq!(err.code, "erased", "erased bytes are not re-imported");
        assert!(s.record(&target.record).is_ok());
    }

    #[test]
    fn a_transaction_sees_head_and_may_append_nothing() {
        let (_t, s, g) = fresh("txn");
        let none = append::<Error, _>(&s, |t| {
            assert_eq!(t.head(), &g);
            assert_eq!(t.head_record().kind, Kind::Genesis);
            assert!(t.erasures().targets.is_empty());
            let id = t.put_json(&serde_json::json!({"schema": "histor.test.v1"}))?;
            assert_eq!(t.read_object(&id)?, b"{\"schema\":\"histor.test.v1\"}\n");
            Ok(Plan::Nothing)
        })
        .unwrap();
        assert_eq!(none, None);
        assert_eq!(s.head().unwrap(), g);
        assert_eq!(s.scope_id().unwrap().hex(), "7".repeat(32));
    }

    #[test]
    fn check_reports_a_broken_chain() {
        let (_t, s, g) = fresh("check");
        let a = capture(&s, b"x").unwrap().unwrap();
        let (chain, findings) = check(&s.vault, &a.record, None);
        assert_eq!(chain.len(), 2);
        assert!(findings.is_empty());
        fs::remove_file(records::path(&s.vault, &g)).unwrap();
        let (_, findings) = check(&s.vault, &a.record, None);
        assert_eq!(findings[0].code, "parent_missing");
    }
}
