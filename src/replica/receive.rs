//! The receiver's session: the connection's entry, the session lock, the
//! reclaim of dead sessions' buffers, then the frames. Home answers the
//! hello with one state frame per offered scope and takes the scopes in
//! the hello's order, each ended by `next`, until `bye`, admitting each
//! `send` scope's units. Stdout carries frames only, and a session-level
//! refusal is one scope-less `refused` frame, sent when the channel allows,
//! and one line of the sessions ledger. §FS-replica.4 §FS-replica.1 item 2
//! §FS-replica.7 item 2

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

use super::acks;
use super::admit_session::{self, Session};
use super::control::Suspension;
use super::enroll::{Enrollment, Receiver};
use super::frame::{self, Header, Type};
use super::guard::{self, Of, Process};
use super::hello::{Hello, Refusal};
use super::layout;
use super::ledger::Event;
use super::limits::{Budget, Progress};
use super::proto::{is_empty, parse, Code, Detail, Limit, Refused};
use super::verdict;

/// A session-level refusal or failure: its code, exit 1.
pub type Failed = &'static str;

/// How a session ended without a refusal: exit 0. §FS-cli.4
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Bye,
    /// End of input after the hello. §FS-replica.4 item 5
    EndOfInput,
}

/// What the session leaves for its ledger: how it ended, and how many
/// offered scopes home has not enrolled, a count with no name.
/// §FS-replica.7 item 2
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub ended: Ended,
    pub unenrolled: usize,
}

/// A started session: its entry, and the session lock held while it lives.
struct Started<'e> {
    pub entry: &'e Receiver,
    _lock: File,
}

/// Starts a session: the entry whose uid is the process's, else
/// `scope_forbidden`, written to a retired entry's sessions ledger; its
/// `session_lock`, root's, taken without waiting, else `lock_failed`; then
/// the buffers of dead sessions removed. Nothing is read from the peer
/// first. §FS-replica.2 item 5 §FS-replica.13 item 1 §FS-replica.3 item 3
fn start<'e>(e: &'e Enrollment, p: &Process) -> Result<Started<'e>, Failed> {
    let Some(entry) = e.receiver(p.uid()) else {
        let code = "scope_forbidden";
        return Err(e.retired(p.uid()).map_or(code, |r| logged(r, code)));
    };
    // The site creates the lock; a missing one is never made here.
    let lock = guard::open(&entry.session_lock, Of::Lock, p)
        .map_err(|_| ())
        .and_then(|l| l.try_lock().map(|_| l).map_err(|_| ()));
    let Ok(lock) = lock else {
        return Err(logged(entry, "lock_failed"));
    };
    reclaim(&entry.incoming);
    Ok(Started { entry, _lock: lock })
}

/// Writes a session refusal to the sessions ledger, and returns its code.
/// §FS-replica.7 item 2
fn logged(entry: &Receiver, code: Failed) -> Failed {
    let detail = detail(code);
    let e = Event::Refused {
        code: Code::of(code),
        detail: detail.as_ref(),
        seq: None,
    };
    admit_session::ledger(entry).sessions(&e);
    code
}

/// The one typed detail a session refusal carries: a record frame over the
/// session's `max_record_bytes` is `unit_too_large` with `limit: record`.
/// §FS-replica.4 item 5
fn detail(code: Failed) -> Option<Detail> {
    (code == "unit_too_large").then_some(Detail::Limit(Limit::Record))
}

/// Removes every session directory under `incoming` whose flock is free:
/// its session is dead. It passes over any entry not named as an epoch's
/// or a session's, and any that is not a directory. Best effort: one left
/// is removed by a later session. §FS-replica.3 item 3 §FS-replica.14 item 5
pub(super) fn reclaim(incoming: &Path) {
    let dirs = |p: &Path| {
        fs::read_dir(p)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|d| d.file_type().is_ok_and(|t| t.is_dir()))
    };
    for epoch in dirs(incoming) {
        if layout::parse_epoch_name(&epoch.file_name().to_string_lossy()).is_none() {
            continue;
        }
        for session in dirs(&epoch.path()) {
            if !layout::is_session_name(&session.file_name().to_string_lossy()) {
                continue;
            }
            let Ok(dir) = File::open(session.path()) else {
                continue;
            };
            if dir.try_lock().is_ok() {
                let _ = fs::remove_dir_all(session.path());
            }
        }
    }
}

/// Sends a scope-less `refused` and returns its code. The channel may be
/// gone, so a failed write changes nothing. §FS-cli.5 item 1
fn refuse(w: &mut impl Write, code: Failed) -> Failed {
    let refused = Refused {
        detail: detail(code),
        ..Refused::session(code)
    };
    let _ = frame::write_json(w, Type::Refused, &refused.to_value());
    let _ = w.flush();
    code
}

/// Reads the next header and judges its sequence from its type, then its
/// length, before any payload byte: a record over `record`, the session's
/// `max_record_bytes`, is `unit_too_large`. `None` is end of input.
/// §FS-replica.4 item 5 §FS-replica.6 item 1
pub(super) fn next(
    r: &mut impl Read,
    allowed: &[Type],
    record: u64,
) -> Result<Option<Header>, Failed> {
    let h = match frame::read_header(r) {
        Ok(h) => h,
        Err(frame::Error::End | frame::Error::Truncated) => return Ok(None),
        Err(frame::Error::Io(_)) => return Err("io_failed"),
        Err(_) => return Err("protocol_violation"),
    };
    if !allowed.contains(&h.kind) {
        return Err("protocol_violation");
    }
    match h.check(record) {
        Err(_) if h.kind == Type::Record => Err("unit_too_large"),
        Err(_) => Err("protocol_violation"),
        Ok(()) => Ok(Some(h)),
    }
}

/// A checked header's payload, parsed. `None` is end of input.
pub(super) fn payload(r: &mut impl Read, h: &Header) -> Result<Option<serde_json::Value>, Failed> {
    match frame::read_payload(r, h) {
        Ok(bytes) => parse(&bytes).map(Some).map_err(|_| "protocol_violation"),
        Err(frame::Error::Io(_)) => Err("io_failed"),
        Err(_) => Ok(None),
    }
}

/// Starts and serves one session; a refusal at either is sent as a
/// scope-less `refused`, so a peer of a uid home has no entry for reads
/// `scope_forbidden` before any frame of its is read. §FS-replica.2 item 5
pub fn run(
    e: &Enrollment,
    p: &Process,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<Summary, Failed> {
    watched(e, p, r, w, &Progress::new())
}

/// [`run`], its progress shared with the watchdog `receive` starts.
/// §FS-replica.13 item 1
pub fn watched(
    e: &Enrollment,
    p: &Process,
    r: &mut impl Read,
    w: &mut impl Write,
    progress: &Arc<Progress>,
) -> Result<Summary, Failed> {
    let s = start(e, p).map_err(|code| refuse(w, code))?;
    session(s.entry, p, r, w, progress).map_err(|code| refuse(w, logged(s.entry, code)))
}

/// Serves one session on `r` and `w`, once it has started: the hello, its
/// state frames, then each scope to its `next`, and `bye`. A refusal that
/// ends the session is sent as a scope-less `refused` and returned.
/// §FS-replica.4 items 3-5
pub(super) fn serve(
    entry: &Receiver,
    p: &Process,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<Summary, Failed> {
    session(entry, p, r, w, &Progress::new()).map_err(|code| refuse(w, logged(entry, code)))
}

fn session(
    entry: &Receiver,
    p: &Process,
    r: &mut impl Read,
    w: &mut impl Write,
    progress: &Arc<Progress>,
) -> Result<Summary, Failed> {
    // End of input before the hello is complete is a violation.
    let h = next(r, &[Type::Hello], 0)?.ok_or("protocol_violation")?;
    let bytes = frame::read_payload(r, &h).map_err(|e| match e {
        frame::Error::Io(_) => "io_failed",
        _ => "protocol_violation",
    })?;
    let hello = Hello::decode(&bytes).map_err(|e| match e {
        Refusal::Unsupported => "protocol_unsupported",
        Refusal::Malformed(_) => "protocol_violation",
    })?;
    let suspended = Suspension::read(&entry.control);
    let ledger = admit_session::ledger(entry);
    acks::echoed(entry, &hello.acked);
    let mut relay = acks::Relay::read(entry, &hello.scopes, p);
    let (mut unenrolled, mut scopes) = (0, Vec::with_capacity(hello.scopes.len()));
    for o in &hello.scopes {
        let (state, opened) = verdict::state(entry, p, hello.max_record_bytes, o, &suspended);
        let mut state = relay.fill(state);
        frame::write_json(w, Type::State, &state.to_value()).map_err(|_| "io_failed")?;
        // What it relayed is sent; admission keeps none of it. §FS-replica.10 item 5
        (state.acks, state.resume) = (Vec::new(), None);
        match entry.row(&o.scope) {
            None => unenrolled += 1,
            Some(row) => {
                let e = Event::Offered {
                    verdict: state.verdict,
                    code: state.code,
                    head: state.head.as_ref(),
                    origin: o.origin.as_ref(),
                    sticky: o.sticky.as_ref(),
                };
                ledger.epoch(&row.id, row.epoch, &e);
            }
        }
        scopes.push((state, opened));
    }
    w.flush().map_err(|_| "io_failed")?;
    if unenrolled > 0 {
        let count = unenrolled as u64;
        ledger.sessions(&Event::Unenrolled { count });
    }
    let day = ledger.day(crate::failpoint::now());
    let mut s = Session {
        entry,
        progress: progress.clone(),
        budget: Budget::new(entry.limits, day),
        ledger,
        max_record: entry.limits.max_record_bytes.min(hello.max_record_bytes),
    };
    let ended = |ended| Ok(Summary { ended, unenrolled });
    for (state, opened) in scopes {
        if !admit_session::scope(&mut s, &state, opened, r, w)? {
            return ended(Ended::EndOfInput);
        }
    }
    match next(r, &[Type::Bye], 0)? {
        Some(h) => match payload(r, &h)? {
            Some(v) => is_empty(&v)
                .map_err(|_| "protocol_violation")
                .and(ended(Ended::Bye)),
            None => ended(Ended::EndOfInput),
        },
        None => ended(Ended::EndOfInput),
    }
}
