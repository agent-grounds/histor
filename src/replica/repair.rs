//! The sender's answer to home's repair pages, before a scope's units: an
//! id a record of the receipted range names is served, unless an erasure
//! past the receipt withholds it, which is answered `gone`; an id erased in
//! that range, or one no record of it names, is a request outside the
//! protocol. A scope the sender refuses serves no byte and answers `gone`;
//! one whose origin it holds rewritten is judged by its carried set alone.
//! A scope's pages name at most the repair list's 4096 ids.
//! §FS-replica.8 item 2 §FS-replica.9 item 5

use std::collections::BTreeSet;

use serde_json::json;

use super::exchange::{refused, Answer};
use super::frame::Type;
use super::origin::Fault;
use super::output::Ended;
use super::proto::{parse, Need, MAX_IDS};
use super::send::{Scope, Stop};
use super::serve::{measure, send_object, withheld};
use super::state::StateDir;
use super::transport::Transport;
use crate::model::ids::ObjectId;

/// Judges a repair id. A carried id is never asked for. A scope whose chain
/// the sender cannot read, or holds rewritten, is judged by its carried set
/// alone, so its other ids are `gone`: a rewritten chain says nothing of
/// what home holds. §FS-replica.9 item 5
fn judge(s: &Scope, id: &ObjectId) -> Answer {
    if s.carried.contains(id) {
        return Answer::Fault;
    }
    let Some(chain) = s.chain.as_ref().filter(|_| !s.rewritten()) else {
        return Answer::Gone;
    };
    let receipted = s.receipted();
    let erased = chain.erased_at(id);
    if erased.is_some_and(|e| receipted.is_some_and(|r| e <= r)) {
        return Answer::Fault;
    }
    let named = chain.named_at(id);
    let in_range = named.is_some_and(|n| receipted.is_some_and(|r| n <= r));
    let refused = s.refused();
    match (in_range, refused) {
        (true, false) if erased.is_none() => Answer::Serve,
        (true, _) => Answer::Gone,
        (false, false) => Answer::Fault,
        // Held bytes, named only past the offer, are never asked for; any
        // other id may be one home's own chain names.
        (false, true) => match named.is_some_and(|n| s.offer.as_ref().is_none_or(|o| n > o.seq)) {
            true => Answer::Fault,
            false => Answer::Gone,
        },
    }
}

fn gone(t: &mut Transport, id: &ObjectId) -> Result<(), Stop> {
    Ok(t.send_json(Type::Gone, &json!({"id": id.to_string()}))?)
}

/// Answers a scope's repair pages until home's empty page. Each id is asked
/// once, and at most 4096 in all; a refusal that names the scope ends it.
/// §FS-replica.8 items 1-2
pub fn pages(
    t: &mut Transport,
    s: &mut Scope,
    max_object: u64,
    dir: &StateDir,
) -> Result<(), Stop> {
    let mut asked = BTreeSet::new();
    loop {
        let (kind, payload) = t.recv()?;
        let need = match kind {
            Type::Need => {
                let v = parse(&payload).map_err(|_| Stop::Violation)?;
                Need::from_value(&v).map_err(|_| Stop::Violation)?
            }
            Type::Refused => return refused(s, &payload, dir),
            _ => return Err(Stop::Violation),
        };
        if need.ids.is_empty() {
            return Ok(());
        }
        for id in &need.ids {
            if !asked.insert(id.clone()) || asked.len() > MAX_IDS {
                return Err(Stop::Forbidden);
            }
            match judge(s, id) {
                Answer::Fault => return Err(Stop::Forbidden),
                Answer::Gone => gone(t, id)?,
                Answer::Serve => serve(t, s, id, max_object)?,
            }
        }
    }
}

/// Serves one repair id: `HEAD` read again, then the object sized and
/// opened before its header. A read that fails there is answered `gone`;
/// one that fails after the header has no frame to withdraw the object, so
/// the session ends. Either ends the scope with its fault, unless a new
/// erasure withholds the id. §FS-replica.9 item 5
fn serve(t: &mut Transport, s: &mut Scope, id: &ObjectId, max_object: u64) -> Result<(), Stop> {
    match withheld(s, id) {
        Ok(false) => {}
        Ok(true) => return gone(t, id),
        Err(rewritten) => {
            s.ended = Some(rewritten.ended());
            return gone(t, id);
        }
    }
    let opened = measure(s, id, max_object, max_object)
        .and_then(|size| Ok((size, s.origin.object(id, max_object, size)?)));
    let (size, r) = match opened {
        Ok(o) => o,
        Err(f) => {
            failed(s, id, f, None);
            return gone(t, id);
        }
    };
    match send_object(t, id, size, r)? {
        Ok(()) => Ok(()),
        Err(f) => {
            failed(s, id, f, Some(Ended::code("transport_failed", None)));
            Err(Stop::Transport)
        }
    }
}

/// Ends the scope with a repair read's fault `f`; a new erasure of `id`
/// explains the failure, and the scope then ends as `explained`, if given.
fn failed(s: &mut Scope, id: &ObjectId, f: Fault, explained: Option<Ended>) {
    match withheld(s, id) {
        Ok(true) => {
            if explained.is_some() {
                s.ended = explained;
            }
        }
        Ok(false) => s.ended = Some(f.ended()),
        Err(rewritten) => s.ended = Some(rewritten.ended()),
    }
}
