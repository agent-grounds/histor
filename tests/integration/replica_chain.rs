//! The synthetic chains a test sends `histor replica receive`, built as
//! histor's writer builds them, and the enrollment that pins their policy.
#![cfg_attr(not(feature = "failpoints"), allow(dead_code))]

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::common::{canonical, sha256};
use crate::replica_peer::{epoch_control, read_only, verifier, Home};

/// The synthetic policy every pinned scope admits.
pub const POLICY: &[u8] = b"{\"schema\":\"histor.test.policy.v1\"}\n";

/// `object:` and the SHA-256 of `bytes`.
pub fn oid(bytes: &[u8]) -> String {
    format!("object:{}", sha256(bytes))
}

/// A record id of `bytes`.
pub fn rid(bytes: &[u8]) -> String {
    format!("record:{}", sha256(bytes))
}

/// An entry's limits. §FS-replica.2 item 3
#[derive(Clone, Copy)]
pub struct Limits {
    pub object: u64,
    pub record: u64,
    pub session: u64,
    pub day_bytes: u64,
    pub day_records: u64,
}

pub const LIMITS: Limits = Limits {
    object: 1 << 20,
    record: 1 << 20,
    session: 1 << 24,
    day_bytes: 1 << 26,
    day_records: 1000,
};

/// Enrolls `scopes` at `h`, each pinning [`POLICY`] and holding a signed
/// epoch 1 control, under `limits`.
pub fn enroll(h: &Home, scopes: &[&str], l: Limits) {
    let pinned = sha256(POLICY);
    let text = h
        .enrollment_text(scopes, &verifier())
        .replace("policies = []", &format!("policies = [\"{pinned}\"]"))
        .replace(
            "max_object_bytes = 1048576",
            &format!("max_object_bytes = {}", l.object),
        )
        .replace(
            "max_record_bytes = 65536",
            &format!("max_record_bytes = {}", l.record),
        )
        .replace(
            "session_bytes = 16777216",
            &format!("session_bytes = {}", l.session),
        )
        .replace(
            "day_bytes = 67108864",
            &format!("day_bytes = {}", l.day_bytes),
        )
        .replace(
            "day_records = 1000",
            &format!("day_records = {}", l.day_records),
        );
    read_only(&h.enrollment, text.as_bytes());
    for s in scopes {
        h.control(s, &epoch_control(s, 1));
    }
}

/// A scope id of one repeated hex digit.
pub fn scope(c: char) -> String {
    c.to_string().repeat(32)
}

/// A chain built as histor's writer builds it, from the genesis the pinned
/// id derives; `tip` is what the next record extends.
pub struct Chain {
    pub scope: String,
    pub tip: (u64, String),
}

impl Chain {
    pub fn new(scope: &str) -> Chain {
        let genesis = json!({
            "schema": "histor.record.v1", "scope": scope, "seq": "0", "parent": null,
            "kind": "genesis", "work": [], "policy": null, "tree": null, "body": null,
            "objects": [], "erasure": null,
        });
        Chain {
            scope: scope.to_string(),
            tip: (0, rid(&canonical(&genesis))),
        }
    }

    /// The next record's bytes, as a value a test may change first.
    pub fn draft(
        &self,
        kind: &str,
        policy: Option<&str>,
        objects: &[&str],
        erasure: Value,
    ) -> Value {
        let mut objects: Vec<&str> = objects.iter().copied().chain(policy).collect();
        objects.sort();
        objects.dedup();
        json!({
            "schema": "histor.record.v1", "scope": self.scope, "seq": (self.tip.0 + 1).to_string(),
            "parent": self.tip.1, "kind": kind, "work": [], "policy": policy, "tree": null,
            "body": null, "objects": objects, "erasure": erasure,
        })
    }

    /// Takes `v` as the next record and returns its bytes.
    pub fn push(&mut self, v: &Value) -> Vec<u8> {
        let bytes = canonical(v);
        self.tip = (self.tip.0 + 1, rid(&bytes));
        bytes
    }

    /// A capture naming the pinned policy and `objects`.
    pub fn capture(&mut self, objects: &[&str]) -> Vec<u8> {
        let v = self.draft("capture", Some(&oid(POLICY)), objects, Value::Null);
        self.push(&v)
    }

    /// An `erase-intent` of `targets`, or the `erase-complete` of `intent`.
    pub fn erasure(&mut self, targets: &[&str], intent: Option<&str>) -> Vec<u8> {
        let kind = intent.map_or("erase-intent", |_| "erase-complete");
        let e = json!({"targets": targets, "reason_code": "owner_request",
                       "authority_ref": null, "intent": intent});
        let v = self.draft(kind, None, &[], e);
        self.push(&v)
    }

    /// The tip as an offer, `(seq, head)`.
    pub fn offer(&self) -> Option<(u64, &str)> {
        Some((self.tip.0, self.tip.1.as_str()))
    }
}

/// What a peer answers home's need pages with: bytes by id, else `gone`.
pub type Objects = BTreeMap<String, Vec<u8>>;

/// The objects of `bytes`, by id.
pub fn objects(bytes: &[&[u8]]) -> Objects {
    bytes.iter().map(|b| (oid(b), b.to_vec())).collect()
}
