//! A send scope's units: each sized by a bounded pre-pass before its first
//! object byte, then its records, each with home's need pages, its objects
//! streamed from a second, re-hashed pass, `HEAD` read again before each
//! object and before `commit`, and the receipt checked and stored before
//! the next unit. §FS-replica.5 §FS-replica.9 item 5

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use serde_json::json;

use super::frame::{Type, CAP};
use super::judge::session_refused;
use super::origin::{read_fault, Fault};
use super::output::{Detail, Ended};
use super::proto::{self, abort, parse, Head, Limit, Need, Receipt, Refused};
use super::send::{Limits, Scope, Stop};
use super::state::StateDir;
use super::transport::Transport;
use crate::model::ids::ObjectId;

/// How one unit's exchange ended.
enum Unit {
    Committed(Head),
    /// A new erasure reached the unit: it was aborted. §FS-replica.5 item 2
    Aborted,
    /// The scope ended: home refused it, or the sender did.
    Ended,
}

/// Sends units from `from` through the offer; a unit that would pass the
/// offer waits for a later session. §FS-replica.5 items 1-2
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
        let chain = s.chain.as_ref().expect("a send scope has its chain");
        let Some((first, last)) = chain.unit(pos, offer) else {
            return Ok(());
        };
        let (records, sizes) = match prepass(s, first, last, lim) {
            Ok(p) => p,
            Err(f) => {
                s.ended = Some(f.ended());
                return Ok(());
            }
        };
        match unit(t, s, (first, last), &records, &sizes, dir)? {
            Unit::Aborted => s.erased_in_flight += 1,
            Unit::Ended => return Ok(()),
            Unit::Committed(head) => {
                failpoint!("send.after_receipt_read_before_state");
                let big = records.iter().map(|r| r.len() as u64).max().unwrap_or(0);
                let state = s.state();
                state.receipt = Some(head);
                state.record_bytes = state.record_bytes.max(big);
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

/// The bounded pre-pass: each record's bytes within `max_record`, each
/// object the unit names and no erasure through it withholds decoded,
/// hashed and sized within `max_object`, and the unit within `session`.
/// §FS-replica.5 item 4
type Sized = (Vec<Vec<u8>>, BTreeMap<ObjectId, u64>);

fn prepass(s: &Scope, first: u64, last: u64, lim: Limits) -> Result<Sized, Fault> {
    let chain = s.chain.as_ref().expect("a send scope has its chain");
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
    let mut sizes = BTreeMap::new();
    for o in chain.named_by(first, last) {
        if chain.erased_at(&o).is_some_and(|e| e <= last) {
            continue;
        }
        let size = measure(s, &o, lim.max_object)?;
        total = total.saturating_add(size);
        sizes.insert(o, size);
    }
    match total > lim.session {
        true => Err(Fault::TooLarge(Limit::Unit)),
        false => Ok((records, sizes)),
    }
}

/// Decodes one object through the bounded decoder to its end: its size.
pub fn measure(s: &Scope, id: &ObjectId, max: u64) -> Result<u64, Fault> {
    let mut r = s.origin.object(id, max)?;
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

/// What the sender does with an id a need page asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Serve,
    Gone,
    Fault,
}

/// Judges an id of a unit's need page: one the unit's records name, not
/// erased in the receipted range; the unit's own erasure answers `gone`.
/// §FS-replica.9 item 5
fn judge_need(s: &Scope, named: &BTreeSet<ObjectId>, last: u64, id: &ObjectId) -> Answer {
    let chain = s.chain.as_ref().expect("a send scope has its chain");
    let erased = chain.erased_at(id);
    if !named.contains(id) || erased.is_some_and(|e| s.receipted().is_some_and(|r| e <= r)) {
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

/// How streaming one object ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Sent,
    /// An erasure of the object landed after `HEAD` was read: the unit is
    /// aborted and waits. §FS-replica.5 item 2
    Aborted,
    /// The scope ended.
    Ended,
}

/// Streams one object from a second pass, at most `size` bytes, in data
/// frames of at most 1 MiB. Bytes other than the pre-pass's abort the unit.
/// §FS-replica.5 item 4 §FS-replica.4 item 1
pub fn stream(t: &mut Transport, s: &mut Scope, id: &ObjectId, size: u64) -> Result<Flow, Stop> {
    let mut r = match s.origin.object(id, size) {
        Ok(r) => r,
        Err(f) => return give_up(t, s, id, f),
    };
    let header = proto::Object {
        id: id.clone(),
        size: Some(size),
    };
    t.send_json(Type::Object, &header.to_value())?;
    let mut buf = vec![0u8; CAP as usize];
    let mut sent: u64 = 0;
    loop {
        let mut n = 0;
        while n < buf.len() {
            match r.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return give_up(t, s, id, Fault::Mismatch),
            }
        }
        if n == 0 {
            break;
        }
        t.send(Type::Data, &buf[..n])?;
        sent += n as u64;
    }
    match sent == size {
        true => Ok(Flow::Sent),
        false => give_up(t, s, id, Fault::Mismatch),
    }
}

/// Aborts the unit in progress. An erasure of `id` that landed since `HEAD`
/// was read explains the failure, and the unit waits for it; otherwise the
/// scope ends with `f`. §FS-replica.5 item 2
fn give_up(t: &mut Transport, s: &mut Scope, id: &ObjectId, f: Fault) -> Result<Flow, Stop> {
    t.send_json(Type::Abort, &abort(&s.row.id))?;
    let chain = s.chain.as_mut().expect("a streamed object has its chain");
    let ended = match chain.reread(&s.origin) {
        Ok(new) if new.contains(id) => return Ok(Flow::Aborted),
        Ok(_) => f.ended(),
        Err(rewritten) => rewritten.ended(),
    };
    s.ended = Some(ended);
    Ok(Flow::Ended)
}

/// A `refused` frame in a scope: one that names it ends it, with home's
/// code and typed detail; a scope-less one ends the session. An unpinned
/// policy is kept for status. §FS-replica.4 item 4 §FS-replica.9 item 6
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
    s.ended = Some(Ended::code(r.code.as_str(), detail));
    Ok(())
}

/// One unit: each record frame and its need pages, then `commit` and the
/// receipt, which must name this scope, its epoch and the unit's last
/// record. §FS-replica.4 item 4 §FS-replica.5 items 5-6
fn unit(
    t: &mut Transport,
    s: &mut Scope,
    (first, last): (u64, u64),
    records: &[Vec<u8>],
    sizes: &BTreeMap<ObjectId, u64>,
    dir: &StateDir,
) -> Result<Unit, Stop> {
    let named = s
        .chain
        .as_ref()
        .expect("a send scope has its chain")
        .named_by(first, last);
    let mut asked = BTreeSet::new();
    for bytes in records {
        t.send(Type::Record, bytes)?;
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
                if !asked.insert(id.clone()) {
                    return Err(Stop::Violation);
                }
                match judge_need(s, &named, last, id) {
                    Answer::Fault => return Err(Stop::Violation),
                    Answer::Gone => t.send_json(Type::Gone, &json!({"id": id.to_string()}))?,
                    Answer::Serve => {
                        if !fresh(t, s, &named)? {
                            return Ok(aborted(s));
                        }
                        let size = *sizes.get(id).ok_or(Stop::Violation)?;
                        match stream(t, s, id, size)? {
                            Flow::Sent => {}
                            Flow::Aborted => return Ok(Unit::Aborted),
                            Flow::Ended => return Ok(Unit::Ended),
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
