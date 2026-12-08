//! The payloads of `histor.replica.v1`, decoded strictly: exactly the
//! frame's fields, typed full ids, canonical decimal strings, bounded
//! counts, and no free-text field. A refusal to decode names no byte of
//! the payload. The hello is in `hello.rs`, the state frame in `state_frame.rs`.
//! §FS-replica.4 item 1 §FS-replica.14 item 4

use serde_json::{json, Map, Value};

use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::model::trees::parse_decimal;
use crate::store::{canonical, FAILING, INFORMATIONAL};

/// The wire's schema. §FS-replica.4 item 2
pub const SCHEMA: &str = "histor.replica.v1";

/// The one protocol version accepted. §FS-replica.4 item 6
pub const PROTOCOL: u64 = 1;

/// The most ids in a need page or a repair list. §FS-replica.13 item 4
pub const MAX_IDS: usize = 4096;

/// The replica's own error codes, all exit 1. §FS-replica.14 item 1
pub const REPLICA_CODES: [&str; 16] = [
    "replica_behind",
    "replica_diverged",
    "replica_home_regressed",
    "replica_refused",
    "origin_rewritten",
    "transport_failed",
    "protocol_unsupported",
    "protocol_violation",
    "policy_unpinned",
    "budget_exceeded",
    "unit_too_large",
    "epoch_control_invalid",
    "epoch_unaccepted",
    "record_rejected",
    "home_suspended",
    "origin_file_refused",
];

/// The codes the replica reuses besides verify findings. §FS-replica.14 item 2
const REUSED: [&str; 9] = [
    "usage",
    "scope_forbidden",
    "scope_unknown",
    "identity_conflict",
    "bytes_missing",
    "disk_full",
    "lock_failed",
    "io_failed",
    "selector_invalid",
];

/// A payload that does not decode, with a fixed reason: never a byte of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed(pub &'static str);

pub type Decoded<T> = Result<T, Malformed>;

/// Parses a control payload, which must be canonical JSON.
/// §FS-replica.4 item 1 §FS-canonical-json.5
pub fn parse(payload: &[u8]) -> Decoded<Value> {
    canonical::parse(payload).map_err(|_| Malformed("a payload that is not canonical JSON"))
}

/// The fields of an object payload, which must be exactly `keys`.
pub fn fields<'a>(v: &'a Value, keys: &[&str]) -> Decoded<&'a Map<String, Value>> {
    let m = v
        .as_object()
        .ok_or(Malformed("a payload that is not an object"))?;
    if m.len() != keys.len() || keys.iter().any(|k| !m.contains_key(*k)) {
        return Err(Malformed("fields other than the frame's"));
    }
    Ok(m)
}

/// A canonical decimal string. §FS-canonical-json.3
pub fn decimal(v: &Value) -> Decoded<u64> {
    v.as_str()
        .and_then(parse_decimal)
        .ok_or(Malformed("a count that is not a canonical decimal string"))
}

/// An epoch id: a canonical decimal string of at least 1. §FS-replica.4 item 1
pub fn epoch(v: &Value) -> Decoded<u64> {
    match decimal(v)? {
        0 => Err(Malformed("epoch 0")),
        n => Ok(n),
    }
}

pub fn scope_id(v: &Value) -> Decoded<ScopeId> {
    v.as_str()
        .and_then(ScopeId::from_hex)
        .ok_or(Malformed("not a 32-hex scope id"))
}

pub fn record_id(v: &Value) -> Decoded<RecordId> {
    v.as_str()
        .and_then(RecordId::parse)
        .ok_or(Malformed("not a record id"))
}

pub fn object_id(v: &Value) -> Decoded<ObjectId> {
    v.as_str()
        .and_then(ObjectId::parse)
        .ok_or(Malformed("not an object id"))
}

/// `null` or what `f` decodes.
pub fn opt<T>(v: &Value, f: impl Fn(&Value) -> Decoded<T>) -> Decoded<Option<T>> {
    match v {
        Value::Null => Ok(None),
        v => f(v).map(Some),
    }
}

/// A list of at most `max` items, each decoded by `f`.
pub fn list<T>(v: &Value, max: usize, f: impl Fn(&Value) -> Decoded<T>) -> Decoded<Vec<T>> {
    let items = v.as_array().ok_or(Malformed("not a list"))?;
    if items.len() > max {
        return Err(Malformed("a list over its bound"));
    }
    items.iter().map(f).collect()
}

/// A head, `{seq, head}`: a record's `seq` and id. §FS-replica.4 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub seq: u64,
    pub head: RecordId,
}

impl Head {
    pub fn to_value(&self) -> Value {
        json!({"seq": canonical::decimal(self.seq), "head": self.head.to_string()})
    }

    pub fn from_value(v: &Value) -> Decoded<Head> {
        let m = fields(v, &["seq", "head"])?;
        Ok(Head {
            seq: decimal(&m["seq"])?,
            head: record_id(&m["head"])?,
        })
    }
}

/// An error code on the wire. One the reader does not know is judged by its
/// form alone and kept as `Unknown`, never as its text. §FS-replica.4 item 1
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    Known(&'static str),
    Unknown,
}

impl Code {
    /// Every code a replica frame may carry: the replica's, the reused ones
    /// and verify's findings. §FS-replica.14 items 1-2
    fn known(s: &str) -> Option<&'static str> {
        REPLICA_CODES
            .iter()
            .chain(&REUSED)
            .chain(&FAILING)
            .chain(&INFORMATIONAL)
            .find(|c| **c == s)
            .copied()
    }

    /// A code home sends. It must be one the wire knows.
    pub fn of(code: &'static str) -> Code {
        debug_assert!(Code::known(code).is_some(), "no wire code {code}");
        Code::Known(code)
    }

    /// The code as it is reported: an unknown one, which home never sends,
    /// as the `replica_refused` the sender reports it as. §FS-replica.9 item 5
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Known(c) => c,
            Code::Unknown => "replica_refused",
        }
    }

    pub fn to_value(self) -> Value {
        Value::from(self.as_str())
    }

    pub fn from_value(v: &Value) -> Decoded<Code> {
        let s = v.as_str().ok_or(Malformed("a code that is not a string"))?;
        let form =
            (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
        match (form, Code::known(s)) {
            (false, _) => Err(Malformed("a code that is not 1 to 64 of [a-z_]")),
            (true, Some(c)) => Ok(Code::Known(c)),
            (true, None) => Ok(Code::Unknown),
        }
    }
}

/// Which limit a `unit_too_large` crossed. §FS-replica.5 item 4
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Record,
    Object,
    Unit,
}

impl Limit {
    pub fn as_str(self) -> &'static str {
        match self {
            Limit::Record => "record",
            Limit::Object => "object",
            Limit::Unit => "unit",
        }
    }
}

/// A refusal's one typed detail. §FS-replica.4 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    Limit(Limit),
    /// The offered policy id of a `policy_unpinned`.
    Policy(ObjectId),
    Record(RecordId),
    Object(ObjectId),
}

impl Detail {
    pub fn to_value(&self) -> Value {
        match self {
            Detail::Limit(l) => json!({"limit": l.as_str()}),
            Detail::Policy(p) => json!({"policy": p.to_string()}),
            Detail::Record(r) => json!({"record": r.to_string()}),
            Detail::Object(o) => json!({"object": o.to_string()}),
        }
    }

    pub fn from_value(v: &Value) -> Decoded<Detail> {
        let m = v.as_object().filter(|m| m.len() == 1);
        let (k, v) = m
            .and_then(|m| m.iter().next())
            .ok_or(Malformed("a detail of other than one field"))?;
        match k.as_str() {
            "limit" => [Limit::Record, Limit::Object, Limit::Unit]
                .into_iter()
                .find(|l| v.as_str() == Some(l.as_str()))
                .map(Detail::Limit)
                .ok_or(Malformed("an unknown limit")),
            "policy" => object_id(v).map(Detail::Policy),
            "record" => record_id(v).map(Detail::Record),
            "object" => object_id(v).map(Detail::Object),
            _ => Err(Malformed("an unknown detail")),
        }
    }
}

/// `refused`, `{scope, code, detail}`: a null `scope` ends the session.
/// §FS-replica.4 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub scope: Option<ScopeId>,
    pub code: Code,
    pub detail: Option<Detail>,
}

impl Refused {
    /// A refusal that ends the session, with no detail.
    pub fn session(code: &'static str) -> Refused {
        Refused {
            scope: None,
            code: Code::of(code),
            detail: None,
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "scope": self.scope.as_ref().map(ScopeId::hex),
            "code": self.code.to_value(),
            "detail": self.detail.as_ref().map(Detail::to_value),
        })
    }

    pub fn from_value(v: &Value) -> Decoded<Refused> {
        let m = fields(v, &["scope", "code", "detail"])?;
        Ok(Refused {
            scope: opt(&m["scope"], scope_id)?,
            code: Code::from_value(&m["code"])?,
            detail: opt(&m["detail"], Detail::from_value)?,
        })
    }
}

/// `need`, `{ids}`: at most 4096 strictly sorted object ids; an empty page
/// ends the requests. §FS-replica.4 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub ids: Vec<ObjectId>,
}

impl Need {
    pub fn to_value(&self) -> Value {
        json!({"ids": self.ids.iter().map(ToString::to_string).collect::<Vec<_>>()})
    }

    pub fn from_value(v: &Value) -> Decoded<Need> {
        let ids = list(&fields(v, &["ids"])?["ids"], MAX_IDS, object_id)?;
        match ids.windows(2).all(|w| w[0] < w[1]) {
            true => Ok(Need { ids }),
            false => Err(Malformed("need ids that are not strictly sorted")),
        }
    }
}

/// `object`, `{id, size}`, which data frames follow, and `gone`, `{id}`.
/// §FS-replica.4 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub id: ObjectId,
    /// The object's size; `None` for `gone`.
    pub size: Option<u64>,
}

impl Object {
    pub fn to_value(&self) -> Value {
        match self.size {
            Some(n) => json!({"id": self.id.to_string(), "size": canonical::decimal(n)}),
            None => json!({"id": self.id.to_string()}),
        }
    }

    pub fn header(v: &Value) -> Decoded<Object> {
        let m = fields(v, &["id", "size"])?;
        Ok(Object {
            id: object_id(&m["id"])?,
            size: Some(decimal(&m["size"])?),
        })
    }

    pub fn gone(v: &Value) -> Decoded<Object> {
        Ok(Object {
            id: object_id(&fields(v, &["id"])?["id"])?,
            size: None,
        })
    }
}

/// `receipt`, `{scope, epoch, head}`, and `abort`, `{scope}`: a scope, its
/// epoch and the unit's new head where the frame has them.
/// §FS-replica.4 item 1 §FS-replica.5 item 5
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub scope: ScopeId,
    pub epoch: u64,
    pub head: Head,
}

impl Receipt {
    pub fn to_value(&self) -> Value {
        json!({
            "scope": self.scope.hex(),
            "epoch": canonical::decimal(self.epoch),
            "head": self.head.to_value(),
        })
    }

    pub fn from_value(v: &Value) -> Decoded<Receipt> {
        let m = fields(v, &["scope", "epoch", "head"])?;
        Ok(Receipt {
            scope: scope_id(&m["scope"])?,
            epoch: epoch(&m["epoch"])?,
            head: Head::from_value(&m["head"])?,
        })
    }
}

/// The scope an `abort` names. §FS-replica.4 item 1
pub fn abort(scope: &ScopeId) -> Value {
    json!({"scope": scope.hex()})
}

pub fn abort_scope(v: &Value) -> Decoded<ScopeId> {
    scope_id(&fields(v, &["scope"])?["scope"])
}

/// The payload `{}` of `commit`, `next` and `bye`. §FS-replica.4 item 1
pub fn empty() -> Value {
    json!({})
}

pub fn is_empty(v: &Value) -> Decoded<()> {
    fields(v, &[]).map(drop)
}
