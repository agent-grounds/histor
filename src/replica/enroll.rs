//! The enrollment, `histor.home.v1`: one `[[receiver]]` entry per
//! (machine, organization), with its paths, its finite limits and the scope
//! rows the owner pins. The site writes it and home only reads it, through
//! the file guard. §FS-replica.2

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::guard::{self, Of, Process};
use crate::model::ids::{ObjectId, ScopeId};
use crate::witness::verifier;

pub const SCHEMA: &str = "histor.home.v1";

/// Where the enrollment is unless `--enrollment` names another. §FS-replica.2 item 1
pub const DEFAULT_PATH: &str = "/etc/histor/home.toml";

/// The enrollment's cap. §FS-replica.2 item 1
pub const CAP: u64 = 1 << 20;

/// An enrollment that cannot be read or is not valid, with a fixed reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

/// The finite limits of one entry. §FS-replica.2 item 3
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_object_bytes: u64,
    pub max_record_bytes: u64,
    pub session_bytes: u64,
    pub day_bytes: u64,
    pub day_records: u64,
}

/// One pinned scope of an entry. §FS-replica.2 item 4
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: ScopeId,
    pub policies: BTreeSet<ObjectId>,
    /// The live epoch.
    pub epoch: u64,
    pub frozen: BTreeSet<u64>,
    /// `<program>@sha256:<64hex>`.
    pub control_verifier: String,
}

/// One `[[receiver]]` entry: one (machine, organization). §FS-replica.2 item 3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receiver {
    pub user: String,
    pub uid: u32,
    pub organization: String,
    pub tree: PathBuf,
    pub incoming: PathBuf,
    pub control: PathBuf,
    pub session_lock: PathBuf,
    pub retired: bool,
    pub limits: Limits,
    pub allow_same_device: bool,
    pub scopes: Vec<Row>,
}

impl Receiver {
    /// The row that pins `id`, if this entry enrolls it.
    pub fn row(&self, id: &ScopeId) -> Option<&Row> {
        self.scopes.iter().find(|r| r.id == *id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enrollment {
    pub receivers: Vec<Receiver>,
}

impl Enrollment {
    /// The entry the connection belongs to: the one whose `uid` is the
    /// process's, unless it is retired. §FS-replica.2 item 5
    pub fn receiver(&self, uid: Option<u32>) -> Option<&Receiver> {
        let uid = uid?;
        self.receivers.iter().find(|r| r.uid == uid && !r.retired)
    }

    /// The retired entry of the process's uid, whose tree's sessions ledger
    /// logs its refusal. §FS-replica.2 item 5
    pub fn retired(&self, uid: Option<u32>) -> Option<&Receiver> {
        let uid = uid?;
        self.receivers.iter().find(|r| r.uid == uid && r.retired)
    }

    /// The entry of the process's uid, retired or not: erase-confirm's,
    /// which no session is. §FS-replica.10 item 2
    pub fn of_uid(&self, uid: Option<u32>) -> Option<&Receiver> {
        let uid = uid?;
        self.receivers.iter().find(|r| r.uid == uid)
    }
}

/// Reads the enrollment at `path` through the file guard and validates it.
/// §FS-replica.2 items 1-2
pub fn load(path: &Path, p: &Process) -> Result<Enrollment, Invalid> {
    let bytes = guard::read(path, CAP, Of::Enrollment, p).map_err(|r| Invalid(r.0))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| Invalid("it is not UTF-8"))?;
    parse(text)
}

/// The keys of a table are exactly `required`, and any of `optional`.
fn keys(
    t: &Table,
    required: &[&str],
    optional: &[&str],
    what: &'static str,
) -> Result<(), Invalid> {
    let known = t
        .keys()
        .all(|k| required.contains(&k.as_str()) || optional.contains(&k.as_str()));
    let present = required.iter().all(|k| t.contains_key(*k));
    (known && present).then_some(()).ok_or(Invalid(what))
}

fn tables<'a>(v: Option<&'a Value>, what: &'static str) -> Result<Vec<&'a Table>, Invalid> {
    match v {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|t| t.as_table().ok_or(Invalid(what)))
            .collect(),
        Some(_) => Err(Invalid(what)),
    }
}

fn int(t: &Table, k: &str, min: i64, max: i64, what: &'static str) -> Result<u64, Invalid> {
    match t.get(k) {
        Some(Value::Integer(n)) if (min..=max).contains(n) => Ok(*n as u64),
        _ => Err(Invalid(what)),
    }
}

fn boolean(t: &Table, k: &str, what: &'static str) -> Result<bool, Invalid> {
    t.get(k).and_then(Value::as_bool).ok_or(Invalid(what))
}

fn path(t: &Table, k: &str) -> Result<PathBuf, Invalid> {
    match t.get(k).and_then(Value::as_str).map(PathBuf::from) {
        Some(p) if p.is_absolute() => Ok(p),
        _ => Err(Invalid(
            "tree, incoming, control and session_lock are absolute paths",
        )),
    }
}

fn token(
    t: &Table,
    k: &str,
    max: usize,
    ok: fn(u8) -> bool,
    what: &'static str,
) -> Result<String, Invalid> {
    match t.get(k).and_then(Value::as_str) {
        Some(s) if (1..=max).contains(&s.len()) && s.bytes().all(ok) => Ok(s.to_string()),
        _ => Err(Invalid(what)),
    }
}

/// Parses and validates an enrollment's text. §FS-replica.2 items 1, 3-4
pub fn parse(text: &str) -> Result<Enrollment, Invalid> {
    let t: Table = text.parse().map_err(|_| Invalid("it is not TOML"))?;
    keys(
        &t,
        &["schema", "receiver"],
        &[],
        "the keys are schema and [[receiver]]",
    )?;
    if t["schema"].as_str() != Some(SCHEMA) {
        return Err(Invalid("its schema is not histor.home.v1"));
    }
    let mut receivers = Vec::new();
    for r in tables(t.get("receiver"), "receiver is a list of tables")? {
        receivers.push(receiver(r)?);
    }
    let uids: BTreeSet<u32> = receivers.iter().map(|r| r.uid).collect();
    if uids.len() != receivers.len() {
        return Err(Invalid("two entries name one uid"));
    }
    Ok(Enrollment { receivers })
}

const RECEIVER_KEYS: [&str; 13] = [
    "user",
    "uid",
    "organization",
    "tree",
    "incoming",
    "control",
    "session_lock",
    "retired",
    "max_object_bytes",
    "max_record_bytes",
    "session_bytes",
    "day_bytes",
    "day_records",
];

fn receiver(t: &Table) -> Result<Receiver, Invalid> {
    keys(
        t,
        &RECEIVER_KEYS,
        &["allow_same_device", "scope"],
        "a receiver's keys are missing or unknown",
    )?;
    let limit = |k: &str| int(t, k, 1, i64::MAX, "a limit is not an integer of at least 1");
    let allow_same_device = match t.get("allow_same_device") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or(Invalid("allow_same_device is not a boolean"))?,
    };
    // Only a test build lifts the device check. §FS-replica.3 item 3
    if allow_same_device && !cfg!(feature = "failpoints") {
        return Err(Invalid("a release build refuses allow_same_device = true"));
    }
    let user_byte = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-';
    let org_byte = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    let mut scopes = Vec::new();
    for s in tables(t.get("scope"), "receiver.scope is a list of tables")? {
        let row = row(s)?;
        if scopes.iter().any(|r: &Row| r.id == row.id) {
            return Err(Invalid("two rows of one entry name one scope id"));
        }
        scopes.push(row);
    }
    Ok(Receiver {
        user: token(
            t,
            "user",
            32,
            user_byte,
            "user is not 1 to 32 of [a-z0-9_-]",
        )?,
        uid: int(
            t,
            "uid",
            0,
            i64::from(u32::MAX),
            "uid is not an integer below 2^32",
        )? as u32,
        organization: token(
            t,
            "organization",
            64,
            org_byte,
            "organization is not 1 to 64 of [a-z0-9-]",
        )?,
        tree: path(t, "tree")?,
        incoming: path(t, "incoming")?,
        control: path(t, "control")?,
        session_lock: path(t, "session_lock")?,
        retired: boolean(t, "retired", "retired is not a boolean")?,
        limits: Limits {
            max_object_bytes: limit("max_object_bytes")?,
            max_record_bytes: limit("max_record_bytes")?,
            session_bytes: limit("session_bytes")?,
            day_bytes: limit("day_bytes")?,
            day_records: limit("day_records")?,
        },
        allow_same_device,
        scopes,
    })
}

fn row(t: &Table) -> Result<Row, Invalid> {
    let what = "a scope row's keys are missing or unknown";
    keys(
        t,
        &["id", "policies", "epoch", "frozen", "control_verifier"],
        &[],
        what,
    )?;
    let id = t["id"].as_str().and_then(ScopeId::from_hex);
    let id = id.ok_or(Invalid("a scope id is not 32 lowercase hex"))?;
    let bad_policy = Invalid("policies is not a list of 64-hex object ids");
    let policies = t["policies"].as_array().ok_or(bad_policy)?;
    let policies = policies
        .iter()
        .map(|p| p.as_str().and_then(ObjectId::from_hex).ok_or(bad_policy))
        .collect::<Result<BTreeSet<_>, _>>()?;
    let epoch = int(
        t,
        "epoch",
        1,
        i64::MAX,
        "epoch is not an integer of at least 1",
    )?;
    let bad_frozen = Invalid("frozen is not distinct epochs below the live one");
    let frozen = t["frozen"].as_array().ok_or(bad_frozen)?;
    let frozen: Vec<u64> = frozen
        .iter()
        .map(|n| match n {
            Value::Integer(n) if (1..epoch as i64).contains(n) => Ok(*n as u64),
            _ => Err(bad_frozen),
        })
        .collect::<Result<_, _>>()?;
    let distinct: BTreeSet<u64> = frozen.iter().copied().collect();
    if distinct.len() != frozen.len() {
        return Err(bad_frozen);
    }
    let control_verifier = t["control_verifier"]
        .as_str()
        .filter(|v| verifier::well_formed(v));
    let control_verifier =
        control_verifier.ok_or(Invalid("control_verifier is not <program>@sha256:<64hex>"))?;
    Ok(Row {
        id,
        policies,
        epoch,
        frozen: distinct,
        control_verifier: control_verifier.to_string(),
    })
}
