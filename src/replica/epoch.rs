//! The epoch control record, `histor.epoch.v1`, and home's check of the
//! live epoch's before any state frame: read through the file guard,
//! verified with the pinned `control_verifier`, read again unchanged, and
//! bound to the enrolled scope and epoch. A missing or invalid control is
//! `epoch_control_invalid`, never a fall back to the chain alone. The
//! carried set and the rejected suffix are checked with the recovery
//! epochs. §FS-replica.11 items 1-2

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{json, Value};

use super::enroll::Row;
use super::guard::{self, Of, Process};
use super::layout;
use super::proto::{
    epoch, fields, list, object_id, opt, parse, record_id, scope_id, Decoded, Head, Malformed,
};
use super::state_frame::{Relayed, SIG_CAP, STATEMENT_CAP};
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::store::canonical;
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
    /// sorted sets, and epoch 1's with nothing before it. §FS-replica.11 item 1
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
            && c.rejected.is_empty()
            && c.carried.is_empty();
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
    let path = layout::control_epoch(control, &row.id, row.epoch);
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
    if c.scope != row.id || c.epoch != row.epoch {
        return Err(Invalid("it names another scope or epoch"));
    }
    Ok((c, before))
}
