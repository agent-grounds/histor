//! The checkpoint payload and its local comparison with the chain, yielding
//! the verify states. It never reads the network. §FS-witness.1 §FS-witness.4

use std::path::Path;

use serde_json::{json, Value};

use crate::model::ids::{RecordId, ScopeId};
use crate::model::trees::parse_decimal;
use crate::store::records::Record;
use crate::store::{canonical, Finding};

pub const WITNESS_SCHEMA: &str = "histor.witness.v1";

/// `{schema, scope, seq, head, previous}`: no content, labels, paths or
/// times. §FS-witness.1
#[allow(dead_code)] // published by `keep --publish-witness`, which T3 builds
pub fn payload(scope: &ScopeId, seq: u64, head: &RecordId, previous: Option<&RecordId>) -> Value {
    json!({
        "schema": WITNESS_SCHEMA,
        "scope": scope.hex(),
        "seq": canonical::decimal(seq),
        "head": head.to_string(),
        "previous": previous.map(ToString::to_string),
    })
}

/// The witness field of `histor.verify.v1`: `{state, seq, head}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub state: &'static str,
    pub seq: Option<u64>,
    pub head: Option<RecordId>,
}

impl State {
    fn bare(state: &'static str) -> State {
        State {
            state,
            seq: None,
            head: None,
        }
    }

    /// The state when no chain could be compared.
    pub fn unchecked(mode: &str) -> State {
        State::bare(if mode == "off" {
            "not_configured"
        } else {
            "unavailable"
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "state": self.state,
            "seq": self.seq.map(canonical::decimal),
            "head": self.head.as_ref().map(ToString::to_string),
        })
    }

    /// `ahead`, `conflict` and `invalid_signature` always fail. §FS-witness.4
    pub fn finding(&self) -> Option<Finding> {
        let code = match self.state {
            "ahead" => "witness_ahead",
            "conflict" => "witness_conflict",
            "invalid_signature" => "witness_invalid_signature",
            _ => return None,
        };
        Some(Finding::new(
            code,
            self.head.as_ref(),
            None,
            "the witness checkpoint disagrees with the chain",
        ))
    }
}

/// Compares the last checkpoint in `file` with the local chain, given newest
/// first. Without a file the state is `not_configured` when the witness is
/// off and `unavailable` otherwise. §FS-witness.4
pub fn compare(
    file: Option<&Path>,
    mode: &str,
    scope: &ScopeId,
    chain: &[(RecordId, Record)],
) -> State {
    let Some(file) = file else {
        return State::unchecked(mode);
    };
    let Ok(text) = std::fs::read_to_string(file) else {
        return State::bare("unavailable");
    };
    let Some(line) = text.lines().rev().find(|l| !l.is_empty()) else {
        return State::bare("unavailable");
    };
    let Ok(v) = canonical::parse(format!("{line}\n").as_bytes()) else {
        return State::bare("unavailable");
    };
    let fields = (
        v.get("schema").and_then(Value::as_str),
        v.get("scope").and_then(Value::as_str),
        v.get("seq").and_then(Value::as_str).and_then(parse_decimal),
        v.get("head")
            .and_then(Value::as_str)
            .and_then(RecordId::parse),
    );
    let (Some(WITNESS_SCHEMA), Some(their_scope), Some(seq), Some(head)) = fields else {
        return State::bare("unavailable");
    };
    let state = |s| State {
        state: s,
        seq: Some(seq),
        head: Some(head.clone()),
    };
    let Some((_, local_head)) = chain.first() else {
        return state("unavailable");
    };
    if their_scope != scope.hex() {
        return state("conflict");
    }
    if seq > local_head.seq {
        return state("ahead");
    }
    let at = (local_head.seq - seq) as usize;
    match chain.get(at) {
        Some((id, _)) if *id == head && at == 0 => state("equal"),
        Some((id, _)) if *id == head => state("behind"),
        _ => state("conflict"),
    }
}
