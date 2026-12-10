//! Records: `{schema, scope, seq, parent, kind, work, policy, tree, body,
//! objects, erasure}` in canonical bytes at `records/sha256/<2>/<62>.json`,
//! their kinds, genesis, the erasure header and shape validation.
//! §FS-records §AR-store

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::canonical;
use super::vault::Vault;
use crate::model::ids::{hex, ObjectId, RecordId, ScopeId, WorkId};
use crate::model::trees::parse_decimal;

pub const RECORD_SCHEMA: &str = "histor.record.v1";

/// The record kinds. §FS-records.2
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Genesis,
    Bind,
    Capture,
    Observe,
    Declare,
    Loss,
    EraseIntent,
    EraseComplete,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Genesis,
        Kind::Bind,
        Kind::Capture,
        Kind::Observe,
        Kind::Declare,
        Kind::Loss,
        Kind::EraseIntent,
        Kind::EraseComplete,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Genesis => "genesis",
            Kind::Bind => "bind",
            Kind::Capture => "capture",
            Kind::Observe => "observe",
            Kind::Declare => "declare",
            Kind::Loss => "loss",
            Kind::EraseIntent => "erase-intent",
            Kind::EraseComplete => "erase-complete",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    fn is_erasure(self) -> bool {
        matches!(self, Kind::EraseIntent | Kind::EraseComplete)
    }
}

/// The erasure reason codes. §FS-erase.1 item 2
pub const REASON_CODES: [&str; 4] = [
    "owner_request",
    "secret_exposure",
    "privacy_removal",
    "retention_request",
];

/// `{targets, reason_code, authority_ref, intent}`. §FS-records.6
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErasureHeader {
    pub targets: Vec<ObjectId>,
    pub reason_code: String,
    pub authority_ref: Option<String>,
    /// The `erase-intent` record, in `erase-complete`; `None` in the intent.
    pub intent: Option<RecordId>,
}

/// One record. §FS-records.1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub scope: ScopeId,
    pub seq: u64,
    pub parent: Option<RecordId>,
    pub kind: Kind,
    pub work: Vec<WorkId>,
    pub policy: Option<ObjectId>,
    pub tree: Option<ObjectId>,
    pub body: Option<ObjectId>,
    pub objects: Vec<ObjectId>,
    pub erasure: Option<ErasureHeader>,
}

fn opt<T: ToString>(v: &Option<T>) -> Value {
    v.as_ref().map_or(Value::Null, |x| json!(x.to_string()))
}

fn strings<T: ToString>(v: &[T]) -> Value {
    Value::Array(v.iter().map(|x| json!(x.to_string())).collect())
}

impl Record {
    /// The genesis of a scope: `seq "0"`, no parent, nothing else. §FS-records.3
    pub fn genesis(scope: ScopeId) -> Record {
        Record {
            scope,
            seq: 0,
            parent: None,
            kind: Kind::Genesis,
            work: Vec::new(),
            policy: None,
            tree: None,
            body: None,
            objects: Vec::new(),
            erasure: None,
        }
    }

    /// Whether this record records `work`: it retains a policy, as a `bind`,
    /// `capture` or `loss` does, and names the work in its `work` array. A
    /// `declare`'s or an erasure's `work` array names a work and records
    /// none. §FS-link item 2 §DF-a-work-is-recorded-by-a-policy
    pub fn records(&self, work: &str) -> bool {
        self.policy.is_some() && self.work.iter().any(|w| w.to_string() == work)
    }

    pub fn to_value(&self) -> Value {
        let erasure = self.erasure.as_ref().map_or(Value::Null, |e| {
            json!({
                "targets": strings(&e.targets),
                "reason_code": e.reason_code,
                "authority_ref": e.authority_ref,
                "intent": opt(&e.intent),
            })
        });
        json!({
            "schema": RECORD_SCHEMA,
            "scope": self.scope.hex(),
            "seq": canonical::decimal(self.seq),
            "parent": opt(&self.parent),
            "kind": self.kind.as_str(),
            "work": strings(&self.work),
            "policy": opt(&self.policy),
            "tree": opt(&self.tree),
            "body": opt(&self.body),
            "objects": strings(&self.objects),
            "erasure": erasure,
        })
    }

    /// The canonical bytes and the id they hash to.
    pub fn encode(&self) -> (RecordId, Vec<u8>) {
        let bytes = canonical::to_bytes(&self.to_value()).expect("records serialize");
        (id_of(&bytes), bytes)
    }

    /// Parses and validates a record's shape; any violation is
    /// `record_invalid`. §FS-records.3 item 2 §FS-records.4
    pub fn from_value(v: &Value) -> Result<Record, String> {
        let m = v.as_object().ok_or("a record is a JSON object")?;
        const KEYS: [&str; 11] = [
            "body", "erasure", "kind", "objects", "parent", "policy", "schema", "scope", "seq",
            "tree", "work",
        ];
        if m.len() != KEYS.len() || !KEYS.iter().all(|k| m.contains_key(*k)) {
            return Err(format!("a record has exactly the keys {}", KEYS.join(", ")));
        }
        if m["schema"] != json!(RECORD_SCHEMA) {
            return Err(format!("schema is not {RECORD_SCHEMA}"));
        }
        let scope = m["scope"]
            .as_str()
            .and_then(ScopeId::from_hex)
            .ok_or("scope is 32 lowercase hex digits")?;
        let seq = m["seq"]
            .as_str()
            .and_then(parse_decimal)
            .ok_or("seq is a canonical decimal string")?;
        let kind = m["kind"]
            .as_str()
            .and_then(Kind::parse)
            .ok_or("unknown record kind")?;
        let parent = typed(&m["parent"], RecordId::parse, "parent")?;
        let policy = typed(&m["policy"], ObjectId::parse, "policy")?;
        let tree = typed(&m["tree"], ObjectId::parse, "tree")?;
        let body = typed(&m["body"], ObjectId::parse, "body")?;
        let work = sorted_unique(&m["work"], WorkId::parse, "work")?;
        let objects = sorted_unique(&m["objects"], ObjectId::parse, "objects")?;
        let erasure = match &m["erasure"] {
            Value::Null => None,
            e => Some(erasure_header(e)?),
        };
        let r = Record {
            scope,
            seq,
            parent,
            kind,
            work,
            policy,
            tree,
            body,
            objects,
            erasure,
        };
        r.check_links()?;
        Ok(r)
    }

    fn check_links(&self) -> Result<(), String> {
        if self.kind == Kind::Genesis {
            let empty = self.seq == 0
                && self.parent.is_none()
                && self.policy.is_none()
                && self.tree.is_none()
                && self.body.is_none()
                && self.erasure.is_none()
                && self.work.is_empty()
                && self.objects.is_empty();
            if !empty {
                return Err("genesis has seq \"0\", no parent and nothing else".into());
            }
            return Ok(());
        }
        if self.seq == 0 || self.parent.is_none() {
            return Err("every record after genesis has one parent and seq > 0".into());
        }
        for id in [&self.policy, &self.tree, &self.body].into_iter().flatten() {
            if self.objects.binary_search(id).is_err() {
                return Err(format!("{id} is missing from objects"));
            }
        }
        match (&self.erasure, self.kind) {
            (None, k) if !k.is_erasure() => Ok(()),
            (Some(e), Kind::EraseIntent) if e.intent.is_none() => Ok(()),
            (Some(e), Kind::EraseComplete) if e.intent.is_some() => Ok(()),
            _ => Err("only erase-intent and erase-complete carry an erasure header".into()),
        }
    }
}

fn typed<T>(v: &Value, parse: fn(&str) -> Option<T>, what: &str) -> Result<Option<T>, String> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => parse(s)
            .map(Some)
            .ok_or(format!("{what} is not a typed id")),
        _ => Err(format!("{what} is a typed id or null")),
    }
}

/// Arrays are sorted and unique. §FS-records.4
fn sorted_unique<T: Ord>(
    v: &Value,
    parse: fn(&str) -> Option<T>,
    what: &str,
) -> Result<Vec<T>, String> {
    let items = v.as_array().ok_or(format!("{what} is an array"))?;
    let out: Vec<T> = items
        .iter()
        .map(|i| {
            i.as_str()
                .and_then(parse)
                .ok_or(format!("{what} holds typed ids"))
        })
        .collect::<Result<_, _>>()?;
    if out.windows(2).any(|w| w[0] >= w[1]) {
        return Err(format!("{what} is not sorted and unique"));
    }
    Ok(out)
}

/// An erasure header: exactly its four keys, so another key in the place of
/// one, `intent` included, is invalid rather than read as null. Admission
/// reads headers through here too. §FS-records.6 §FS-verify.2 item 1
fn erasure_header(v: &Value) -> Result<ErasureHeader, String> {
    const KEYS: [&str; 4] = ["targets", "reason_code", "authority_ref", "intent"];
    let m = v.as_object().ok_or("erasure is an object or null")?;
    if m.len() != KEYS.len() || !KEYS.iter().all(|k| m.contains_key(*k)) {
        return Err("erasure is {targets, reason_code, authority_ref, intent}".into());
    }
    let targets = sorted_unique(
        m.get("targets").unwrap_or(&Value::Null),
        ObjectId::parse,
        "targets",
    )?;
    let reason_code = m
        .get("reason_code")
        .and_then(Value::as_str)
        .filter(|c| REASON_CODES.contains(c))
        .ok_or("unknown reason_code")?
        .to_string();
    let authority_ref = match m.get("authority_ref") {
        Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        _ => return Err("authority_ref is a string or null".into()),
    };
    let intent = typed(
        m.get("intent").unwrap_or(&Value::Null),
        RecordId::parse,
        "intent",
    )?;
    if targets.is_empty() {
        return Err("an erasure names its targets".into());
    }
    Ok(ErasureHeader {
        targets,
        reason_code,
        authority_ref,
        intent,
    })
}

/// The id of record bytes: the SHA-256 of the file. §FS-vault.2
pub fn id_of(bytes: &[u8]) -> RecordId {
    RecordId::from_hex(&hex(&Sha256::digest(bytes))).expect("a digest is 64 hex digits")
}

/// `records/sha256/<2>/<62>.json`.
pub fn path(vault: &Vault, id: &RecordId) -> PathBuf {
    let h = id.hex();
    vault
        .records()
        .join(&h[..2])
        .join(format!("{}.json", &h[2..]))
}

/// Reads one record and checks it: its bytes hash to its name, are canonical
/// and well shaped. Errors carry a verify finding code.
/// §FS-verify.2 item 1
pub fn read(vault: &Vault, id: &RecordId) -> Result<(Record, Vec<u8>), (&'static str, String)> {
    let p = path(vault, id);
    let bytes = fs::read(&p).map_err(|e| ("record_missing", format!("{id}: {e}")))?;
    Ok((parse_checked(id, &bytes)?, bytes))
}

/// [`read`]'s checks on bytes the caller read through one descriptor, such
/// as one the safe opener judged. §FS-verify.2 item 1 §FS-replica.9 item 2
pub fn parse_checked(id: &RecordId, bytes: &[u8]) -> Result<Record, (&'static str, String)> {
    if &id_of(bytes) != id {
        return Err((
            "record_hash_mismatch",
            format!("{id}: bytes do not hash to the name"),
        ));
    }
    let v = canonical::parse(bytes).map_err(|d| ("record_noncanonical", format!("{id}: {d}")))?;
    Record::from_value(&v).map_err(|d| ("record_invalid", format!("{id}: {d}")))
}

/// Every record file name in the store, as ids.
pub fn list(vault: &Vault) -> Vec<RecordId> {
    let mut out: Vec<RecordId> = super::objects::fanout(&vault.records(), ".json")
        .iter()
        .filter_map(|h| RecordId::from_hex(h))
        .collect();
    out.sort();
    out
}

/// A record's fields as a JSON map, for text display.
pub fn display_map(id: &RecordId, r: &Record) -> Map<String, Value> {
    let mut m = r.to_value().as_object().cloned().unwrap_or_default();
    m.insert("record".into(), json!(id.to_string()));
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> ScopeId {
        ScopeId::from_hex(&"5".repeat(32)).unwrap()
    }

    fn oid(c: char) -> ObjectId {
        ObjectId::from_hex(&c.to_string().repeat(64)).unwrap()
    }

    fn later() -> Record {
        let (g, _) = Record::genesis(scope()).encode();
        Record {
            seq: 1,
            parent: Some(g),
            kind: Kind::Capture,
            tree: Some(oid('a')),
            objects: vec![oid('a'), oid('b')],
            ..Record::genesis(scope())
        }
    }

    #[test]
    fn genesis_is_canonical_and_round_trips() {
        let g = Record::genesis(scope());
        let (_, bytes) = g.encode();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(
            text,
            format!(
                "{{\"body\":null,\"erasure\":null,\"kind\":\"genesis\",\"objects\":[],\"parent\":null,\"policy\":null,\"schema\":\"histor.record.v1\",\"scope\":\"{}\",\"seq\":\"0\",\"tree\":null,\"work\":[]}}\n",
                "5".repeat(32)
            )
        );
        let v = canonical::parse(&bytes).unwrap();
        assert_eq!(Record::from_value(&v).unwrap(), g);
    }

    #[test]
    fn later_records_round_trip() {
        let r = later();
        assert_eq!(Record::from_value(&r.to_value()).unwrap(), r);
    }

    #[test]
    fn shape_violations_are_invalid() {
        let bad = |f: &dyn Fn(&mut Value)| {
            let mut v = later().to_value();
            f(&mut v);
            Record::from_value(&v).expect_err("invalid")
        };
        bad(&|v| v["seq"] = json!("01"));
        bad(&|v| v["seq"] = json!(1));
        bad(&|v| v["parent"] = Value::Null);
        bad(&|v| v["kind"] = json!("merge"));
        bad(&|v| v["objects"] = json!([oid('b').to_string(), oid('a').to_string()]));
        bad(&|v| v["objects"] = json!([oid('b').to_string()]));
        bad(&|v| v["parent"] = json!(["record:x", "record:y"]));
        bad(&|v| v["extra"] = json!(1));
        bad(&|v| v["kind"] = json!("genesis"));
        bad(&|v| v["kind"] = json!("erase-intent"));
        bad(&|v| v["schema"] = json!("histor.record.v2"));
        let mut g = Record::genesis(scope()).to_value();
        g["work"] = json!([format!("histor:v1:{}", "1".repeat(32))]);
        assert!(Record::from_value(&g).is_err());
    }

    #[test]
    fn erasure_headers_belong_to_erasure_records() {
        let mut r = later();
        r.kind = Kind::EraseIntent;
        r.erasure = Some(ErasureHeader {
            targets: vec![oid('c')],
            reason_code: "owner_request".into(),
            authority_ref: None,
            intent: None,
        });
        assert_eq!(Record::from_value(&r.to_value()).unwrap(), r);
        r.kind = Kind::EraseComplete;
        assert!(
            Record::from_value(&r.to_value()).is_err(),
            "complete names its intent"
        );
    }

    /// §FS-records.6: a header has exactly its four keys; another key in the
    /// place of one is invalid, never read as that key being null.
    #[test]
    fn an_erasure_header_has_exactly_its_keys() {
        let mut r = later();
        r.kind = Kind::EraseIntent;
        r.erasure = Some(ErasureHeader {
            targets: vec![oid('c')],
            reason_code: "owner_request".into(),
            authority_ref: None,
            intent: None,
        });
        let v = r.to_value();
        for key in ["targets", "reason_code", "authority_ref", "intent"] {
            let mut bad = v.clone();
            let h = bad["erasure"].as_object_mut().unwrap();
            let held = h.remove(key).unwrap();
            h.insert("zzz".into(), held);
            assert!(Record::from_value(&bad).is_err(), "{key}");
        }
    }
}
