//! The hello a sender opens with, decoded strictly as `proto.rs` decodes
//! the rest; another protocol's hello is judged before its other fields.
//! §FS-replica.4 items 2 and 6

use std::collections::BTreeSet;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::proto::{
    decimal, epoch, fields, list, opt, parse, record_id, scope_id, Code, Decoded, Head, Malformed,
    PROTOCOL, SCHEMA,
};
use crate::model::ids::{hex, is_lower_hex, RecordId, ScopeId};
use crate::store::canonical;
use crate::store::records::{Kind, RECORD_SCHEMA};

/// The most scopes a hello offers. §FS-replica.13 item 4
pub const MAX_SCOPES: usize = 256;

/// The most acknowledgements a hello echoes. §FS-replica.13 item 4
pub const MAX_ACKED: usize = 1024;

/// A record kind as a hello names it: 1 to 32 of `[a-z-]`. One home does
/// not know is kept by its form, never echoed. §FS-replica.4 item 2
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct KindName(String);

impl KindName {
    pub fn of(kind: Kind) -> KindName {
        KindName(kind.as_str().to_string())
    }

    /// The kind, when home knows it. §FS-replica.4 item 6
    pub fn kind(&self) -> Option<Kind> {
        Kind::parse(&self.0)
    }

    fn from_value(v: &Value) -> Decoded<KindName> {
        let s = v.as_str().filter(|s| {
            (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        });
        s.map(|s| KindName(s.to_string()))
            .ok_or(Malformed("a kind that is not 1 to 32 of [a-z-]"))
    }
}

/// A fault id: the SHA-256 of a fault entry, 64 lowercase hex.
/// §FS-replica.9 item 6
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaultId(String);

impl FaultId {
    pub fn from_hex(h: &str) -> Option<FaultId> {
        (h.len() == 64 && is_lower_hex(h)).then(|| FaultId(h.to_string()))
    }

    pub fn hex(&self) -> &str {
        &self.0
    }
}

/// The SHA-256 of a control record's bytes, 64 lowercase hex: in a hello,
/// the record the sender accepted its epoch with. §FS-replica.4 item 2
/// §FS-replica.11 item 2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlDigest(String);

impl ControlDigest {
    pub fn of(bytes: &[u8]) -> ControlDigest {
        ControlDigest(hex(&Sha256::digest(bytes)))
    }

    pub fn from_hex(h: &str) -> Option<ControlDigest> {
        (h.len() == 64 && is_lower_hex(h)).then(|| ControlDigest(h.to_string()))
    }
}

/// `sticky`, `{code, fault}`: the scope's own sticky code or the
/// organization's, and the organization's fault id. §FS-replica.4 item 2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sticky {
    pub code: Code,
    pub fault: Option<FaultId>,
}

/// One entry of the hello's `scopes`. §FS-replica.4 item 2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub scope: ScopeId,
    pub epoch: u64,
    /// The record the sender accepted `epoch` with; none on epoch 1.
    pub control: Option<ControlDigest>,
    /// The origin's last captured head, untrusted.
    pub origin: Option<Head>,
    /// The head through which the sender offers records.
    pub offer: Option<Head>,
    pub sticky: Option<Sticky>,
    pub kinds: Vec<KindName>,
}

/// One entry of the hello's `acked`. §FS-replica.10 item 6
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Acked {
    pub scope: ScopeId,
    pub epoch: u64,
    pub intent: RecordId,
}

/// The hello. Its `schema`, `protocol` and `record_schema` are version 1's.
/// §FS-replica.4 item 2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    /// The sender's version: 1 to 64 of `[0-9a-z.+-]`.
    pub histor: String,
    pub max_record_bytes: u64,
    pub scopes: Vec<Offered>,
    pub acked: Vec<Acked>,
}

/// Why a hello was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Another protocol: `protocol_unsupported`. §FS-replica.4 item 6
    Unsupported,
    /// A version 1 hello that does not decode: `protocol_violation`.
    Malformed(Malformed),
}

impl Hello {
    pub fn to_value(&self) -> Value {
        let head = |h: &Option<Head>| h.as_ref().map(Head::to_value);
        let scopes: Vec<Value> = self
            .scopes
            .iter()
            .map(|o| {
                json!({
                    "scope": o.scope.hex(),
                    "epoch": canonical::decimal(o.epoch),
                    "control": o.control.as_ref().map(|c| c.0.clone()),
                    "origin": head(&o.origin),
                    "offer": head(&o.offer),
                    "sticky": o.sticky.as_ref().map(|s| json!({
                        "code": s.code.to_value(),
                        "fault": s.fault.as_ref().map(|f| f.0.clone()),
                    })),
                    "kinds": o.kinds.iter().map(|k| k.0.clone()).collect::<Vec<_>>(),
                })
            })
            .collect();
        let acked: Vec<Value> = self
            .acked
            .iter()
            .map(|a| {
                json!({"scope": a.scope.hex(), "epoch": canonical::decimal(a.epoch),
                       "intent": a.intent.to_string()})
            })
            .collect();
        json!({
            "schema": SCHEMA,
            "protocol": PROTOCOL,
            "histor": self.histor,
            "record_schema": RECORD_SCHEMA,
            "max_record_bytes": canonical::decimal(self.max_record_bytes),
            "scopes": scopes,
            "acked": acked,
        })
    }

    /// Decodes a hello's payload. Its `schema`, `protocol` and
    /// `record_schema` are judged first, so a hello that names another
    /// protocol's is unsupported whatever its other fields; one that names
    /// none is malformed. §FS-replica.4 item 6
    pub fn decode(payload: &[u8]) -> Result<Hello, Refusal> {
        let v = parse(payload).map_err(Refusal::Malformed)?;
        let other = |k: &str, ours: Value| v.get(k).is_some_and(|x| *x != ours);
        if other("schema", SCHEMA.into())
            || other("protocol", PROTOCOL.into())
            || other("record_schema", RECORD_SCHEMA.into())
        {
            return Err(Refusal::Unsupported);
        }
        Hello::fields(&v).map_err(Refusal::Malformed)
    }

    fn fields(v: &Value) -> Decoded<Hello> {
        let keys = [
            "schema",
            "protocol",
            "histor",
            "record_schema",
            "max_record_bytes",
            "scopes",
            "acked",
        ];
        let m = fields(v, &keys)?;
        let histor = m["histor"]
            .as_str()
            .filter(|s| {
                (1..=64).contains(&s.len())
                    && s.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b"+.-".contains(&b)
                    })
            })
            .ok_or(Malformed(
                "a histor version that is not 1 to 64 of [0-9a-z.+-]",
            ))?;
        let scopes = list(&m["scopes"], MAX_SCOPES, offered)?;
        let distinct: BTreeSet<&ScopeId> = scopes.iter().map(|o| &o.scope).collect();
        if distinct.len() != scopes.len() {
            return Err(Malformed("a hello that offers one scope twice"));
        }
        Ok(Hello {
            histor: histor.to_string(),
            max_record_bytes: decimal(&m["max_record_bytes"])?,
            scopes,
            acked: list(&m["acked"], MAX_ACKED, acked)?,
        })
    }
}

fn offered(v: &Value) -> Decoded<Offered> {
    let keys = [
        "scope", "epoch", "control", "origin", "offer", "sticky", "kinds",
    ];
    let m = fields(v, &keys)?;
    // No count of its own: the hello's 1 MiB cap bounds it, and a kind home
    // does not know refuses only its scope. §FS-replica.4 items 2 and 6
    let kinds = list(&m["kinds"], usize::MAX, KindName::from_value)?;
    if !kinds.windows(2).all(|w| w[0] < w[1]) {
        return Err(Malformed("kinds that are not sorted and distinct"));
    }
    Ok(Offered {
        scope: scope_id(&m["scope"])?,
        epoch: epoch(&m["epoch"])?,
        control: opt(&m["control"], |v| {
            v.as_str()
                .and_then(ControlDigest::from_hex)
                .ok_or(Malformed("not a control digest"))
        })?,
        origin: opt(&m["origin"], Head::from_value)?,
        offer: opt(&m["offer"], Head::from_value)?,
        sticky: opt(&m["sticky"], sticky)?,
        kinds,
    })
}

fn sticky(v: &Value) -> Decoded<Sticky> {
    let m = fields(v, &["code", "fault"])?;
    let fault = |v: &Value| {
        v.as_str()
            .and_then(FaultId::from_hex)
            .ok_or(Malformed("not a fault id"))
    };
    Ok(Sticky {
        code: Code::from_value(&m["code"])?,
        fault: opt(&m["fault"], fault)?,
    })
}

fn acked(v: &Value) -> Decoded<Acked> {
    let m = fields(v, &["scope", "epoch", "intent"])?;
    Ok(Acked {
        scope: scope_id(&m["scope"])?,
        epoch: epoch(&m["epoch"])?,
        intent: record_id(&m["intent"])?,
    })
}
