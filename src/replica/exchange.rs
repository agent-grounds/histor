//! A send scope's units: each sized by a bounded pre-pass before its first
//! object byte, then its records, each with home's need pages, its objects
//! streamed from a second, re-hashed pass, `HEAD` read again before the
//! pre-pass, before each object and before `commit`, and the receipt
//! checked and stored before the next unit. §FS-replica.5 §FS-replica.9 item 5

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use super::ack_verify;
use super::frame::Type;
use super::judge::session_refused;
use super::origin::Fault;
use super::output::{Detail, Ended};
use super::proto::{self, abort, parse, Head, Limit, Need, Receipt, Refused};
use super::send::{Limits, Scope, Stop};
use super::serve::{give_up, size_of, stream, Flow};
use super::state::StateDir;
use super::transport::Transport;
use crate::model::ids::ObjectId;

/// How one unit's exchange ended.
enum Unit {
    Committed(Head),
    /// A new erasure reached the unit: it was aborted. §FS-replica.5 item 2
    Aborted,
    /// A new erasure reached the unit before home's empty page: it was
    /// aborted, and waits for a later session. §FS-replica.4 item 4
    Waits,
    /// The scope ended: home refused it, or the sender did.
    Ended,
}

fn end(s: &mut Scope, f: Fault) -> Result<(), Stop> {
    s.ended = Some(f.ended());
    Ok(())
}

/// Sends units from `from` through the offer; a unit that would pass the
/// offer waits for a later session. `HEAD` is read again before each
/// unit's pre-pass, and after a pre-pass that failed: a new erasure of an
/// object of the unit restarts it from the new cut and counts in
/// `erased_in_flight`, unless it aborted the unit before home's empty page,
/// which then waits too. §FS-replica.5 items 1-2
pub fn units(
    t: &mut Transport,
    s: &mut Scope,
    from: u64,
    lim: Limits,
    dir: &StateDir,
) -> Result<(), Stop> {
    let offer = s.offer.as_ref().map_or(0, |o| o.seq);
    let mut pos = from;
    while pos <= offer {
        let Some((first, last)) = chain(s).unit(pos, offer) else {
            return Ok(());
        };
        match erased_since(s, first, last) {
            Ok(hit) => s.erased_in_flight += u64::from(hit),
            Err(f) => return end(s, f),
        }
        if chain(s).unit(pos, offer) != Some((first, last)) {
            continue;
        }
        let mut sized = match prepass(s, first, last, lim) {
            Ok(p) => p,
            Err(f) => match erased_since(s, first, last) {
                Ok(true) => {
                    s.erased_in_flight += 1;
                    continue;
                }
                Ok(false) => return end(s, f),
                Err(rewritten) => return end(s, rewritten),
            },
        };
        match unit(t, s, (first, last), &mut sized, lim, dir)? {
            Unit::Aborted => s.erased_in_flight += 1,
            Unit::Waits => {
                s.erased_in_flight += 1;
                return Ok(());
            }
            Unit::Ended => return Ok(()),
            Unit::Committed(head) => {
                failpoint!("send.after_receipt_read_before_state");
                let big = sized.records.iter().map(|r| r.len() as u64).max();
                ack_verify::cover(s, &head);
                let state = s.state();
                state.receipt = Some(head);
                state.record_bytes = state.record_bytes.max(big.unwrap_or(0));
                let state = state.clone();
                if dir.store(&s.row.id, &state).is_err() {
                    s.ended = Some(Ended::code("io_failed", None));
                    return Ok(());
                }
                s.units += 1;
                pos = last + 1;
            }
        }
    }
    Ok(())
}

fn chain<'a>(s: &'a Scope) -> &'a super::cut::Chain {
    s.chain.as_ref().expect("a send scope has its chain")
}

/// Reads `HEAD` again: whether a new erasure targets an object the records
/// `first..=last` name. §FS-replica.5 item 2
fn erased_since(s: &mut Scope, first: u64, last: u64) -> Result<bool, Fault> {
    let c = s.chain.as_mut().expect("a send scope has its chain");
    let new = c.reread(&s.origin)?;
    Ok(!new.is_disjoint(&c.named_by(first, last)))
}

/// A unit's records, the sizes of the objects its pre-pass measured, and
/// its bytes so far.
struct Sized {
    records: Vec<Vec<u8>>,
    sizes: BTreeMap<ObjectId, u64>,
    total: u64,
}

/// The bounded pre-pass: each record's bytes within `max_record`, then each
/// object the unit's records are the first to name and no erasure through
/// it withholds, decoded, hashed and sized within `max_object` and what is
/// left of `session`, stopping at the first limit passed.
/// §FS-replica.5 item 4
fn prepass(s: &Scope, first: u64, last: u64, lim: Limits) -> Result<Sized, Fault> {
    let chain = chain(s);
    let mut total: u64 = 0;
    let mut records = Vec::new();
    for seq in first..=last {
        let id = chain.at(seq).expect("the unit is on the chain");
        let (_, bytes) = s.origin.record(id)?;
        if bytes.len() as u64 > lim.max_record {
            return Err(Fault::TooLarge(Limit::Record));
        }
        total = total.saturating_add(bytes.len() as u64);
        records.push(bytes);
    }
    if total > lim.session {
        return Err(Fault::TooLarge(Limit::Unit));
    }
    let mut sizes = BTreeMap::new();
    // A carried id is never asked for, so never sized. §FS-replica.5 item 4
    for o in (chain.new_in(first, last).into_iter()).filter(|o| !s.carried.contains(o)) {
        let size = size_of(s, &o, lim, total)?;
        total += size;
        sizes.insert(o, size);
    }
    Ok(Sized {
        records,
        sizes,
        total,
    })
}

/// What the sender does with an id a need page asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Serve,
    Gone,
    Fault,
}

/// Judges an id of a unit's need page: one the unit's records name, not
/// carried and not erased in the receipted range; the unit's own erasure
/// answers `gone`. §FS-replica.9 item 5
fn judge_need(s: &Scope, named: &BTreeSet<ObjectId>, last: u64, id: &ObjectId) -> Answer {
    let erased = chain(s).erased_at(id);
    if !named.contains(id)
        || s.carried.contains(id)
        || erased.is_some_and(|e| s.receipted().is_some_and(|r| e <= r))
    {
        return Answer::Fault;
    }
    match erased.is_some_and(|e| e <= last) {
        true => Answer::Gone,
        false => Answer::Serve,
    }
}

/// Reads `HEAD` again. A new erasure of an object in `named` aborts the
/// unit; a chain that left the cut ends the scope. `Ok(true)` goes on.
/// §FS-replica.5 item 2
pub fn fresh(t: &mut Transport, s: &mut Scope, named: &BTreeSet<ObjectId>) -> Result<bool, Stop> {
    let chain = s.chain.as_mut().expect("a send scope has its chain");
    match chain.reread(&s.origin) {
        Ok(new) if new.is_disjoint(named) => Ok(true),
        Ok(_) => {
            t.send_json(Type::Abort, &abort(&s.row.id))?;
            Ok(false)
        }
        Err(f) => {
            t.send_json(Type::Abort, &abort(&s.row.id))?;
            s.ended = Some(f.ended());
            Ok(false)
        }
    }
}

/// A `refused` frame in a scope: one that names it ends it, with home's
/// code and typed detail, unless it keeps its own sticky code; a scope-less
/// one ends the session. An unpinned policy is kept for status.
/// §FS-replica.4 item 4 §FS-replica.9 item 6 §FS-replica.13 item 6
pub fn refused(s: &mut Scope, payload: &[u8], dir: &StateDir) -> Result<(), Stop> {
    let v = parse(payload).map_err(|_| Stop::Violation)?;
    let r = Refused::from_value(&v).map_err(|_| Stop::Violation)?;
    match &r.scope {
        None => return Err(session_refused(&v)),
        Some(id) if id != &s.row.id => return Err(Stop::Violation),
        Some(_) => {}
    }
    let detail = Detail::of_wire(r.detail.as_ref());
    if let (Some(Detail::Policy(p)), "policy_unpinned") = (&detail, r.code.as_str()) {
        s.state().policy = Some(p.clone());
        let state = s.state().clone();
        let _ = dir.store(&s.row.id, &state);
    }
    if !s.own() {
        s.ended = Some(Ended::home(r.code.as_str(), detail));
    }
    Ok(())
}

/// One unit: each record frame and its need pages, then `commit` and the
/// receipt, which must name this scope, its epoch and the unit's last
/// record. One record's pages name an id once; a later record may ask again
/// for one answered `gone`, which home did not stage, never for one served.
/// §FS-replica.4 item 4 §FS-replica.5 items 5-6 §FS-replica.9 item 5
fn unit(
    t: &mut Transport,
    s: &mut Scope,
    (first, last): (u64, u64),
    sized: &mut Sized,
    lim: Limits,
    dir: &StateDir,
) -> Result<Unit, Stop> {
    let named = chain(s).named_by(first, last);
    let mut served = BTreeSet::new();
    for bytes in &sized.records {
        t.send(Type::Record, bytes)?;
        let mut asked = BTreeSet::new();
        loop {
            let (kind, payload) = t.recv()?;
            if kind == Type::Refused {
                return refused(s, &payload, dir).map(|_| Unit::Ended);
            }
            let v = parse(&payload).map_err(|_| Stop::Violation)?;
            let need = match kind {
                Type::Need => Need::from_value(&v).map_err(|_| Stop::Violation)?,
                _ => return Err(Stop::Violation),
            };
            if need.ids.is_empty() {
                break;
            }
            for id in &need.ids {
                if served.contains(id) || !asked.insert(id.clone()) {
                    return Err(Stop::Forbidden);
                }
                match judge_need(s, &named, last, id) {
                    Answer::Fault => return Err(Stop::Forbidden),
                    Answer::Gone => t.send_json(Type::Gone, &json!({"id": id.to_string()}))?,
                    Answer::Serve => {
                        if !fresh(t, s, &named)? {
                            return Ok(left(t, s));
                        }
                        let flow = match sized.sizes.get(id).copied() {
                            Some(size) => stream(t, s, id, lim.max_object, size)?,
                            // An object an earlier record names, which home
                            // has lost: sized now. §FS-replica.5 item 4
                            None => match size_of(s, id, lim, sized.total) {
                                Ok(size) => {
                                    sized.total += size;
                                    stream(t, s, id, lim.max_object, size)?
                                }
                                Err(f) => give_up(t, s, id, f)?,
                            },
                        };
                        match flow {
                            Flow::Sent => drop(served.insert(id.clone())),
                            Flow::Aborted | Flow::Ended => return Ok(left(t, s)),
                        }
                    }
                }
            }
        }
    }
    failpoint!("send.between_object_and_commit");
    if !fresh(t, s, &named)? {
        return Ok(aborted(s));
    }
    t.send_json(Type::Commit, &proto::empty())?;
    failpoint!("send.after_commit_before_receipt_read");
    let (kind, payload) = t.recv()?;
    match kind {
        Type::Refused => refused(s, &payload, dir).map(|_| Unit::Ended),
        Type::Receipt => {
            let v = parse(&payload).map_err(|_| Stop::Violation)?;
            let r = Receipt::from_value(&v).map_err(|_| Stop::Violation)?;
            let chain = s.chain.as_ref().expect("a send scope has its chain");
            let head = Head {
                seq: last,
                head: chain.at(last).expect("on the chain").clone(),
            };
            let ours = r.scope == s.row.id && Some(r.epoch) == s.state.as_ref().map(|x| x.epoch);
            match ours && r.head == head {
                true => Ok(Unit::Committed(head)),
                false => Err(Stop::Violation),
            }
        }
        _ => Err(Stop::Violation),
    }
}

/// A unit `fresh` stopped: aborted by a new erasure, or its scope ended.
fn aborted(s: &Scope) -> Unit {
    match s.ended {
        Some(_) => Unit::Ended,
        None => Unit::Aborted,
    }
}

/// A unit left by `abort` before home's empty page. Home may have refused
/// the scope at an earlier answer of the page, and then reads nothing of it
/// but `next`: the unit is not restarted, and that refusal may be the next
/// frame read. §FS-replica.4 item 4 §FS-replica.5 item 2
fn left(t: &mut Transport, s: &Scope) -> Unit {
    t.late.owe(&s.row.id);
    match aborted(s) {
        Unit::Aborted => Unit::Waits,
        other => other,
    }
}
