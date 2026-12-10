//! The checkpoint payload and its local comparison with the chain, yielding
//! the verify states. It never reads the network. §FS-witness.1 §FS-witness.4

use std::path::Path;

use serde_json::{json, Value};

use crate::model::ids::{RecordId, ScopeId};
use crate::model::trees::parse_decimal;
use crate::store::records::Record;
use crate::store::{canonical, Finding};
use crate::witness::verifier::{self, Auth};

pub const WITNESS_SCHEMA: &str = "histor.witness.v1";

/// `{schema, scope, seq, head, previous}`: no content, labels, paths or
/// times. §FS-witness.1
pub fn payload(scope: &ScopeId, seq: u64, head: &RecordId, previous: Option<&RecordId>) -> Value {
    json!({
        "schema": WITNESS_SCHEMA,
        "scope": scope.hex(),
        "seq": canonical::decimal(seq),
        "head": head.to_string(),
        "previous": previous.map(ToString::to_string),
    })
}

/// The witness field of `histor.verify.v1`: `{state, seq, head, authenticated}`.
/// §FS-output.4
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub state: &'static str,
    pub seq: Option<u64>,
    pub head: Option<RecordId>,
    /// The pinned verifier accepted the checkpoint. §FS-witness.4
    pub authenticated: bool,
}

impl State {
    fn bare(state: &'static str) -> State {
        State {
            state,
            seq: None,
            head: None,
            authenticated: false,
        }
    }

    /// The state without a file: `not_configured` when the witness is off.
    fn unchecked(mode: &str) -> State {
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
            "authenticated": self.authenticated,
        })
    }

    /// `ahead`, `conflict`, `foreign` and `invalid_signature` always fail.
    /// §FS-witness.4
    pub fn finding(&self) -> Option<Finding> {
        let (code, detail) = match self.state {
            "ahead" => ("witness_ahead", DISAGREES),
            "conflict" => ("witness_conflict", DISAGREES),
            "foreign" => (
                "witness_foreign",
                "the witness checkpoint names another scope",
            ),
            "invalid_signature" => (
                "witness_invalid_signature",
                "the pinned verifier rejected the witness checkpoint",
            ),
            _ => return None,
        };
        Some(Finding::new(code, self.head.as_ref(), None, detail))
    }
}

const DISAGREES: &str = "the witness checkpoint disagrees with the chain";

/// A checkpoint as histor writes it. §FS-witness.1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    pub scope: ScopeId,
    pub seq: u64,
    pub head: RecordId,
    pub previous: Option<RecordId>,
}

/// A witness file's last non-empty line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Last {
    /// No non-empty line at all.
    Empty,
    /// A last line that is not exactly one canonical checkpoint payload.
    Malformed,
    Checkpoint(Checkpoint),
}

/// Reads the last non-empty line of `bytes` as exactly the payload histor
/// writes, no extra key and no other schema, as verify and publication both
/// read an endpoint. §FS-witness.1 §FS-witness.4 §DF-witness-endpoint-last-line
pub fn last(bytes: &[u8]) -> Last {
    let Some(line) = bytes.split(|b| *b == b'\n').rev().find(|l| !l.is_empty()) else {
        return Last::Empty;
    };
    let Ok(v) = canonical::parse(&[line, b"\n"].concat()) else {
        return Last::Malformed;
    };
    let fields = (
        v.get("scope")
            .and_then(Value::as_str)
            .and_then(ScopeId::from_hex),
        v.get("seq").and_then(Value::as_str).and_then(parse_decimal),
        v.get("head")
            .and_then(Value::as_str)
            .and_then(RecordId::parse),
        match v.get("previous") {
            Some(Value::Null) => Some(None),
            Some(p) => p.as_str().and_then(RecordId::parse).map(Some),
            None => None,
        },
    );
    let (Some(scope), Some(seq), Some(head), Some(previous)) = fields else {
        return Last::Malformed;
    };
    if payload(&scope, seq, &head, previous.as_ref()) != v {
        return Last::Malformed;
    }
    Last::Checkpoint(Checkpoint {
        scope,
        seq,
        head,
        previous,
    })
}

/// Compares the last checkpoint in `file` with the local chain, given newest
/// first from `HEAD`'s record, authenticating it with the pinned verifier when
/// one is configured. Without a file the state is `not_configured` when the
/// witness is off and `unavailable` otherwise; a missing, unreadable or empty
/// file is `unavailable`, a last line that is not exactly one canonical
/// checkpoint payload `malformed` (§FS-witness.1), and a checkpoint naming
/// another scope than the vault's (`None`: none known) `foreign`. An empty
/// chain (no readable `HEAD` record) cannot place the checkpoint: it stays
/// `unavailable`, carrying the checkpoint's `seq` and `head`. §FS-witness.4
pub fn compare(
    file: Option<&Path>,
    verifier: Option<&str>,
    mode: &str,
    scope: Option<&ScopeId>,
    chain: &[(RecordId, Record)],
) -> State {
    let Some(file) = file else {
        return State::unchecked(mode);
    };
    let Ok(bytes) = std::fs::read(file) else {
        return State::bare("unavailable");
    };
    let Checkpoint {
        scope: their_scope,
        seq,
        head,
        ..
    } = match last(&bytes) {
        Last::Empty => return State::bare("unavailable"),
        Last::Malformed => return State::bare("malformed"),
        Last::Checkpoint(c) => c,
    };
    let state = |s| State {
        state: s,
        seq: Some(seq),
        head: Some(head.clone()),
        authenticated: false,
    };
    if scope.is_some_and(|s| *s != their_scope) {
        return state("foreign");
    }
    let Some((_, local_head)) = chain.first() else {
        return state("unavailable");
    };
    if seq > local_head.seq {
        return state("ahead");
    }
    let at = (local_head.seq - seq) as usize;
    let mut out = match chain.get(at) {
        Some((id, _)) if *id == head && at == 0 => state("equal"),
        Some((id, _)) if *id == head => state("behind"),
        _ => state("conflict"),
    };
    match verifier.map(|v| verifier::run(v, file, verifier::Env::Inherited)) {
        None => {}
        // A verifier that never ran costs only authentication: a conflict
        // still fails, and only a verdict it could vouch for becomes no
        // evidence. §DF-verifier-not-run
        Some(Auth::NotRun) if out.state != "conflict" => out.state = "unavailable",
        Some(Auth::NotRun) => {}
        Some(Auth::Rejected) => out.state = "invalid_signature",
        Some(Auth::Accepted) => out.authenticated = true,
    }
    out
}
