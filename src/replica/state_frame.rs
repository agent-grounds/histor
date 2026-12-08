//! The state frame home answers each offered scope with, and the relayed
//! statements it carries as padded base64 within their caps.
//! §FS-replica.4 items 1 and 3

use serde_json::{json, Value};

use super::proto::{decimal, epoch, fields, list, opt, scope_id, Code, Decoded, Head, Malformed};
use crate::model::ids::ScopeId;
use crate::model::trees::{base64_decode, base64_encode};
use crate::store::canonical;

/// The most acknowledgements a state frame relays. §FS-replica.4 item 3
pub const MAX_RELAYED: usize = 256;

/// The caps of a relayed statement and of its signature. §FS-replica.3 item 6
pub const STATEMENT_CAP: usize = 512 << 10;
pub const SIG_CAP: usize = 8 << 10;

/// Standard padded base64 of a relayed file. §FS-replica.4 item 1
pub fn base64(bytes: &[u8]) -> String {
    let mut s = base64_encode(bytes);
    while !s.len().is_multiple_of(4) {
        s.push('=');
    }
    s
}

/// Decodes standard padded base64 of at most `cap` bytes.
pub fn unbase64(v: &Value, cap: usize) -> Decoded<Vec<u8>> {
    let bad = Malformed("not padded base64 within its cap");
    let s = v.as_str().ok_or(bad)?;
    if !s.len().is_multiple_of(4) || s.len() / 4 * 3 > cap + 2 {
        return Err(bad);
    }
    let bytes = base64_decode(s.trim_end_matches('=')).ok_or(bad)?;
    (bytes.len() <= cap && base64(&bytes) == s)
        .then_some(bytes)
        .ok_or(bad)
}

/// A state frame's verdict. §FS-replica.4 item 3
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Send,
    Noop,
    Behind,
    Diverged,
    Refused,
}

impl Verdict {
    const ALL: [Verdict; 5] = [
        Verdict::Send,
        Verdict::Noop,
        Verdict::Behind,
        Verdict::Diverged,
        Verdict::Refused,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Send => "send",
            Verdict::Noop => "noop",
            Verdict::Behind => "behind",
            Verdict::Diverged => "diverged",
            Verdict::Refused => "refused",
        }
    }
}

/// A relayed file, `{statement, sig}`: its bytes and its signature's, in
/// standard padded base64; opaque bytes the sender verifies. §FS-replica.4 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relayed {
    pub statement: Vec<u8>,
    pub sig: Vec<u8>,
}

impl Relayed {
    pub fn to_value(&self) -> Value {
        json!({"statement": base64(&self.statement), "sig": base64(&self.sig)})
    }

    pub fn from_value(v: &Value) -> Decoded<Relayed> {
        let m = fields(v, &["statement", "sig"])?;
        Ok(Relayed {
            statement: unbase64(&m["statement"], STATEMENT_CAP)?,
            sig: unbase64(&m["sig"], SIG_CAP)?,
        })
    }
}

/// The state frame home answers one offered scope with. §FS-replica.4 item 3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub scope: ScopeId,
    /// The enrolled live epoch; null for a scope home has not enrolled.
    pub epoch: Option<u64>,
    pub verdict: Verdict,
    /// The refusal's code, only for `refused`.
    pub code: Option<Code>,
    /// Home's head in the live epoch: null while its vault does not exist
    /// and for a refusal.
    pub head: Option<Head>,
    /// The `seq` home forks at, only for `diverged`.
    pub fork_seq: Option<u64>,
    pub max_record_bytes: u64,
    pub max_object_bytes: u64,
    pub session_bytes: u64,
    pub repair: bool,
    pub acks: Vec<Relayed>,
    pub resume: Option<Relayed>,
    /// The live epoch's control, only for `epoch_unaccepted`.
    pub control: Option<Relayed>,
}

impl State {
    pub fn to_value(&self) -> Value {
        json!({
            "scope": self.scope.hex(),
            "epoch": self.epoch.map(canonical::decimal),
            "verdict": self.verdict.as_str(),
            "code": self.code.map(Code::to_value),
            "head": self.head.as_ref().map(Head::to_value),
            "fork_seq": self.fork_seq.map(canonical::decimal),
            "max_record_bytes": canonical::decimal(self.max_record_bytes),
            "max_object_bytes": canonical::decimal(self.max_object_bytes),
            "session_bytes": canonical::decimal(self.session_bytes),
            "repair": self.repair,
            "acks": self.acks.iter().map(Relayed::to_value).collect::<Vec<_>>(),
            "resume": self.resume.as_ref().map(Relayed::to_value),
            "control": self.control.as_ref().map(Relayed::to_value),
        })
    }

    /// Decodes a state frame and holds its fields to its verdict and code:
    /// a code only for `refused`, a `fork_seq` only for `diverged`, a head
    /// for `behind` and `diverged` and none for `refused`, an epoch null
    /// only for `scope_forbidden`, and a control for `epoch_unaccepted`
    /// alone, with no acknowledgement beside it. §FS-replica.4 item 3
    pub fn from_value(v: &Value) -> Decoded<State> {
        let keys = [
            "scope",
            "epoch",
            "verdict",
            "code",
            "head",
            "fork_seq",
            "max_record_bytes",
            "max_object_bytes",
            "session_bytes",
            "repair",
            "acks",
            "resume",
            "control",
        ];
        let m = fields(v, &keys)?;
        let verdict = Verdict::ALL
            .into_iter()
            .find(|d| m["verdict"].as_str() == Some(d.as_str()))
            .ok_or(Malformed("an unknown verdict"))?;
        let s = State {
            scope: scope_id(&m["scope"])?,
            epoch: opt(&m["epoch"], epoch)?,
            verdict,
            code: opt(&m["code"], Code::from_value)?,
            head: opt(&m["head"], Head::from_value)?,
            fork_seq: opt(&m["fork_seq"], decimal)?,
            max_record_bytes: decimal(&m["max_record_bytes"])?,
            max_object_bytes: decimal(&m["max_object_bytes"])?,
            session_bytes: decimal(&m["session_bytes"])?,
            repair: m["repair"]
                .as_bool()
                .ok_or(Malformed("repair is not a boolean"))?,
            acks: list(&m["acks"], MAX_RELAYED, Relayed::from_value)?,
            resume: opt(&m["resume"], Relayed::from_value)?,
            control: opt(&m["control"], Relayed::from_value)?,
        };
        let refused = verdict == Verdict::Refused;
        let code = |c: &'static str| s.code == Some(Code::Known(c));
        let head = match verdict {
            Verdict::Behind | Verdict::Diverged => s.head.is_some(),
            Verdict::Refused => s.head.is_none(),
            Verdict::Send | Verdict::Noop => true,
        };
        let held = s.code.is_some() == refused
            && s.fork_seq.is_some() == (verdict == Verdict::Diverged)
            && head
            && s.epoch.is_none() == code("scope_forbidden")
            && s.control.is_some() == code("epoch_unaccepted")
            && (s.control.is_none() || s.acks.is_empty());
        held.then_some(s)
            .ok_or(Malformed("fields that do not fit the verdict"))
    }
}
