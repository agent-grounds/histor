//! The sender's half of an erasure's delivery: the erase-intents its
//! receipts cover, kept in each scope's `intents`, and the host-signed
//! acknowledgements home relays, each written privately, verified with the
//! pinned `ack_verifier` in the owner's environment, then held to its exact
//! shape and bound to a covered intent before it is stored and echoed. Home
//! is never trusted with any of it. §FS-replica.10 item 6 §FS-replica.9 item 6
//! §DF-replica-signed-ack

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::hello::{Acked, MAX_ACKED};
use super::output::Ended;
use super::proto::{epoch, fields, parse, record_id, scope_id, Head};
use super::send::Scope;
use super::state::{ScopeState, StateDir};
use super::state_frame::Relayed;
use crate::model::ids::{is_lower_hex, RecordId, ScopeId};
use crate::store::records::Kind;
use crate::store::{canonical, erasure};
use crate::witness::verifier::{self, Auth, Env};

pub const SCHEMA: &str = "histor.ack.v1";
pub const LIVE_REMOVED: &str = "live_removed";

/// The most entries of a scope's `rejected`. §FS-replica.9 item 6
pub const MAX_REJECTED: usize = 256;

/// How long a session's acknowledgements are verified, together: half the
/// 120 s home waits for progress. §FS-replica.10 item 6 §FS-replica.13 item 1
pub const BUDGET: Duration = Duration::from_secs(60);

/// A session's verification: the pinned `ack_verifier`, whether its bytes
/// were its pin when the session began verifying, and when its
/// [`BUDGET`], scaled in a `failpoints` build, is spent.
/// §FS-replica.10 item 6
pub struct Verifying<'a> {
    pin: &'a str,
    pinned: bool,
    until: Instant,
}

impl<'a> Verifying<'a> {
    /// Starts verifying a session's acknowledgements with `pin`, checked
    /// once, before any statement is written.
    pub fn start(pin: &'a str) -> Verifying<'a> {
        Verifying {
            pin,
            pinned: verifier::pinned(pin),
            until: Instant::now() + crate::failpoint::scaled(BUDGET),
        }
    }
}

/// An acknowledgement's key: its epoch and intent.
type Key = (u64, RecordId);

/// Why an acknowledgement did not pass. §FS-replica.10 item 6
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its verifier rejected the signature: an organization fault.
    Signature,
    /// It failed its shape or its bindings.
    Binding,
    /// Its verifier never ran.
    NotRun,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Signature => "signature",
            Why::Binding => "binding",
            Why::NotRun => "not_run",
        }
    }

    fn parse(s: &str) -> Option<Why> {
        [Why::Signature, Why::Binding, Why::NotRun]
            .into_iter()
            .find(|w| w.as_str() == s)
    }
}

/// An acknowledgement of the exact shape, its fields typed.
/// §FS-replica.10 items 3-4
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ack {
    pub scope: ScopeId,
    pub key: Key,
    pub targets_digest: String,
    pub milestone: String,
    pub snapshot: String,
}

/// `sha256:` and 64 lowercase hex. §FS-replica.10 item 3
fn is_digest(s: &str) -> bool {
    s.strip_prefix("sha256:")
        .is_some_and(|h| h.len() == 64 && is_lower_hex(h))
}

/// 1 to 255 characters of `[A-Za-z0-9._:@/-]`. §FS-replica.10 item 4
fn is_snapshot(s: &str) -> bool {
    (1..=255).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:@/-".contains(&b))
}

fn is_time(v: &Value) -> bool {
    v.as_str().and_then(canonical::parse_utc).is_some()
}

/// The statement as an acknowledgement of the exact shape: canonical JSON,
/// exactly its fields, each of its type. §FS-replica.10 item 6
pub fn shape(statement: &[u8]) -> Option<Ack> {
    let v = parse(statement).ok()?;
    let keys = [
        "schema",
        "scope",
        "epoch",
        "intent",
        "targets_digest",
        "milestone",
        "snapshot",
    ];
    let m = fields(&v, &keys).ok()?;
    let text = |k: &str| m[k].as_str().map(str::to_string);
    (m["schema"] == SCHEMA).then_some(())?;
    Some(Ack {
        scope: scope_id(&m["scope"]).ok()?,
        key: (epoch(&m["epoch"]).ok()?, record_id(&m["intent"]).ok()?),
        targets_digest: text("targets_digest").filter(|d| is_digest(d))?,
        milestone: text("milestone")?,
        snapshot: text("snapshot").filter(|s| is_snapshot(s))?,
    })
}

/// The key of a list entry, or of a statement whose `epoch` and `intent`
/// parse, whatever else it holds.
fn key(v: &Value) -> Option<Key> {
    Some((
        epoch(v.get("epoch")?).ok()?,
        record_id(v.get("intent")?).ok()?,
    ))
}

/// The erase-intents a receipt of the scope's accepted epoch covered, by
/// id: those home received in it. §FS-replica.9 item 6
/// §FS-replica.11 item 3
pub fn covered(state: &ScopeState) -> BTreeSet<RecordId> {
    (state.intents.iter().filter_map(key))
        .filter(|(n, _)| *n == state.epoch)
        .map(|(_, id)| id)
        .collect()
}

fn key_value((n, intent): &Key) -> Value {
    json!({"epoch": canonical::decimal(*n), "intent": intent.to_string()})
}

/// Whether a state file's `intents`, `echo` and `rejected` hold entries of
/// their shapes only. §FS-replica.9 item 6
pub fn well_formed([intents, echo, rejected]: &[Vec<Value>; 3]) -> bool {
    let ack = |a: &Value| {
        a.is_null()
            || fields(a, &["snapshot", "verified_at"]).is_ok_and(|m| {
                m["snapshot"].as_str().is_some_and(is_snapshot) && is_time(&m["verified_at"])
            })
    };
    let intent = |e: &Value| {
        fields(e, &["epoch", "intent", "targets_digest", "sent_at", "ack"]).is_ok_and(|m| {
            key(e).is_some()
                && m["targets_digest"].as_str().is_some_and(is_digest)
                && is_time(&m["sent_at"])
                && ack(&m["ack"])
        })
    };
    let echoed = |e: &Value| fields(e, &["epoch", "intent"]).is_ok() && key(e).is_some();
    let why = |e: &Value| e["why"].as_str().and_then(Why::parse).is_some();
    let rejected_ok =
        |e: &Value| fields(e, &["epoch", "intent", "why"]).is_ok() && key(e).is_some() && why(e);
    intents.iter().all(intent)
        && echo.iter().all(echoed)
        && rejected.len() <= MAX_REJECTED
        && rejected.iter().all(rejected_ok)
}

/// Takes into `intents`, as the receipt moves to `head`, each erase-intent
/// of the chain past the stored receipt through `head`, at the accepted
/// epoch, `sent_at` now and `ack` null; one already there is kept, and one
/// whose targets the accepted epoch's carried set holds is not taken, since
/// that epoch never holds them. Run before that receipt is stored, a lost
/// one taken up included, so the two are stored together.
/// §FS-replica.9 item 6 §FS-replica.10 item 6
pub fn cover(s: &mut Scope, head: &Head) {
    let (Some(state), Some(chain)) = (s.state.as_mut(), s.chain.as_ref()) else {
        return;
    };
    let from = state.receipt.as_ref().map_or(1, |r| r.seq + 1);
    let at = canonical::utc_time(crate::failpoint::now());
    let have: BTreeSet<Key> = state.intents.iter().filter_map(key).collect();
    for seq in from..=head.seq {
        let Some(id) = chain.at(seq) else {
            break;
        };
        let r = chain.record(seq);
        if let (Kind::EraseIntent, Some(h)) = (r.kind, &r.erasure) {
            let carried = !h.targets.is_empty() && h.targets.iter().all(|t| s.carried.contains(t));
            if !carried && !have.contains(&(state.epoch, id.clone())) {
                let mut e = key_value(&(state.epoch, id.clone()));
                e["targets_digest"] = erasure::targets_digest(&h.targets).into();
                e["sent_at"] = at.clone().into();
                e["ack"] = Value::Null;
                state.intents.push(e);
            }
        }
    }
}

/// The hello's `acked`: each offered scope's `echo` entries, in the order
/// offered, at most 1024; the rest wait for a later hello.
/// §FS-replica.10 item 6 §FS-replica.4 item 2
pub fn echo(scopes: &[Scope], offer: &[usize]) -> Vec<Acked> {
    let entries = offer.iter().flat_map(|&i| {
        let s = &scopes[i];
        let echo = s.state.as_ref().map_or(&[][..], |x| &x.echo[..]);
        echo.iter().filter_map(key).map(|(epoch, intent)| Acked {
            scope: s.row.id.clone(),
            epoch,
            intent,
        })
    });
    entries.take(MAX_ACKED).collect()
}

/// Writes `verify/statement.json` and its `.sig`, the private copy a
/// relayed statement's verifier runs on, replacing the last.
/// §FS-replica.9 item 6
pub(super) fn private(a: &Relayed, dir: &StateDir) -> io::Result<PathBuf> {
    dir.write_root(&["verify"], "statement.json.sig", &a.sig)?;
    dir.write_root(&["verify"], "statement.json", &a.statement)
}

/// One acknowledgement checked in order: written privately, its verifier
/// run, then its shape and its bindings to `scope`'s `intents`. A verifier
/// whose bytes were not its pin, or a session whose budget is spent before
/// or while it runs, never ran. §FS-replica.10 item 6 §FS-replica.2 item 4
fn check(
    a: &Relayed,
    scope: &ScopeId,
    state: &ScopeState,
    v: &Verifying,
    dir: &StateDir,
) -> Result<Ack, Why> {
    if !v.pinned || Instant::now() >= v.until {
        return Err(Why::NotRun);
    }
    let path = private(a, dir).map_err(|_| Why::NotRun)?;
    match verifier::run_until(v.pin, &path, Env::Inherited, v.until) {
        Auth::NotRun => return Err(Why::NotRun),
        Auth::Rejected => return Err(Why::Signature),
        Auth::Accepted => {}
    }
    let ack = shape(&a.statement).ok_or(Why::Binding)?;
    let entry = state
        .intents
        .iter()
        .find(|e| key(e).as_ref() == Some(&ack.key));
    let digest = entry.is_some_and(|e| e["targets_digest"] == ack.targets_digest.as_str());
    let bound = ack.scope == *scope && digest && ack.milestone == LIVE_REMOVED;
    bound.then_some(ack).ok_or(Why::Binding)
}

/// Stores a passed acknowledgement in its entry, the first one kept, and
/// puts its key on the `echo` list.
fn passed(state: &mut ScopeState, ack: Ack) {
    let at = canonical::utc_time(crate::failpoint::now());
    let entry = state
        .intents
        .iter_mut()
        .find(|e| key(e).as_ref() == Some(&ack.key));
    if let Some(e) = entry.filter(|e| e["ack"].is_null()) {
        e["ack"] = json!({"snapshot": ack.snapshot, "verified_at": at});
    }
    if !state.echo.iter().any(|e| key(e).as_ref() == Some(&ack.key)) {
        state.echo.push(key_value(&ack.key));
    }
}

/// Judges the acknowledgements of the scope's state frame: the entries
/// the hello in `sent` carried leave `echo` first; each that passes is
/// stored and echoed, each other counts in `acks_rejected` and replaces
/// `rejected`. The state is stored once, before anything is echoed; a store
/// that fails ends the scope `io_failed`. Whether a signature was
/// rejected, which is an organization fault. §FS-replica.10 item 6
pub fn verify(
    s: &mut Scope,
    acks: &[Relayed],
    sent: &[Acked],
    v: &Verifying,
    dir: &StateDir,
) -> bool {
    let id = s.row.id.clone();
    let state = s.state.as_mut().expect("an offered scope has its state");
    let before = state.clone();
    let gone: BTreeSet<Key> = sent
        .iter()
        .filter(|a| a.scope == id)
        .map(|a| (a.epoch, a.intent.clone()))
        .collect();
    state
        .echo
        .retain(|e| key(e).is_none_or(|k| !gone.contains(&k)));
    let (mut rejected, mut count, mut fault) = (Vec::new(), 0, false);
    for a in acks {
        match check(a, &id, state, v, dir) {
            Ok(ack) => passed(state, ack),
            Err(why) => {
                count += 1;
                fault |= why == Why::Signature;
                let named = serde_json::from_slice(&a.statement).ok();
                if let Some(k) = named.as_ref().and_then(key) {
                    if rejected.len() < MAX_REJECTED {
                        let mut v = key_value(&k);
                        v["why"] = why.as_str().into();
                        rejected.push(v);
                    }
                }
            }
        }
    }
    state.rejected = rejected;
    let stored = *state == before || dir.store(&id, state).is_ok();
    s.acks_rejected += count;
    if !stored && s.ended.as_ref().is_none_or(|e| e.status.ok()) {
        s.ended = Some(Ended::code("io_failed", None));
    }
    fault
}
