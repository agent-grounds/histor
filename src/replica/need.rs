//! Home's need pages and the sender's answers to them: a page of at most
//! 4096 sorted ids, each answered once, in any order, by an object header
//! and its data or by `gone`, until home's empty page. The repair pages a
//! scope opens with, each replacement published as soon as its data is
//! complete; and the frames a refused scope's sender had already sent, read
//! and discarded up to its `next`. §FS-replica.4 item 4 §FS-replica.6
//! items 3-4 §FS-replica.8 items 2-3

use std::collections::BTreeSet;
use std::io::{self, Read, Write};

use serde_json::Value;

use super::admit_session::{Out, Scope, Session};
use super::enroll::Row;
use super::frame::{self, Header, Type};
use super::ledger::Owed;
use super::limits::Refusal;
use super::proto::{abort_scope, is_empty, Detail, Limit, Need, Object, MAX_IDS};
use super::receive::{next, payload, Failed};
use super::stage::{Filled, Staging};
use crate::failpoint;
use crate::model::ids::{ObjectId, ScopeId};
use crate::store::{lock, repair};

/// One answer to the open page, or what cut the page short.
#[derive(Debug)]
pub enum Answer {
    /// An object header naming an unanswered id of the page, and its size.
    Object(ObjectId, u64),
    Gone(ObjectId),
    /// `abort` of the scope's unit.
    Abort,
    Next,
    /// End of input.
    End,
    Refused(Refusal),
}

/// Sends one need page and flushes it, so the sender can answer it.
/// §FS-replica.4 item 1
pub fn page(w: &mut impl Write, ids: &[ObjectId]) -> Result<(), Failed> {
    let need = Need { ids: ids.to_vec() };
    frame::write_json(w, Type::Need, &need.to_value()).map_err(|_| "io_failed")?;
    w.flush().map_err(|_| "io_failed")
}

/// A control frame's payload, or `None` at the end of input.
fn control(r: &mut impl Read, h: &Header) -> Result<Option<Value>, Failed> {
    payload(r, h)
}

/// Reads the next answer to the page `open`, of which `answered` are
/// answered. An object header naming a withheld id is refused `erased`
/// before any byte is buffered; any other must name an unanswered id of the
/// page. A unit's page may be cut by `abort` or `next`; a repair page may
/// not. §FS-replica.6 item 4 §FS-replica.4 item 4
pub fn answer(
    r: &mut impl Read,
    scope: &ScopeId,
    open: &BTreeSet<ObjectId>,
    answered: &mut BTreeSet<ObjectId>,
    withheld: &dyn Fn(&ObjectId) -> bool,
    cuts: bool,
) -> Result<Answer, Failed> {
    let allowed: &[Type] = match cuts {
        true => &[Type::Object, Type::Gone, Type::Abort, Type::Next],
        false => &[Type::Object, Type::Gone],
    };
    let Some(h) = next(r, allowed, 0)? else {
        return Ok(Answer::End);
    };
    let Some(v) = control(r, &h)? else {
        return Ok(Answer::End);
    };
    let bad = |_| "protocol_violation";
    let o = match h.kind {
        Type::Abort if abort_scope(&v).map_err(bad)? == *scope => return Ok(Answer::Abort),
        Type::Abort => return Err("protocol_violation"),
        Type::Next => return is_empty(&v).map(|_| Answer::Next).map_err(bad),
        Type::Object => Object::header(&v).map_err(bad)?,
        _ => Object::gone(&v).map_err(bad)?,
    };
    if o.size.is_some() && withheld(&o.id) {
        return Ok(Answer::Refused(("erased", Some(Detail::Object(o.id)))));
    }
    if !open.contains(&o.id) || !answered.insert(o.id.clone()) {
        return Err("protocol_violation");
    }
    Ok(match o.size {
        Some(size) => Answer::Object(o.id, size),
        None => Answer::Gone(o.id),
    })
}

/// The session directory of `row`'s epoch in `slot`, created on its first
/// buffer. §FS-replica.3 item 3
pub fn staging<'a>(
    s: &Session<'_>,
    row: &Row,
    slot: &'a mut Option<Staging>,
) -> Result<&'a mut Staging, Refusal> {
    if slot.is_none() {
        let st = Staging::open(&s.entry.incoming, &row.id, row.epoch, &s.progress);
        *slot = Some(st.map_err(|e| (e.code, None))?);
    }
    Ok(slot.as_mut().expect("just made"))
}

/// The repair pages a scope opens with: each replacement is buffered,
/// then re-staged and published through the store's repair entry under the
/// bounded lock as soon as its data is complete; a `gone` replaces nothing.
/// A replacement is held to `max_object_bytes` alone, outside the budgets.
/// A batch that replaced an object writes one `repaired` line, however the
/// scope then ends: owed under the work lock from its first replacement, so
/// a cut that ends the batch writes it instead. `None` when the pages ended
/// at home's empty page. §FS-replica.8 items 2-3 §FS-replica.7 item 2
pub fn repair(
    s: &mut Session<'_>,
    sc: &mut Scope,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<Option<Out>, Failed> {
    let out = pages(s, sc, r, w);
    let _work = s.progress.work();
    s.progress.settle();
    out
}

fn pages(
    s: &mut Session<'_>,
    sc: &mut Scope,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<Option<Out>, Failed> {
    let mut owed = Owed {
        ledger: s.ledger.clone(),
        scope: sc.opened.row.id.clone(),
        epoch: sc.opened.row.epoch,
        objects: 0,
    };
    let ids = std::mem::take(&mut sc.opened.repair);
    let scope = sc.opened.row.id.clone();
    for chunk in ids.chunks(MAX_IDS) {
        page(w, chunk)?;
        let open: BTreeSet<ObjectId> = chunk.iter().cloned().collect();
        let mut answered = BTreeSet::new();
        while answered.len() < open.len() {
            let view = sc
                .opened
                .view
                .as_ref()
                .expect("a repaired scope has a view");
            let withheld = |id: &ObjectId| view.withheld(id);
            let (id, size) = match answer(r, &scope, &open, &mut answered, &withheld, false)? {
                Answer::Object(id, size) => (id, size),
                Answer::Gone(_) => continue,
                Answer::Refused(rf) => return Ok(Some(Out::Refused(rf, None))),
                _ => return Ok(Some(Out::Input)),
            };
            if size > sc.opened.pins.max_object_bytes {
                let rf = ("unit_too_large", Some(Detail::Limit(Limit::Object)));
                return Ok(Some(Out::Refused(rf, None)));
            }
            let st = match staging(s, &sc.opened.row, &mut sc.staging) {
                Ok(st) => st,
                Err(rf) => return Ok(Some(Out::Refused(rf, None))),
            };
            let path = match st.fill(r, (&id, size), None)? {
                Filled::Buffer(p) => p,
                Filled::Refused(code) => {
                    return Ok(Some(Out::Refused((code, Some(Detail::Object(id))), None)))
                }
                // A repair page is no unit: nothing but its end cuts it.
                Filled::End | Filled::Aborted | Filled::Next => return Ok(Some(Out::Input)),
            };
            let work = s.progress.work();
            let (store, view) = (sc.opened.store.as_ref(), sc.opened.view.as_mut());
            let (store, view) = (store.expect("held"), view.expect("held"));
            let fix = [(id.clone(), path.clone())];
            let done = repair::repair_objects(store, view, &fix, failpoint::scaled(lock::BOUND));
            st_remove(sc, &path);
            if done.is_ok() {
                owed.objects += 1;
                s.progress.owe(Some(owed.clone()));
            }
            drop(work);
            match done {
                Ok(_) => failpoint!("repair.after_replace"),
                Err(e) => return Ok(Some(Out::Refused((e.code, None), None))),
            }
        }
    }
    page(w, &[])?;
    Ok(None)
}

fn st_remove(sc: &Scope, path: &std::path::PathBuf) {
    if let Some(st) = &sc.staging {
        st.remove([path]);
    }
}

/// Reads and discards what a refused scope's sender had already sent of
/// the open page, object headers, `gone`, data and `abort`, up to its
/// `next`; any other frame is a violation. §FS-replica.4 item 4
pub fn drain(r: &mut impl Read) -> Result<Out, Failed> {
    let allowed = [
        Type::Object,
        Type::Gone,
        Type::Data,
        Type::Abort,
        Type::Next,
    ];
    loop {
        let Some(h) = next(r, &allowed, 0)? else {
            return Ok(Out::Input);
        };
        if h.kind == Type::Data {
            let got = io::copy(&mut r.by_ref().take(h.len), &mut io::sink());
            match got {
                Ok(n) if n == h.len => continue,
                Ok(_) => return Ok(Out::Input),
                Err(_) => return Err("io_failed"),
            }
        }
        let Some(v) = control(r, &h)? else {
            return Ok(Out::Input);
        };
        if h.kind == Type::Next {
            return is_empty(&v)
                .map(|_| Out::Next)
                .map_err(|_| "protocol_violation");
        }
    }
}
