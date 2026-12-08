//! The sender's configuration, `histor.sender.v1`: a root-installed TOML
//! file naming the organization, the origin's uid, the state directory, the
//! hold, the limits, the two verifier pins and one row per scope. Send and
//! status read their scopes from it alone, never from `HISTOR_SCOPES` or a
//! scope file. §FS-replica.9 item 1 §FS-cli.3 item 5

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::hello::MAX_SCOPES;
use crate::model::ids::ScopeId;
use crate::model::policy::valid_scope_name;
use crate::store::safe::{self, Rule};
use crate::witness::verifier;

pub const SCHEMA: &str = "histor.sender.v1";

/// The configuration's cap. §FS-replica.9 item 1
pub const CAP: u64 = 1 << 20;

/// The shortest hold a configuration may set, and the default. §FS-replica.9 item 1
pub const MIN_HOLD_HOURS: u64 = 24;

/// The longest DURATION read, so a count of seconds never overflows.
/// §FS-replica.1 item 5
const MAX_HOURS: u64 = 1 << 32;

/// A configuration that cannot be read or is not valid, with a fixed reason:
/// `usage`. §FS-replica.9 item 1
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

/// One `[[scope]]` row: the name `--scope` selects, the full id and the
/// origin vault. §FS-replica.9 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub id: ScopeId,
    pub vault: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub organization: String,
    pub origin_uid: u32,
    pub state: PathBuf,
    pub hold_hours: u64,
    pub max_record_bytes: u64,
    pub max_object_bytes: u64,
    pub ack_verifier: String,
    pub control_verifier: String,
    pub scopes: Vec<Row>,
}

impl Config {
    /// The rows a run takes: the one `--scope` names, or every row. `None`
    /// when the name is no row's: `scope_unknown`, exit 2. §FS-cli.3 item 5
    pub fn select(&self, name: Option<&str>) -> Option<Vec<&Row>> {
        match name {
            None => Some(self.scopes.iter().collect()),
            Some(n) => self.scopes.iter().find(|r| r.name == n).map(|r| vec![r]),
        }
    }
}

/// A DURATION: a whole number of hours with the suffix `h`, written without
/// a leading zero; `zero` also takes `0`. §FS-replica.1 item 5
pub fn duration(s: &str, zero: bool) -> Option<u64> {
    if zero && s == "0" {
        return Some(0);
    }
    let digits = s.strip_suffix('h')?;
    let canonical = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !digits.starts_with('0');
    let n: u64 = digits.parse().ok().filter(|_| canonical)?;
    (n <= MAX_HOURS).then_some(n)
}

/// Reads the configuration at `path`: opened `O_NOFOLLOW|O_NONBLOCK`, a
/// regular file by `fstat`, read capped. §FS-replica.9 item 1
pub fn load(path: &Path) -> Result<Config, Invalid> {
    let unreadable = Invalid("it cannot be read as a regular file of at most 1 MiB");
    let (file, _) = safe::open(path, Rule::default()).map_err(|_| unreadable)?;
    let bytes = safe::read_capped(file, CAP).map_err(|_| unreadable)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| Invalid("it is not UTF-8"))?;
    parse(text)
}

const KEYS: [&str; 9] = [
    "schema",
    "organization",
    "origin_uid",
    "state",
    "max_record_bytes",
    "max_object_bytes",
    "ack_verifier",
    "control_verifier",
    "scope",
];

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

fn int(t: &Table, k: &str, min: i64, max: i64, what: &'static str) -> Result<u64, Invalid> {
    match t.get(k) {
        Some(Value::Integer(n)) if (min..=max).contains(n) => Ok(*n as u64),
        _ => Err(Invalid(what)),
    }
}

fn absolute(t: &Table, k: &str, what: &'static str) -> Result<PathBuf, Invalid> {
    match t.get(k).and_then(Value::as_str).map(PathBuf::from) {
        Some(p) if p.is_absolute() => Ok(p),
        _ => Err(Invalid(what)),
    }
}

fn pin(t: &Table, k: &str, what: &'static str) -> Result<String, Invalid> {
    match t.get(k).and_then(Value::as_str) {
        Some(p) if verifier::well_formed(p) => Ok(p.to_string()),
        _ => Err(Invalid(what)),
    }
}

/// Parses and validates a configuration's text. §FS-replica.9 item 1
pub fn parse(text: &str) -> Result<Config, Invalid> {
    let t: Table = text.parse().map_err(|_| Invalid("it is not TOML"))?;
    keys(&t, &KEYS, &["hold"], "a key is missing or unknown")?;
    if t["schema"].as_str() != Some(SCHEMA) {
        return Err(Invalid("its schema is not histor.sender.v1"));
    }
    let organization = match t["organization"].as_str() {
        Some(s)
            if (1..=64).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') =>
        {
            s.to_string()
        }
        _ => return Err(Invalid("organization is not 1 to 64 of [a-z0-9-]")),
    };
    let hold_hours = match t.get("hold") {
        None => MIN_HOLD_HOURS,
        Some(v) => v
            .as_str()
            .and_then(|s| duration(s, false))
            .filter(|h| *h >= MIN_HOLD_HOURS)
            .ok_or(Invalid("hold is not a DURATION of at least 24h"))?,
    };
    let limit = |k: &str| {
        int(
            &t,
            k,
            1,
            i64::MAX,
            "a limit is not an integer of at least 1",
        )
    };
    let rows = match t.get("scope") {
        Some(Value::Array(a)) => a,
        _ => return Err(Invalid("scope is not a list of tables")),
    };
    if rows.is_empty() || rows.len() > MAX_SCOPES {
        return Err(Invalid("it names no scope, or more than 256"));
    }
    let scopes = rows.iter().map(row).collect::<Result<Vec<_>, _>>()?;
    let names: BTreeSet<&str> = scopes.iter().map(|r| r.name.as_str()).collect();
    let ids: BTreeSet<&ScopeId> = scopes.iter().map(|r| &r.id).collect();
    if names.len() != scopes.len() || ids.len() != scopes.len() {
        return Err(Invalid("two rows name one scope name or id"));
    }
    Ok(Config {
        organization,
        origin_uid: int(
            &t,
            "origin_uid",
            0,
            i64::from(u32::MAX),
            "origin_uid is not a uid",
        )? as u32,
        state: absolute(&t, "state", "state is not an absolute path")?,
        hold_hours,
        max_record_bytes: limit("max_record_bytes")?,
        max_object_bytes: limit("max_object_bytes")?,
        ack_verifier: pin(
            &t,
            "ack_verifier",
            "ack_verifier is not <program>@sha256:<64hex>",
        )?,
        control_verifier: pin(
            &t,
            "control_verifier",
            "control_verifier is not <program>@sha256:<64hex>",
        )?,
        scopes,
    })
}

fn row(v: &Value) -> Result<Row, Invalid> {
    let t = v
        .as_table()
        .ok_or(Invalid("scope is not a list of tables"))?;
    keys(
        t,
        &["name", "id", "vault"],
        &[],
        "a scope row's keys are missing or unknown",
    )?;
    let name = t["name"].as_str().filter(|n| valid_scope_name(n));
    let id = t["id"].as_str().and_then(ScopeId::from_hex);
    Ok(Row {
        name: name
            .ok_or(Invalid("a scope name is not a scope name"))?
            .to_string(),
        id: id.ok_or(Invalid("a scope id is not 32 lowercase hex"))?,
        vault: absolute(t, "vault", "a scope's vault is not an absolute path")?,
    })
}
