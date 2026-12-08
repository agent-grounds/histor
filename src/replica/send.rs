//! `histor replica send`: each configured scope read from a consistent cut
//! and observed before the transport starts, offered in one hello with its
//! sticky code, judged against home's state frame and sent unit by unit
//! through the eligible head, each receipt stored before the next unit; then
//! one result per scope, the codes that stick, the run log and the rotation.
//! The hello echoes the verified acknowledgements, and those a state frame
//! relays are judged before any unit. The origin is never written.
//! §FS-replica.9 §FS-replica.5 §FS-replica.4 items 2-4 §FS-replica.13 item 6
//! §FS-replica.10 item 6

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use serde_json::json;

use super::config::{Config, Row};
use super::frame::Type;
use super::hello::Hello;
use super::hold;
use super::judge::{self, Plan};
use super::output::{Detail, Ended, Report, Status};
use super::proto::empty;
use super::resume::{self, Cause, Faults};
pub use super::scope::Scope;
use super::scope::{self, offered, prepare, stick, Org};
use super::state::StateDir;
use super::transport::{Broken, Transport};
use super::{accept, ack_verify, acks, exchange, faults, repair};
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
    /// Home sent a frame outside the protocol.
    Violation,
    /// Home asked for what §FS-replica.9 item 5 forbids: a violation that
    /// is also a fault of the organization. §FS-replica.13 item 6
    Forbidden,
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

/// Runs one send over `form` under a hold of `hold_hours` and returns one
/// result per scope, in the order offered: `rows` from the stored rotation
/// on. Every configured scope is observed, the rows `--scope` leaves out
/// too. Faults that cannot be read offer no scope. §FS-replica.9 items 3, 6
/// and 7 §FS-replica.13 item 6
pub fn run(
    config: &Config,
    rows: &[&Row],
    form: &Form,
    dir: &StateDir,
    hold_hours: u64,
) -> Vec<Report> {
    let now = SystemTime::now();
    let at = canonical::utc_time(now);
    let first = dir
        .rotation()
        .and_then(|id| rows.iter().position(|r| r.id == id))
        .unwrap_or(0);
    let order: Vec<&Row> = rows[first..]
        .iter()
        .chain(&rows[..first])
        .copied()
        .collect();
    let read = Faults::read(dir);
    let org = read.as_ref().ok().and_then(Faults::sticky);
    let hold = hold::hours(hold_hours);
    let mut scopes: Vec<Scope> = (order.iter())
        .map(|r| prepare(r, config, dir, hold, &org))
        .collect();
    for row in (config.scopes.iter()).filter(|r| !rows.iter().any(|s| s.id == r.id)) {
        scope::observe(row, config, dir, hold);
    }
    let mut faults = read.unwrap_or_else(|()| {
        for s in &mut scopes {
            (s.state, s.ended) = (None, Some(Ended::code("io_failed", None)));
        }
        Faults::default()
    });
    let started = match form {
        Form::Via(program, args) => Transport::spawn(program, args),
        Form::Stdio => Ok(Transport::stdio()),
    };
    match started {
        Err(_) => finish(&mut scopes, None, Stop::Transport),
        Ok(mut t) => {
            let mut current = None;
            let org = (&mut faults, &org);
            if let Err(stop) = session(&mut t, &mut scopes, config, dir, &mut current, org) {
                let stop = match stop {
                    Stop::Transport => answered(&mut t),
                    other => other,
                };
                let forbidden = current.filter(|_| stop == Stop::Forbidden);
                finish(&mut scopes, current, stop);
                if let Some(i) = forbidden {
                    record(&mut scopes[i], config, dir, &mut faults);
                }
            }
            t.late.apply(&mut scopes, dir);
            t.close();
        }
    }
    for s in &mut scopes {
        stick(s, dir);
    }
    let reports: Vec<Report> = scopes.iter().map(Scope::report).collect();
    let values: Vec<_> = reports.iter().map(Report::to_value).collect();
    let hold = match hold_hours {
        0 => "0".to_string(),
        h => format!("{h}h"),
    };
    let _ = dir.log(&at, &hold, &values);
    if rows.len() == config.scopes.len() && order.len() > 1 {
        let _ = dir.set_rotation(&order[1].id);
    }
    reports
}

/// Appends the fault a forbidden request on `s` made. One that cannot be
/// appended ends the scope `io_failed`, its own code stored first, so the
/// run says the fault went unrecorded. §FS-replica.13 item 6
fn record(s: &mut Scope, config: &Config, dir: &StateDir, faults: &mut Faults) {
    let fault = (Cause::Request, &s.row.id, s.epoch());
    let at = canonical::utc_time(SystemTime::now());
    if faults.add(dir, &config.organization, fault, &at).is_err() {
        stick(s, dir);
        s.ended = Some(Ended::code("io_failed", None));
    }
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
/// in names a violation as `protocol_violation`, unless it keeps its own
/// sticky code. §FS-replica.9 items 5 and 8 §FS-replica.13 item 6
fn finish(scopes: &mut [Scope], current: Option<usize>, stop: Stop) {
    if let (Stop::Violation | Stop::Forbidden, Some(i)) = (&stop, current) {
        if !scopes[i].own() {
            let detail = Some(Detail::ProtocolViolation);
            scopes[i].ended = Some(Ended::code("replica_refused", detail));
        }
    }
    let ended = match stop {
        Stop::Transport => Ended::code("transport_failed", None),
        Stop::Violation | Stop::Forbidden => Ended::code("replica_refused", None),
        Stop::Refused(code, detail) => Ended::home(code, detail),
    };
    for s in scopes.iter_mut().filter(|s| s.ended.is_none()) {
        s.ended = Some(ended.clone());
    }
}

/// The session: the hello, echoing the verified acknowledgements, every
/// state frame, a resume the first carries read while the organization is
/// sticky, each frame judged, the acknowledgements each relays judged before
/// any unit, then each offered scope's repair pages and units to its `next`,
/// and `bye`, after which a late refusal may still be read.
/// §FS-replica.4 items 3-4 §FS-replica.8 item 2 §FS-replica.13 item 6
/// §FS-replica.10 item 6
fn session(
    t: &mut Transport,
    scopes: &mut [Scope],
    config: &Config,
    dir: &StateDir,
    current: &mut Option<usize>,
    (faults, org): (&mut Faults, &Org),
) -> Result<(), Stop> {
    let offer: Vec<usize> = (0..scopes.len())
        .filter(|i| scopes[*i].state.is_some())
        .collect();
    let acked = ack_verify::echo(scopes, &offer);
    let hello = Hello {
        histor: env!("CARGO_PKG_VERSION").to_string(),
        max_record_bytes: config.max_record_bytes,
        scopes: offer.iter().map(|i| offered(&scopes[*i], org)).collect(),
        acked: acked.clone(),
    };
    t.send_json(Type::Hello, &hello.to_value())?;
    let (mut states, mut relayed) = (Vec::new(), 0);
    for (n, &i) in offer.iter().enumerate() {
        *current = Some(i);
        let st = judge::recv_state(t, &scopes[i].row.id)?;
        if n > 0 && st.resume.is_some() {
            return Err(Stop::Violation);
        }
        // No more acknowledgements in a session than home reads. §FS-replica.10 item 6
        relayed += st.acks.len();
        if relayed > acks::MAX_ACKS {
            return Err(Stop::Violation);
        }
        states.push(st);
    }
    if let Some(r) = states.first().and_then(|st| st.resume.as_ref()) {
        resume::resume(dir, config, faults, r, t.left());
    }
    let mut plans = Vec::new();
    for (&i, st) in offer.iter().zip(&states) {
        *current = Some(i);
        plans.push(judge::judge(&mut scopes[i], st, dir)?);
    }
    // Every acknowledgement is judged, within the session's budget, and a
    // fault recorded, before any unit. §FS-replica.10 item 6 §FS-replica.13 item 6
    let v = ack_verify::Verifying::start(&config.ack_verifier);
    let mut faulted: Vec<(usize, Cause)> = offer
        .iter()
        .zip(&states)
        .filter(|(&i, st)| ack_verify::verify(&mut scopes[i], &st.acks, &acked, &v, dir))
        .map(|(&i, _)| (i, Cause::Ack))
        .collect();
    // An epoch's control is accepted, or its fault recorded, before any
    // unit too. §FS-replica.11 item 3
    let relayed: Vec<_> = offer.iter().copied().zip(&states).collect();
    let until = Instant::now() + t.left();
    faulted.extend(accept::accept(scopes, &relayed, config, dir, until));
    faults::stick(scopes, &faulted, (&config.organization, faults), dir);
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
