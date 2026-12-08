//! One object on the wire: sized by a bounded pass, then streamed from a
//! second, re-hashed pass in data frames of at most 1 MiB, its last frame
//! held back until the read that checks its end, so bytes other than the
//! first pass's are found before home holds `size` of them.
//! §FS-replica.5 item 4 §FS-replica.4 item 1

use std::io::Read;

use super::frame::{Type, CAP};
use super::origin::{read_fault, Fault};
use super::proto::{self, abort, Limit};
use super::send::{Limits, Scope, Stop};
use super::transport::Transport;
use crate::model::ids::ObjectId;
use crate::store::checked::CheckedReader;

/// Decodes one object through the bounded decoder, its frame within the
/// compress bound of `limit` and at most `max` bytes, to its end: its size.
/// §FS-replica.9 item 2
pub fn measure(s: &Scope, id: &ObjectId, limit: u64, max: u64) -> Result<u64, Fault> {
    let mut r = s.origin.object(id, limit, max)?;
    let mut buf = vec![0u8; 64 << 10];
    let mut n: u64 = 0;
    loop {
        match r.read(&mut buf) {
            Ok(0) => return Ok(n),
            Ok(k) => n += k as u64,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(read_fault(&r)),
        }
    }
}

/// Sizes one object of a unit that holds `total` bytes so far: decoded no
/// further than the smaller of `max_object` and what is left of
/// `session_bytes`, past the first `object`, past the second `unit`. Its
/// frame is read within the bound of `max_object` whatever is left, so an
/// object past a small remainder is not a frame cut short there.
/// §FS-replica.5 item 4
pub fn size_of(s: &Scope, id: &ObjectId, lim: Limits, total: u64) -> Result<u64, Fault> {
    let cap = lim.max_object.min(lim.session.saturating_sub(total));
    match measure(s, id, lim.max_object, cap) {
        Err(Fault::TooLarge(_)) if cap < lim.max_object => Err(Fault::TooLarge(Limit::Unit)),
        other => other,
    }
}

/// Reads into `buf` until it is full or the object's checked end.
fn fill(r: &mut CheckedReader, buf: &mut [u8]) -> Result<usize, Fault> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Fault::Mismatch),
        }
    }
    Ok(n)
}

/// Sends `id`'s header and its data from `r`. A frame that would bring home
/// to `size` goes only once the next read has checked the end. `Ok(Err(f))`
/// is a read that failed after the header. §FS-replica.5 item 4
pub fn send_object(
    t: &mut Transport,
    id: &ObjectId,
    size: u64,
    mut r: CheckedReader,
) -> Result<Result<(), Fault>, Stop> {
    let header = proto::Object {
        id: id.clone(),
        size: Some(size),
    };
    t.send_json(Type::Object, &header.to_value())?;
    let mut buf = vec![0u8; CAP as usize];
    let mut sent: u64 = 0;
    loop {
        let n = match fill(&mut r, &mut buf) {
            Ok(n) => n,
            Err(f) => return Ok(Err(f)),
        };
        // A full buffer has not met the end yet: it is checked before the
        // frame that completes the object goes.
        if n == buf.len() && sent + n as u64 >= size && fill(&mut r, &mut [0u8; 1]) != Ok(0) {
            return Ok(Err(Fault::Mismatch));
        }
        if n > 0 {
            t.send(Type::Data, &buf[..n])?;
            sent += n as u64;
        }
        if n < buf.len() || sent >= size {
            break;
        }
    }
    Ok(match sent == size {
        true => Ok(()),
        false => Err(Fault::Mismatch),
    })
}

/// How streaming one object of a unit ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Sent,
    /// An erasure of the object landed after `HEAD` was read: the unit is
    /// aborted and waits. §FS-replica.5 item 2
    Aborted,
    /// The scope ended.
    Ended,
}

/// Streams one object of a unit, opened before its header, its frame read
/// within the same bound as its pre-pass's; a read that fails, before or
/// after the header, aborts the unit. §FS-replica.5 items 2 and 4
pub fn stream(
    t: &mut Transport,
    s: &mut Scope,
    id: &ObjectId,
    limit: u64,
    size: u64,
) -> Result<Flow, Stop> {
    let r = match s.origin.object(id, limit, size) {
        Ok(r) => r,
        Err(f) => return give_up(t, s, id, f),
    };
    match send_object(t, id, size, r)? {
        Ok(()) => Ok(Flow::Sent),
        Err(f) => give_up(t, s, id, f),
    }
}

/// Aborts the unit in progress. An erasure of `id` that landed since `HEAD`
/// was read explains the failure, and the unit waits for it; otherwise the
/// scope ends with `f`. §FS-replica.5 item 2
pub fn give_up(t: &mut Transport, s: &mut Scope, id: &ObjectId, f: Fault) -> Result<Flow, Stop> {
    t.send_json(Type::Abort, &abort(&s.row.id))?;
    match withheld(s, id) {
        Ok(true) => Ok(Flow::Aborted),
        Ok(false) => {
            s.ended = Some(f.ended());
            Ok(Flow::Ended)
        }
        Err(rewritten) => {
            s.ended = Some(rewritten.ended());
            Ok(Flow::Ended)
        }
    }
}

/// Reads `HEAD` again: whether a new erasure withholds `id`.
/// §FS-replica.5 item 2
pub fn withheld(s: &mut Scope, id: &ObjectId) -> Result<bool, Fault> {
    let chain = s.chain.as_mut().expect("a served object has its chain");
    Ok(chain.reread(&s.origin)?.contains(id))
}
