//! The sender's result, `histor.replica.result.v1`, one per scope: a status,
//! a code and a typed detail, never text, and the heads and counts the run
//! reached. §FS-replica.9 item 7 §FS-replica.14 item 4

use serde_json::{json, Value};

use super::proto::{Detail as Wire, Head, Limit};
use crate::model::ids::{ObjectId, ScopeId};
use crate::store::canonical;
use crate::store::safe::Case;

pub const SCHEMA: &str = "histor.replica.result.v1";

/// How a scope ended. §FS-replica.9 item 7
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Sent,
    Noop,
    Held,
    Rewritten,
    Regressed,
    Refused,
    Failed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Sent => "sent",
            Status::Noop => "noop",
            Status::Held => "held",
            Status::Rewritten => "rewritten",
            Status::Regressed => "regressed",
            Status::Refused => "refused",
            Status::Failed => "failed",
        }
    }

    /// The status a code ends a scope with. §FS-replica.9 item 7
    pub fn of(code: &str) -> Status {
        match code {
            "origin_rewritten" => Status::Rewritten,
            "replica_home_regressed" => Status::Regressed,
            "transport_failed" | "lock_failed" | "io_failed" => Status::Failed,
            _ => Status::Refused,
        }
    }

    /// Whether the run may exit 0 with this scope. §FS-replica.9 item 7
    pub fn ok(self) -> bool {
        matches!(self, Status::Sent | Status::Noop | Status::Held)
    }
}

/// A result's typed detail. §FS-replica.9 item 7
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    Truncated,
    ProtocolViolation,
    Limit(Limit),
    Case(Case),
    Policy(ObjectId),
}

impl Detail {
    pub fn to_value(&self) -> Value {
        match self {
            Detail::Truncated => json!("truncated"),
            Detail::ProtocolViolation => json!("protocol_violation"),
            Detail::Limit(l) => json!({"limit": l.as_str()}),
            Detail::Case(c) => json!({"case": c.as_str()}),
            Detail::Policy(p) => json!({"policy": p.to_string()}),
        }
    }

    /// The detail of a home's refusal: its limit or its policy, and nothing
    /// a result has no field for. §FS-replica.4 item 1
    pub fn of_wire(d: Option<&Wire>) -> Option<Detail> {
        match d? {
            Wire::Limit(l) => Some(Detail::Limit(*l)),
            Wire::Policy(p) => Some(Detail::Policy(p.clone())),
            Wire::Record(_) | Wire::Object(_) => None,
        }
    }
}

/// A scope's end: its code and detail, null for `sent`, `noop` and `held`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub status: Status,
    pub code: Option<&'static str>,
    pub detail: Option<Detail>,
}

impl Ended {
    pub fn ok(status: Status) -> Ended {
        Ended {
            status,
            code: None,
            detail: None,
        }
    }

    pub fn code(code: &'static str, detail: Option<Detail>) -> Ended {
        Ended {
            status: Status::of(code),
            code: Some(code),
            detail,
        }
    }

    /// A scope ended by home's code. One only the sender judges is
    /// `replica_refused`, so home's word never makes a scope `rewritten` or
    /// `regressed`. §FS-replica.9 item 5
    pub fn home(code: &'static str, detail: Option<Detail>) -> Ended {
        match SENDER_ONLY.contains(&code) {
            true => Ended::code("replica_refused", None),
            false => Ended::code(code, detail),
        }
    }
}

/// The codes only the sender judges, which home never sends.
/// §FS-replica.9 item 5
const SENDER_ONLY: [&str; 9] = [
    "replica_behind",
    "replica_diverged",
    "replica_home_regressed",
    "origin_rewritten",
    "origin_file_refused",
    "transport_failed",
    "usage",
    "scope_unknown",
    "selector_invalid",
];

/// One scope's `histor.replica.result.v1`. §FS-replica.9 item 7
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub scope: ScopeId,
    pub epoch: u64,
    pub ended: Ended,
    pub receipt: Option<Head>,
    pub eligible: Option<Head>,
    pub units: u64,
    pub erased_in_flight: u64,
    pub acks_rejected: u64,
}

impl Report {
    pub fn to_value(&self) -> Value {
        let head = |h: &Option<Head>| h.as_ref().map(Head::to_value);
        json!({
            "schema": SCHEMA,
            "scope": self.scope.hex(),
            "epoch": canonical::decimal(self.epoch),
            "status": self.ended.status.as_str(),
            "code": self.ended.code,
            "detail": self.ended.detail.as_ref().map(Detail::to_value),
            "receipt": head(&self.receipt),
            "eligible": head(&self.eligible),
            "units": self.units,
            "erased_in_flight": self.erased_in_flight,
            "acks_rejected": self.acks_rejected,
        })
    }
}

/// The run's exit: 0 only if every scope is `sent`, `noop` or `held`.
/// §FS-replica.9 item 7
pub fn exit(reports: &[Report]) -> i32 {
    match reports.iter().all(|r| r.ended.status.ok()) {
        true => 0,
        false => 1,
    }
}
