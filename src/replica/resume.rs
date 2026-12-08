//! The organization's faults and the resume that clears them. A fault the
//! sender can observe and that no scope's own code covers sticks to the
//! organization: a canonical entry appended to `faults.json`, each naming
//! the one before it, whose SHA-256 is its fault id. Only an owner-signed
//! `histor.resume.v1` naming the organization and its last fault id, relayed
//! in the session's first state frame and verified with `control_verifier`,
//! removes the file, for the runs after it. §FS-replica.13 item 6
//! §FS-replica.9 item 6

use std::io;
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::config::Config;
use super::hello::FaultId;
use super::proto::{epoch, fields, opt, parse, scope_id};
use super::state::StateDir;
use super::state_frame::Relayed;
use crate::model::ids::{hex, ScopeId};
use crate::store::canonical;
use crate::witness::verifier::{self, Auth, Env};

pub const SCHEMA: &str = "histor.resume.v1";

/// The file the organization's faults live in while it is sticky.
const FILE: &str = "faults.json";

/// What made a fault. §FS-replica.9 item 6
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// A request from home that §FS-replica.9 item 5 forbids.
    Request,
    /// An acknowledgement whose signature its verifier rejected.
    Ack,
    /// A control record whose signature its verifier rejected, or that
    /// failed its bindings.
    Control,
}

impl Cause {
    const ALL: [Cause; 3] = [Cause::Request, Cause::Ack, Cause::Control];

    pub fn as_str(self) -> &'static str {
        match self {
            Cause::Request => "request",
            Cause::Ack => "ack",
            Cause::Control => "control",
        }
    }

    /// The fault's code. §FS-replica.13 item 6
    pub fn code(self) -> &'static str {
        match self {
            Cause::Control => "epoch_control_invalid",
            Cause::Request | Cause::Ack => "replica_refused",
        }
    }
}

/// One canonical fault entry. §FS-replica.9 item 6
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub organization: String,
    pub cause: Cause,
    pub scope: ScopeId,
    pub epoch: u64,
    pub at: String,
    pub prior: Option<FaultId>,
}

impl Entry {
    pub fn to_value(&self) -> Value {
        json!({
            "organization": self.organization,
            "cause": self.cause.as_str(),
            "scope": self.scope.hex(),
            "epoch": canonical::decimal(self.epoch),
            "at": self.at,
            "prior": self.prior.as_ref().map(|f| f.hex().to_string()),
        })
    }

    fn from_value(v: &Value) -> Option<Entry> {
        let keys = ["organization", "cause", "scope", "epoch", "at", "prior"];
        let m = fields(v, &keys).ok()?;
        let cause = m["cause"].as_str()?;
        let at = m["at"]
            .as_str()
            .filter(|t| canonical::parse_utc(t).is_some())?;
        let prior = opt(&m["prior"], |p| {
            let f = p.as_str().and_then(FaultId::from_hex);
            f.ok_or(super::proto::Malformed("not a fault id"))
        });
        Some(Entry {
            organization: m["organization"].as_str()?.to_string(),
            cause: Cause::ALL.into_iter().find(|c| c.as_str() == cause)?,
            scope: scope_id(&m["scope"]).ok()?,
            epoch: epoch(&m["epoch"]).ok()?,
            at: at.to_string(),
            prior: prior.ok()?,
        })
    }

    /// The fault id: the SHA-256 of the entry's canonical bytes.
    pub fn id(&self) -> FaultId {
        let bytes = canonical::to_bytes(&self.to_value()).expect("an entry serializes");
        FaultId::from_hex(&hex(&Sha256::digest(bytes))).expect("64 hex")
    }
}

/// The organization's fault entries, oldest first; none while it is not
/// sticky.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faults(pub Vec<Entry>);

impl Faults {
    /// Reads `faults.json` strictly, each entry naming the one before it. A
    /// file that cannot be read or decoded is `io_failed`.
    pub fn read(dir: &StateDir) -> Result<Faults, ()> {
        let Some(bytes) = dir.read_root(FILE).map_err(drop)? else {
            return Ok(Faults::default());
        };
        let v = parse(&bytes).map_err(drop)?;
        let items = v.as_array().filter(|a| !a.is_empty()).ok_or(())?;
        let entries: Vec<Entry> = (items.iter().map(Entry::from_value))
            .collect::<Option<_>>()
            .ok_or(())?;
        let mut prior = None;
        for e in &entries {
            if e.prior != prior {
                return Err(());
            }
            prior = Some(e.id());
        }
        Ok(Faults(entries))
    }

    /// The organization's code and fault id, its last entry's, while it is
    /// sticky. §FS-replica.13 item 6
    pub fn sticky(&self) -> Option<(&'static str, FaultId)> {
        self.0.last().map(|e| (e.cause.code(), e.id()))
    }

    /// Records a fault durably, unless an entry with its cause, scope and
    /// epoch is already there. §FS-replica.13 item 6
    pub fn add(
        &mut self,
        dir: &StateDir,
        organization: &str,
        (cause, scope, epoch): (Cause, &ScopeId, u64),
        at: &str,
    ) -> io::Result<()> {
        let same = |e: &Entry| e.cause == cause && &e.scope == scope && e.epoch == epoch;
        if self.0.iter().any(same) {
            return Ok(());
        }
        let entry = Entry {
            organization: organization.to_string(),
            cause,
            scope: scope.clone(),
            epoch,
            at: at.to_string(),
            prior: self.0.last().map(Entry::id),
        };
        let mut next = self.0.clone();
        next.push(entry);
        let v = Value::from(next.iter().map(Entry::to_value).collect::<Vec<_>>());
        let bytes = canonical::to_bytes(&v).map_err(io::Error::other)?;
        dir.write_root(None, FILE, &bytes)?;
        self.0 = next;
        Ok(())
    }
}

/// Decodes `histor.resume.v1`, `{schema, organization, fault}`, strictly.
fn decode(bytes: &[u8]) -> Option<(String, FaultId)> {
    let v = parse(bytes).ok()?;
    let m = fields(&v, &["schema", "organization", "fault"]).ok()?;
    let fault = m["fault"].as_str().and_then(FaultId::from_hex)?;
    (m["schema"] == SCHEMA).then_some(())?;
    Some((m["organization"].as_str()?.to_string(), fault))
}

/// Reads a resume home relayed while the organization is sticky: written
/// privately, verified with `control_verifier` within `limit`, what is left
/// of the session, then held to its shape, this organization and the last
/// fault id. One that passes removes `faults.json` in one durable step;
/// anything else changes nothing and is no fault. Whether it cleared.
/// §FS-replica.13 item 6 §FS-replica.9 item 8
pub fn resume(
    dir: &StateDir,
    config: &Config,
    faults: &mut Faults,
    r: &Relayed,
    limit: Duration,
) -> bool {
    let Some((_, last)) = faults.sticky() else {
        return false;
    };
    let wrote = dir
        .write_root(Some("verify"), "statement.json", &r.statement)
        .and_then(|p| {
            Ok((
                p,
                dir.write_root(Some("verify"), "statement.json.sig", &r.sig)?,
            ))
        });
    let Ok((path, _)) = wrote else {
        return false;
    };
    let auth = verifier::run_within(&config.control_verifier, &path, Env::Inherited, Some(limit));
    if auth != Auth::Accepted {
        return false;
    }
    match decode(&r.statement) {
        Some((org, fault)) if org == config.organization && fault == last => {}
        _ => return false,
    }
    if dir.remove_root(FILE).is_err() {
        return false;
    }
    faults.0.clear();
    true
}
