//! The sender's answer to home's repair pages, before a scope's units: an
//! id a record of the receipted range names is served, unless an erasure
//! past the receipt withholds it, which is answered `gone`; an id erased in
//! that range, or one no record of it names, is a request outside the
//! protocol. A scope the sender refuses serves no byte and answers `gone`.
//! §FS-replica.8 item 2 §FS-replica.9 item 5

use std::collections::BTreeSet;

use serde_json::json;

use super::exchange::{measure, refused, stream, Answer};
use super::frame::Type;
use super::proto::{parse, Need};
use super::send::{Scope, Stop};
use super::state::StateDir;
use super::transport::Transport;
use crate::model::ids::ObjectId;

/// Judges a repair id. A scope whose chain the sender cannot read is judged
/// by its carried set alone, so its ids are `gone`. §FS-replica.9 item 5
fn judge(s: &Scope, id: &ObjectId) -> Answer {
    let Some(chain) = &s.chain else {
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

/// Answers a scope's repair pages until home's empty page. Each id is asked
/// once; `HEAD` is read again before each object served, and an id a new
/// erasure names is `gone`. An object the sender cannot read within
/// `max_object` is `gone` too, and a refusal that names the scope ends it.
/// §FS-replica.8 item 2
pub fn pages(
    t: &mut Transport,
    s: &mut Scope,
    max_object: u64,
    dir: &StateDir,
) -> Result<(), Stop> {
    let mut asked = BTreeSet::new();
    let gone =
        |t: &mut Transport, id: &ObjectId| t.send_json(Type::Gone, &json!({"id": id.to_string()}));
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
            if !asked.insert(id.clone()) {
                return Err(Stop::Violation);
            }
            match judge(s, id) {
                Answer::Fault => return Err(Stop::Violation),
                Answer::Gone => gone(t, id)?,
                Answer::Serve => {
                    let one = BTreeSet::from([id.clone()]);
                    let go = fresh_repair(s, &one);
                    match go.then(|| measure(s, id, max_object)) {
                        Some(Ok(size)) => {
                            stream(t, s, id, size)?;
                        }
                        _ => gone(t, id)?,
                    }
                }
            }
        }
    }
}

/// `HEAD` read again for a repair id: no unit is in progress, so nothing is aborted;
/// a new erasure of the id, or a chain that left the cut, answers `gone`.
fn fresh_repair(s: &mut Scope, one: &BTreeSet<ObjectId>) -> bool {
    let chain = s.chain.as_mut().expect("a served id has its chain");
    match chain.reread(&s.origin) {
        Ok(new) => new.is_disjoint(one),
        Err(f) => {
            s.ended = Some(f.ended());
            false
        }
    }
}
