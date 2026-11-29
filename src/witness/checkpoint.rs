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
    let Some(line) = bytes.split(|b| *b == b'\n').rev().find(|l| !l.is_empty()) else {
        return State::bare("unavailable");
    };
    let Ok(v) = canonical::parse(&[line, b"\n"].concat()) else {
        return State::bare("malformed");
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
    let (Some(their_scope), Some(seq), Some(head), Some(previous)) = fields else {
        return State::bare("malformed");
    };
    // Exactly the payload histor writes: no extra key, no other schema. §FS-witness.1
    if payload(&their_scope, seq, &head, previous.as_ref()) != v {
        return State::bare("malformed");
    }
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
    match verifier.map(|v| authenticate(v, file)) {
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

enum Auth {
    /// Not pinned, or could not be started: the verifier never ran.
    NotRun,
    Rejected,
    Accepted,
}

/// Runs the pinned verifier `<program>@sha256:<64hex>` with the checkpoint
/// file as its one argument, no shell and no input. On a pin mismatch, or a
/// program that cannot be started, it never ran, which leaves an `equal` or
/// `behind` state unavailable and a `conflict` as it is; exit 0
/// authenticates, and any other end of a program that ran rejects.
/// `<program>` must be an absolute path, so the file hashed is the file run:
/// a bare name is never searched in `PATH`. §FS-witness.4 §DF-verifier-path
/// §DF-verifier-not-run
fn authenticate(verifier: &str, file: &Path) -> Auth {
    use sha2::{Digest, Sha256};
    let Some((program, pin)) = verifier.rsplit_once("@sha256:") else {
        return Auth::NotRun;
    };
    let program = Path::new(program);
    if !program.is_absolute() {
        return Auth::NotRun;
    }
    let Ok(bytes) = std::fs::read(program) else {
        return Auth::NotRun;
    };
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if digest != pin {
        return Auth::NotRun;
    }
    let status = std::process::Command::new(program)
        .arg(file)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match status {
        Ok(s) if s.success() => Auth::Accepted,
        Ok(_) => Auth::Rejected,
        Err(_) => Auth::NotRun,
    }
}
