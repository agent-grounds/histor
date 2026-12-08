//! The sender's judgement of home's state frames, against its own chain at
//! the cut and its stored receipt, in a fixed order: regressed, diverged,
//! behind, then a lost receipt taken up, then what to send, or `held` when
//! home holds the offer and records past it wait. Home's word never
//! moves the receipt past the offer, and a verdict that does not fit home's
//! own head is a frame outside the protocol. §FS-replica.9 item 5
//! §FS-replica.4 item 3

use super::ack_verify;
use super::frame::Type;
use super::output::{Detail, Ended, Status};
use super::proto::{parse, Refused};
use super::send::{Scope, Stop};
use super::state::StateDir;
use super::state_frame::{State, Verdict};
use super::transport::Transport;
use crate::model::ids::ScopeId;

/// What a judged scope does after its repair pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Nothing: the scope has ended.
    Skip,
    /// Units from this `seq` through the offer.
    Send { from: u64 },
}

/// The state frame of `scope`, next in the hello's order; a scope-less
/// refusal in its place ends the session. §FS-replica.4 item 3
pub fn recv_state(t: &mut Transport, scope: &ScopeId) -> Result<State, Stop> {
    let (kind, payload) = t.recv()?;
    let v = parse(&payload).map_err(|_| Stop::Violation)?;
    match kind {
        Type::State => {
            let st = State::from_value(&v).map_err(|_| Stop::Violation)?;
            match &st.scope == scope {
                true => Ok(st),
                false => Err(Stop::Violation),
            }
        }
        Type::Refused => Err(session_refused(&v)),
        _ => Err(Stop::Violation),
    }
}

/// A refusal that names no scope ends the session with its code; one that
/// names a scope is out of sequence here. §FS-replica.4 item 1
pub fn session_refused(v: &serde_json::Value) -> Stop {
    match Refused::from_value(v) {
        Ok(r) if r.scope.is_none() => {
            Stop::Refused(r.code.as_str(), Detail::of_wire(r.detail.as_ref()))
        }
        _ => Stop::Violation,
    }
}

fn end(s: &mut Scope, code: &'static str) -> Result<Plan, Stop> {
    s.ended = Some(Ended::code(code, None));
    Ok(Plan::Skip)
}

/// Judges one state frame. §FS-replica.9 item 5 §FS-replica.8 item 2
pub fn judge(s: &mut Scope, st: &State, dir: &StateDir) -> Result<Plan, Stop> {
    if st.repair && !matches!(st.verdict, Verdict::Send | Verdict::Noop) {
        return Err(Stop::Violation);
    }
    if st.verdict == Verdict::Refused {
        let code = st.code.map_or("replica_refused", |c| c.as_str());
        if s.ended.is_none() {
            s.ended = Some(Ended::home(code, None));
        }
        return Ok(Plan::Skip);
    }
    let epoch = s.state.as_ref().map(|x| x.epoch);
    if st.epoch != epoch {
        return Err(Stop::Violation);
    }
    if s.ended.is_some() {
        return Ok(Plan::Skip);
    }
    let chain = s.chain.as_ref().expect("an unrefused scope has its chain");
    let cut = chain.head();
    // Records past the offer wait on the hold or a unit's end. §FS-replica.9 item 7
    let waits = cut.seq > s.offer.as_ref().map_or(0, |o| o.seq);
    let receipt = s.state.as_ref().and_then(|x| x.receipt.clone());
    let home = st.head.clone();
    if let Some(r) = &receipt {
        if home.as_ref().is_none_or(|h| h.seq < r.seq) {
            return end(s, "replica_home_regressed");
        }
    }
    let forked = home
        .as_ref()
        .is_some_and(|h| h.seq <= cut.seq && !chain.holds(h));
    if st.verdict == Verdict::Diverged || forked {
        return end(s, "replica_diverged");
    }
    let behind = match (&home, &s.offer) {
        (Some(h), Some(o)) => h.seq > o.seq,
        (Some(h), None) => h.seq > 0,
        (None, _) => false,
    };
    if behind {
        return end(s, "replica_behind");
    }
    // A head past the receipt, on the chain and within the offer: a receipt
    // lost on the way, stored before anything is sent from it.
    if let Some(h) = home
        .as_ref()
        .filter(|h| h.seq > receipt.as_ref().map_or(0, |r| r.seq))
    {
        ack_verify::cover(s, h);
        s.state().receipt = Some(h.clone());
        let state = s.state().clone();
        if dir.store(&s.row.id, &state).is_err() {
            return end(s, "io_failed");
        }
    }
    let from = home.map_or(1, |h| h.seq + 1);
    let send = s.offer.as_ref().is_some_and(|o| from <= o.seq);
    match (send, st.verdict) {
        (true, Verdict::Send) => Ok(Plan::Send { from }),
        (false, Verdict::Noop) => {
            s.ended = Some(Ended::ok(if waits { Status::Held } else { Status::Noop }));
            Ok(Plan::Skip)
        }
        _ => Err(Stop::Violation),
    }
}
