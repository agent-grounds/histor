//! The receiver's session: the connection's entry, the session lock, the
//! reclaim of dead sessions' buffers, then the frames. Home answers the
//! hello with one state frame per offered scope and takes the scopes in
//! the hello's order, each ended by `next`, until `bye`. Stdout carries
//! frames only, and a session-level refusal is one scope-less `refused`
//! frame, sent when the channel allows. Admission is not built yet, so a
//! scope's units are out of sequence. §FS-replica.4 §FS-replica.1 item 2

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use super::enroll::{Enrollment, Receiver};
use super::frame::{self, Header, Type};
use super::guard::{self, Of, Process};
use super::hello::{Hello, Refusal};
use super::layout;
use super::proto::{abort_scope, is_empty, parse, Refused};
use super::verdict;
use crate::model::ids::ScopeId;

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
/// `scope_forbidden`; its `session_lock`, root's, taken without waiting,
/// else `lock_failed`; then the buffers of dead sessions removed. Nothing
/// is read from the peer first. §FS-replica.2 item 5 §FS-replica.13 item 1
/// §FS-replica.3 item 3
fn start<'e>(e: &'e Enrollment, p: &Process) -> Result<Started<'e>, Failed> {
    let entry = e.receiver(p.uid()).ok_or("scope_forbidden")?;
    // The site creates the lock; a missing one is never made here.
    let lock = guard::open(&entry.session_lock, Of::Lock, p).map_err(|_| "lock_failed")?;
    lock.try_lock().map_err(|_| "lock_failed")?;
    reclaim(&entry.incoming);
    Ok(Started { entry, _lock: lock })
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
    let _ = frame::write_json(w, Type::Refused, &Refused::session(code).to_value());
    let _ = w.flush();
    code
}

/// Reads the next header and judges its sequence from its type, then its
/// length, before any payload byte. `None` is end of input.
/// §FS-replica.4 item 5
fn next(r: &mut impl Read, allowed: &[Type]) -> Result<Option<Header>, Failed> {
    let h = match frame::read_header(r) {
        Ok(h) => h,
        Err(frame::Error::End | frame::Error::Truncated) => return Ok(None),
        Err(frame::Error::Io(_)) => return Err("io_failed"),
        Err(_) => return Err("protocol_violation"),
    };
    if !allowed.contains(&h.kind) {
        return Err("protocol_violation");
    }
    // No record is in sequence until admission, so the record cap is moot.
    h.check(0).map_err(|_| "protocol_violation")?;
    Ok(Some(h))
}

/// A checked header's payload, parsed. `None` is end of input.
fn payload(r: &mut impl Read, h: &Header) -> Result<Option<serde_json::Value>, Failed> {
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
    let s = start(e, p).map_err(|code| refuse(w, code))?;
    serve(s.entry, p, r, w)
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
    session(entry, p, r, w).map_err(|code| refuse(w, code))
}

fn session(
    entry: &Receiver,
    p: &Process,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<Summary, Failed> {
    // End of input before the hello is complete is a violation.
    let h = next(r, &[Type::Hello])?.ok_or("protocol_violation")?;
    let bytes = frame::read_payload(r, &h).map_err(|e| match e {
        frame::Error::Io(_) => "io_failed",
        _ => "protocol_violation",
    })?;
    let hello = Hello::decode(&bytes).map_err(|e| match e {
        Refusal::Unsupported => "protocol_unsupported",
        Refusal::Malformed(_) => "protocol_violation",
    })?;
    let mut unenrolled = 0;
    for o in &hello.scopes {
        unenrolled += usize::from(entry.row(&o.scope).is_none());
        let state = verdict::state(entry, p, hello.max_record_bytes, o);
        frame::write_json(w, Type::State, &state.to_value()).map_err(|_| "io_failed")?;
    }
    w.flush().map_err(|_| "io_failed")?;
    let ended = |ended| Ok(Summary { ended, unenrolled });
    for o in &hello.scopes {
        if !scope(r, &o.scope)? {
            return ended(Ended::EndOfInput);
        }
    }
    match next(r, &[Type::Bye])? {
        Some(h) => match payload(r, &h)? {
            Some(v) => is_empty(&v)
                .map_err(|_| "protocol_violation")
                .and(ended(Ended::Bye)),
            None => ended(Ended::EndOfInput),
        },
        None => ended(Ended::EndOfInput),
    }
}

/// Takes one offered scope's frames to its `next`; `false` is end of input.
/// An `abort` must name the scope, and with no unit in progress discards
/// nothing. §FS-replica.4 item 4
fn scope(r: &mut impl Read, id: &ScopeId) -> Result<bool, Failed> {
    loop {
        let Some(h) = next(r, &[Type::Next, Type::Abort])? else {
            return Ok(false);
        };
        let Some(v) = payload(r, &h)? else {
            return Ok(false);
        };
        match h.kind {
            Type::Next => return is_empty(&v).map(|_| true).map_err(|_| "protocol_violation"),
            _ if abort_scope(&v).ok().as_ref() == Some(id) => {}
            _ => return Err("protocol_violation"),
        }
    }
}
