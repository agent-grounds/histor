//! `histor replica send`: each configured scope read from a consistent cut,
//! offered in one hello, judged against home's state frame and sent unit by
//! unit, each receipt stored before the next unit; then one result per
//! scope, the run log and the rotation. The origin is never written.
//! §FS-replica.9 §FS-replica.5 §FS-replica.4 items 2-4

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::SystemTime;

use serde_json::json;

use super::config::{Config, Row};
use super::cut::Chain;
use super::frame::Type;
use super::hello::{Hello, KindName, Offered};
use super::judge::{self, Plan};
use super::origin::Origin;
use super::output::{Detail, Ended, Report, Status};
use super::proto::{empty, Head};
use super::state::{ScopeState, StateDir};
use super::transport::{Broken, Transport};
use super::{exchange, repair};
use crate::store::canonical;

/// How the protocol travels. §FS-replica.1 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    /// A child program, an absolute path, and its arguments.
    Via(PathBuf, Vec<OsString>),
    /// Histor's own stdin and stdout, for a forced command.
    Stdio,
}

/// Why a session stopped before `bye`. §FS-replica.9 items 5 and 8
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The transport failed, stalled or hit the deadline.
    Transport,
    /// Home sent a frame outside the protocol, or asked what it may not.
    Violation,
    /// Home refused the session, with its code and detail.
    Refused(&'static str, Option<Detail>),
}

impl From<Broken> for Stop {
    fn from(b: Broken) -> Stop {
        match b {
            Broken::Transport => Stop::Transport,
            Broken::Violation => Stop::Violation,
        }
    }
}

/// The limits a unit is sized against: the smaller of home's state frame
/// and the sender's own. §FS-replica.5 item 4
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_record: u64,
    pub max_object: u64,
    pub session: u64,
}

/// One scope as the run carries it.
pub struct Scope<'c> {
    pub row: &'c Row,
    pub origin: Origin,
    /// Its durable state; `None` when it cannot be read, and the scope is
    /// then not offered.
    pub state: Option<ScopeState>,
    /// The chain at the cut, when the vault could be read and its genesis
    /// is the configured id.
    pub chain: Option<Chain>,
    pub eligible: Option<Head>,
    pub offer: Option<Head>,
    pub ended: Option<Ended>,
    pub units: u64,
    pub erased_in_flight: u64,
}

impl Scope<'_> {
    /// Whether the scope ended other than `sent`, `noop` or `held`: it then
    /// serves no repair id. §FS-replica.8 item 2
    pub fn refused(&self) -> bool {
        self.ended.as_ref().is_some_and(|e| !e.status.ok())
    }

    /// The receipt's `seq`: the receipted range is the records at or below it.
    pub fn receipted(&self) -> Option<u64> {
        self.state.as_ref()?.receipt.as_ref().map(|h| h.seq)
    }

    pub fn state(&mut self) -> &mut ScopeState {
        self.state.as_mut().expect("an offered scope has its state")
    }

    fn report(&self) -> Report {
        let failed = Ended::code("transport_failed", None);
        Report {
            scope: self.row.id.clone(),
            epoch: self.state.as_ref().map_or(1, |s| s.epoch),
            ended: self.ended.clone().unwrap_or(failed),
            receipt: self.state.as_ref().and_then(|s| s.receipt.clone()),
            eligible: self.eligible.clone(),
            units: self.units,
            erased_in_flight: self.erased_in_flight,
            acks_rejected: 0,
        }
    }
}

/// Reads one scope before the transport starts: its state, then the cut.
/// The eligible head is the cut's, past genesis; the offer is the later of
/// it and the receipt, which must still be on the chain.
/// §FS-replica.4 item 2 §FS-replica.5 item 2 §FS-replica.9 items 3-4
fn prepare<'c>(row: &'c Row, config: &Config, dir: &StateDir) -> Scope<'c> {
    let mut s = Scope {
        row,
        origin: Origin::new(&row.vault, config.origin_uid, config.max_record_bytes),
        state: dir.scope(&row.id).ok(),
        chain: None,
        eligible: None,
        offer: None,
        ended: None,
        units: 0,
        erased_in_flight: 0,
    };
    let Some(state) = &s.state else {
        s.ended = Some(Ended::code("io_failed", None));
        return s;
    };
    let receipt = state.receipt.clone();
    match Chain::read(&s.origin, &row.id) {
        Err(f) => s.ended = Some(f.ended()),
        Ok(chain) => {
            let cut = chain.head();
            s.eligible = (cut.seq > 0).then_some(cut.clone());
            if let Some(r) = receipt.as_ref().filter(|r| !chain.holds(r)) {
                let truncated = cut.seq < r.seq;
                s.ended = Some(super::origin::Fault::Rewritten { truncated }.ended());
            }
            s.chain = Some(chain);
        }
    }
    s.offer = match (s.eligible.clone(), receipt) {
        (Some(e), Some(r)) if r.seq > e.seq => Some(r),
        (e, r) => e.or(r),
    };
    s
}

/// The hello entry of a scope whose state was read. §FS-replica.4 item 2
fn offered(s: &Scope) -> Offered {
    let state = s.state.as_ref().expect("an offered scope has its state");
    let past = s.receipted().map_or(1, |r| r + 1);
    let kinds = match (&s.chain, &s.offer, &s.ended) {
        (Some(c), Some(o), None) if o.seq >= past => c.kinds(past, o.seq),
        _ => Vec::new(),
    };
    Offered {
        scope: s.row.id.clone(),
        epoch: state.epoch,
        origin: s.chain.as_ref().map(Chain::head),
        offer: s.offer.clone(),
        sticky: None,
        kinds: kinds.into_iter().map(KindName::of).collect(),
    }
}

/// Runs one send over `form` and returns one result per scope, in the
/// order offered: `rows` from the stored rotation on. §FS-replica.9 items 6-7
pub fn run(config: &Config, rows: &[&Row], form: &Form, dir: &StateDir) -> Vec<Report> {
    let at = canonical::utc_time(SystemTime::now());
    let first = dir
        .rotation()
        .and_then(|id| rows.iter().position(|r| r.id == id))
        .unwrap_or(0);
    let order: Vec<&Row> = rows[first..]
        .iter()
        .chain(&rows[..first])
        .copied()
        .collect();
    let mut scopes: Vec<Scope> = order.iter().map(|r| prepare(r, config, dir)).collect();
    let started = match form {
        Form::Via(program, args) => Transport::spawn(program, args),
        Form::Stdio => Ok(Transport::stdio()),
    };
    match started {
        Err(_) => finish(&mut scopes, None, Stop::Transport),
        Ok(mut t) => {
            let mut current = None;
            if let Err(stop) = session(&mut t, &mut scopes, config, dir, &mut current) {
                let stop = match stop {
                    Stop::Transport => answered(&mut t),
                    other => other,
                };
                finish(&mut scopes, current, stop);
            }
            t.late.apply(&mut scopes, dir);
            t.close();
        }
    }
    let reports: Vec<Report> = scopes.iter().map(Scope::report).collect();
    let values: Vec<_> = reports.iter().map(Report::to_value).collect();
    let _ = dir.log(&at, &values);
    if rows.len() == config.scopes.len() && order.len() > 1 {
        let _ = dir.set_rotation(&order[1].id);
    }
    reports
}

/// A session whose write failed: home's scope-less refusal, read from what
/// it sent before it closed, names why; otherwise the transport failed.
/// §FS-replica.9 item 8
fn answered(t: &mut Transport) -> Stop {
    while let Some(payload) = t.refusal() {
        let refused = super::proto::parse(&payload).map(|v| judge::session_refused(&v));
        if let Ok(stop @ Stop::Refused(..)) = refused {
            return stop;
        }
    }
    Stop::Transport
}

/// Ends every scope a stopped session left unended. The scope it stopped
/// in names a violation as `protocol_violation`. §FS-replica.9 items 5 and 8
fn finish(scopes: &mut [Scope], current: Option<usize>, stop: Stop) {
    if let (Stop::Violation, Some(i)) = (&stop, current) {
        let detail = Some(Detail::ProtocolViolation);
        scopes[i].ended = Some(Ended::code("replica_refused", detail));
    }
    let ended = match stop {
        Stop::Transport => Ended::code("transport_failed", None),
        Stop::Violation => Ended::code("replica_refused", None),
        Stop::Refused(code, detail) => Ended::home(code, detail),
    };
    for s in scopes.iter_mut().filter(|s| s.ended.is_none()) {
        s.ended = Some(ended.clone());
    }
}

/// The session: the hello, every state frame judged, then each offered
/// scope's repair pages and units to its `next`, and `bye`, after which a
/// late refusal may still be read. §FS-replica.4 items 3-4
/// §FS-replica.8 item 2
fn session(
    t: &mut Transport,
    scopes: &mut [Scope],
    config: &Config,
    dir: &StateDir,
    current: &mut Option<usize>,
) -> Result<(), Stop> {
    let offer: Vec<usize> = (0..scopes.len())
        .filter(|i| scopes[*i].state.is_some())
        .collect();
    let hello = Hello {
        histor: env!("CARGO_PKG_VERSION").to_string(),
        max_record_bytes: config.max_record_bytes,
        scopes: offer.iter().map(|i| offered(&scopes[*i])).collect(),
        acked: Vec::new(),
    };
    t.send_json(Type::Hello, &hello.to_value())?;
    let mut states = Vec::new();
    for &i in &offer {
        *current = Some(i);
        states.push(judge::recv_state(t, &scopes[i].row.id)?);
    }
    let mut plans = Vec::new();
    for (&i, st) in offer.iter().zip(&states) {
        *current = Some(i);
        plans.push(judge::judge(&mut scopes[i], st, dir)?);
    }
    for ((&i, st), plan) in offer.iter().zip(&states).zip(plans) {
        *current = Some(i);
        let s = &mut scopes[i];
        if st.repair {
            repair::pages(t, s, st.max_object_bytes.min(config.max_object_bytes), dir)?;
        }
        if let (Plan::Send { from }, None) = (plan, &s.ended) {
            let limits = Limits {
                max_record: st.max_record_bytes.min(config.max_record_bytes),
                max_object: st.max_object_bytes.min(config.max_object_bytes),
                session: st.session_bytes,
            };
            exchange::units(t, s, from, limits, dir)?;
        }
        if s.ended.is_none() {
            s.ended = Some(Ended::ok(match s.units {
                0 => Status::Held,
                _ => Status::Sent,
            }));
        }
        t.send_json(Type::Next, &empty())?;
    }
    *current = None;
    t.send_json(Type::Bye, &json!({}))?;
    t.linger();
    Ok(())
}
