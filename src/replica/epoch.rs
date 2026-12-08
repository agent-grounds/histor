//! The epoch control record, `histor.epoch.v1`, and home's check of the
//! live epoch's before any state frame: read through the file guard,
//! verified with the pinned `control_verifier`, read again unchanged, and
//! bound to the enrolled scope and epoch, and, while the live epoch's vault
//! holds no record past genesis, its carried set held against the previous
//! control and every earlier epoch vault of the scope. A missing or invalid
//! control is `epoch_control_invalid`, never a fall back to the chain alone.
//! §FS-replica.11 items 1-2

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{json, Value};

use super::enroll::{Receiver, Row};
use super::guard::{self, Of, Process};
use super::layout;
use super::proto::{
    epoch, fields, list, object_id, opt, parse, record_id, scope_id, Decoded, Head, Malformed,
};
use super::state_frame::{Relayed, SIG_CAP, STATEMENT_CAP};
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::store::records::{self, Record};
use crate::store::vault::Vault;
use crate::store::withheld::Withheld;
use crate::store::{canonical, chain, Store};
use crate::witness::verifier::{self, Auth, Env};

pub const SCHEMA: &str = "histor.epoch.v1";

/// The most ids each of `rejected` and `carried` holds: bounded by the
/// record's 512 KiB cap before it is parsed.
const MAX_SET: usize = 1 << 14;

/// `histor.epoch.v1`. §FS-replica.11 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub scope: ScopeId,
    pub old_epoch: Option<u64>,
    pub old_head: Option<Head>,
    pub receipted: Option<Head>,
    pub corrected: Option<Head>,
    pub epoch: u64,
    /// The new epoch's witness endpoint: 1 to 255 of `[A-Za-z0-9._-]`.
    pub endpoint: String,
    pub rejected: BTreeSet<RecordId>,
    pub carried: BTreeSet<ObjectId>,
}

impl Control {
    pub fn to_value(&self) -> Value {
        let head = |h: &Option<Head>| h.as_ref().map(Head::to_value);
        json!({
            "schema": SCHEMA,
            "scope": self.scope.hex(),
            "old_epoch": self.old_epoch.map(canonical::decimal),
            "old_head": head(&self.old_head),
            "receipted": head(&self.receipted),
            "corrected": head(&self.corrected),
            "epoch": canonical::decimal(self.epoch),
            "endpoint": self.endpoint,
            "rejected": self.rejected.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "carried": self.carried.iter().map(ToString::to_string).collect::<Vec<_>>(),
        })
    }

    /// Decodes a control record's canonical bytes: exactly its fields,
    /// sorted sets, and epoch 1's with no epoch before it, whose carried set
    /// a re-enrolled package may still name. §FS-replica.11 item 1
    pub fn from_bytes(bytes: &[u8]) -> Decoded<Control> {
        let v = parse(bytes)?;
        let keys = [
            "schema",
            "scope",
            "old_epoch",
            "old_head",
            "receipted",
            "corrected",
            "epoch",
            "endpoint",
            "rejected",
            "carried",
        ];
        let m = fields(&v, &keys)?;
        if m["schema"].as_str() != Some(SCHEMA) {
            return Err(Malformed("not histor.epoch.v1"));
        }
        let endpoint = m["endpoint"].as_str().filter(|s| {
            (1..=255).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        });
        let rejected = list(&m["rejected"], MAX_SET, record_id)?;
        let carried = list(&m["carried"], MAX_SET, object_id)?;
        if !rejected.windows(2).all(|w| w[0] < w[1]) || !carried.windows(2).all(|w| w[0] < w[1]) {
            return Err(Malformed("rejected or carried is not sorted and distinct"));
        }
        let c = Control {
            scope: scope_id(&m["scope"])?,
            old_epoch: opt(&m["old_epoch"], epoch)?,
            old_head: opt(&m["old_head"], Head::from_value)?,
            receipted: opt(&m["receipted"], Head::from_value)?,
            corrected: opt(&m["corrected"], Head::from_value)?,
            epoch: epoch(&m["epoch"])?,
            endpoint: endpoint
                .ok_or(Malformed(
                    "an endpoint that is not 1 to 255 of [A-Za-z0-9._-]",
                ))?
                .to_string(),
            rejected: rejected.into_iter().collect(),
            carried: carried.into_iter().collect(),
        };
        let first = c.old_epoch.is_none()
            && c.old_head.is_none()
            && c.receipted.is_none()
            && c.corrected.is_none()
            && c.rejected.is_empty();
        match c.epoch != 1 || first {
            true => Ok(c),
            false => Err(Malformed("epoch 1's control names an earlier epoch")),
        }
    }
}

/// A live epoch's control home could not accept: `epoch_control_invalid`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

/// Checks the live epoch's control of `row`, in `control`: the record and
/// its signature through the file guard, the pinned verifier on the
/// record's path in home's fixed environment, both read again and
/// unchanged, then the record bound to the row's scope and epoch. It
/// returns the record and the bytes to relay. §FS-replica.11 item 2
/// §FS-replica.3 item 6 §FS-replica.2 item 4
pub fn check(control: &Path, row: &Row, p: &Process) -> Result<(Control, Relayed), Invalid> {
    check_at(control, row, row.epoch, p)
}

/// [`check`] of `row`'s control of `epoch`.
fn check_at(
    control: &Path,
    row: &Row,
    epoch: u64,
    p: &Process,
) -> Result<(Control, Relayed), Invalid> {
    let path = layout::control_epoch(control, &row.id, epoch);
    let read = || -> Result<Relayed, Invalid> {
        let file = |f: &Path, cap: usize| {
            guard::read(f, cap as u64, Of::Control, p).map_err(|r| Invalid(r.0))
        };
        Ok(Relayed {
            statement: file(&path, STATEMENT_CAP)?,
            sig: file(&layout::sig(&path), SIG_CAP)?,
        })
    };
    let before = read()?;
    match verifier::run(&row.control_verifier, &path, Env::Fixed) {
        Auth::Accepted => {}
        Auth::Rejected => return Err(Invalid("the control verifier rejected its signature")),
        Auth::NotRun => return Err(Invalid("the control verifier never ran")),
    }
    if read()? != before {
        return Err(Invalid("it changed while it was verified"));
    }
    let c = Control::from_bytes(&before.statement).map_err(|m| Invalid(m.0))?;
    if c.scope != row.id || c.epoch != epoch {
        return Err(Invalid("it names another scope or epoch"));
    }
    Ok((c, before))
}

/// Whether a vault with no `HEAD` holds no record but its genesis, what a
/// first commit that crashed or was refused leaves; `None` when its records
/// cannot be listed. §FS-replica.11 item 2 §FS-replica.6 item 7
fn at_most_genesis(v: &Vault, scope: &ScopeId) -> Option<bool> {
    let (genesis, _) = Record::genesis(scope.clone()).encode();
    let genesis = records::path(v, &genesis);
    let shards = match std::fs::read_dir(v.records()) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(true),
        r => r.ok()?,
    };
    for shard in shards {
        for f in std::fs::read_dir(shard.ok()?.path()).ok()? {
            if f.ok()?.path() != genesis {
                return Some(false);
            }
        }
    }
    Some(true)
}

/// Holds the live control `c` of `row`'s epoch N to its carried set, while
/// the epoch's vault holds no record past genesis: it must hold the carried
/// set of epoch N-1's control, checked as the live one is, and every
/// erase-intent target of every epoch vault of the scope in the tree below
/// N, the suspect home-only suffix included, each read without its lock.
/// A previous control home cannot check, or an earlier chain it cannot
/// read, fails closed: a vault with no `HEAD` is empty only while it holds
/// at most its genesis. §FS-replica.11 item 2
pub fn covers(entry: &Receiver, row: &Row, c: &Control, p: &Process) -> Result<(), Invalid> {
    let live = layout::vault(&entry.tree, &row.id, row.epoch);
    let past_genesis = || -> Option<bool> {
        let store = Store::open(&live).ok()?;
        Some(store.record(&store.head().ok()?).ok()?.seq > 0)
    };
    if row.epoch == 1 || (Vault::exists(&live) && past_genesis() == Some(true)) {
        return Ok(());
    }
    let (previous, _) = check_at(&entry.control, row, row.epoch - 1, p)?;
    let lacks = || Invalid("its carried set lacks a target an earlier epoch erased");
    if !previous.carried.is_subset(&c.carried) {
        return Err(lacks());
    }
    let unreadable = || Invalid("an earlier epoch's chain could not be read");
    for e in std::fs::read_dir(&entry.tree).map_err(|_| unreadable())? {
        let name = e.map_err(|_| unreadable())?.file_name();
        let earlier = name.to_str().and_then(layout::parse_epoch_name);
        let Some((_, k)) = earlier.filter(|(id, k)| *id == row.id && *k < row.epoch) else {
            continue;
        };
        let vault = layout::vault(&entry.tree, &row.id, k);
        if chain::head_absent(&Vault::at(&vault)) {
            match at_most_genesis(&Vault::at(&vault), &row.id) {
                Some(true) => continue,
                _ => return Err(unreadable()),
            }
        }
        let store = Store::open(&vault).map_err(|_| unreadable())?;
        let head = store.head().map_err(|_| unreadable())?;
        let e = chain::erasures(&store.vault, &head, &Withheld::default());
        if !e.map_err(|_| unreadable())?.targets.is_subset(&c.carried) {
            return Err(lacks());
        }
    }
    Ok(())
}
