//! A `send` scope's units: each record checked as it arrives, in the
//! order of §FS-replica.6 item 1, and answered with the need pages of its
//! own objects; `commit` admits the unit through the store's admission
//! entry and answers with a receipt only once `HEAD` is fsynced. A unit cut
//! short, by `next`, `abort`, end of input or a refusal, is discarded with
//! its buffers. §FS-replica.5 item 5 §FS-replica.6 §FS-replica.14 item 5

use std::collections::BTreeSet;
use std::io::{Read, Write};

use serde_json::Value;

use super::admit_session::{detail_of, open_vault, wire, Out, Scope, Session};
use super::enroll::Row;
use super::frame::{self, Type};
use super::ledger::Event;
use super::limits::{Refusal, Sent};
use super::need::{self, answer, page, Answer};
use super::proto::{abort_scope, is_empty, Detail, Head, Receipt, MAX_IDS};
use super::receive::{next, payload, Failed};
use super::stage::{Filled, Staging};
use crate::failpoint;
use crate::model::ids::ObjectId;
use crate::model::trees::parse_decimal;
use crate::store::admit::{Unit, UnitCheck};
use crate::store::{chain, lock, objects, records};

/// The `seq` a record's bytes name, read leniently for check 2 before its
/// bytes are judged canonical. §FS-replica.6 item 1
fn seq_of(bytes: &[u8]) -> Option<u64> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    parse_decimal(v.get("seq")?.as_str()?)
}

/// A `send` scope's units, to its `next`. §FS-replica.5 item 5
pub(super) fn units(
    s: &mut Session<'_>,
    sc: &mut Scope,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<Out, Failed> {
    loop {
        let allowed = [Type::Record, Type::Next, Type::Abort];
        let Some(h) = next(r, &allowed, s.max_record)? else {
            return Ok(Out::Input);
        };
        if h.kind != Type::Record {
            let Some(v) = payload(r, &h)? else {
                return Ok(Out::Input);
            };
            match h.kind {
                Type::Next => {
                    return is_empty(&v)
                        .map(|_| Out::Next)
                        .map_err(|_| "protocol_violation")
                }
                _ if abort_scope(&v).ok().as_ref() == Some(&sc.opened.row.id) => continue,
                _ => return Err("protocol_violation"),
            }
        }
        let Ok(bytes) = frame::read_payload(r, &h) else {
            return Ok(Out::Input);
        };
        if let Err(e) = open_vault(s, &mut sc.opened) {
            return Ok(Out::Refused((e.code, None), seq_of(&bytes)));
        }
        match unit(s, sc, bytes, r, w)? {
            Step::Commit(b) => match commit(s, sc, b, w)? {
                Some(out) => return Ok(out),
                None => continue,
            },
            Step::Aborted => continue,
            Step::Out(out) => return Ok(out),
        }
    }
}

/// A unit as it is taken: its records and buffers, what it has sent, its
/// largest record, and the `seq` of its first.
#[derive(Default)]
struct Built {
    unit: Unit,
    sent: Sent,
    objects: u64,
    largest: u64,
    first: Option<u64>,
}

enum Step {
    Commit(Built),
    Aborted,
    Out(Out),
}

/// A refusal of the unit, the `seq` it cut.
fn refuse(rf: Refusal, seq: Option<u64>) -> Result<Step, Failed> {
    Ok(Step::Out(Out::Refused(rf, seq)))
}

/// Takes one unit from its first record to `commit`, discarding it when
/// anything else ends it. §FS-replica.5 item 5 §FS-replica.14 item 5
fn unit(
    s: &mut Session<'_>,
    sc: &mut Scope,
    first: Vec<u8>,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<Step, Failed> {
    let mut b = Built::default();
    let step = take(s, sc, first, &mut b, r, w);
    if !matches!(step, Ok(Step::Commit(_))) {
        failpoint!("session.before_cleanup");
        if let Some(st) = &sc.staging {
            st.remove(b.unit.buffers.iter().map(|(_, p)| p));
        }
    }
    step
}

/// Each record of the unit in turn: its checks, its budget, then the need
/// pages of its objects not already held, answered or withheld, then
/// home's empty page, until `commit` or what cuts the unit.
/// §FS-replica.6 items 1, 3 and 4
fn take(
    s: &mut Session<'_>,
    sc: &mut Scope,
    mut bytes: Vec<u8>,
    b: &mut Built,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<Step, Failed> {
    let Scope { opened, staging } = sc;
    let view = opened.view.as_ref().expect("opened");
    let vault = &opened.store.as_ref().expect("opened").vault;
    let mut check = UnitCheck::new(view);
    let mut answered = BTreeSet::new();
    loop {
        let (id, len) = (records::id_of(&bytes), bytes.len() as u64);
        let cut = b.first.or(seq_of(&bytes));
        // Check 2: the record at the offer's seq is the offer's head.
        if let Some(o) = opened.offer.as_ref() {
            if seq_of(&bytes) == Some(o.seq) && id != o.head {
                return refuse(("record_hash_mismatch", Some(Detail::Record(id))), cut);
            }
        }
        let record = match check.push(bytes) {
            Ok(e) => e.record.clone(),
            Err(e) => return refuse((wire(e.code), detail_of(&e, Some(&id))), cut),
        };
        if let Err(rf) = s.budget.record(len, b.sent) {
            return refuse(rf, cut);
        }
        (b.sent.bytes, b.sent.records) = (b.sent.bytes + len, b.sent.records + 1);
        (b.largest, b.first) = (b.largest.max(len), b.first.or(Some(record.seq)));
        let encoded = check.records().last().expect("pushed");
        b.unit.records.push(encoded.bytes.clone());
        let need: Vec<ObjectId> = (record.objects.iter())
            .filter(|o| !answered.contains(*o) && !check.withheld(o) && !objects::held(vault, o))
            .cloned()
            .collect();
        for chunk in need.chunks(MAX_IDS) {
            page(w, chunk)?;
            let open: BTreeSet<ObjectId> = chunk.iter().cloned().collect();
            if let Some(step) = answers(s, (&opened.row, staging), &check, &open, b, r)? {
                return Ok(step);
            }
            answered.extend(open);
        }
        page(w, &[])?;
        let allowed = [Type::Record, Type::Commit, Type::Abort, Type::Next];
        let Some(h) = next(r, &allowed, s.max_record)? else {
            return Ok(Step::Out(Out::Input));
        };
        if h.kind == Type::Record {
            match frame::read_payload(r, &h) {
                Ok(next) => bytes = next,
                Err(_) => return Ok(Step::Out(Out::Input)),
            }
            continue;
        }
        let Some(v) = payload(r, &h)? else {
            return Ok(Step::Out(Out::Input));
        };
        let bad = |_| "protocol_violation";
        return match h.kind {
            Type::Commit => is_empty(&v)
                .map_err(bad)
                .map(|_| Step::Commit(std::mem::take(b))),
            Type::Abort if abort_scope(&v).map_err(bad)? == opened.row.id => Ok(Step::Aborted),
            Type::Abort => Err("protocol_violation"),
            _ => is_empty(&v).map_err(bad).map(|_| Step::Out(Out::Next)),
        };
    }
}

/// The answers to one open page: each object's size held to its cap and
/// the budgets before any data frame, then its data buffered; a `gone`
/// kept for coverage at commit. `None` once every id is answered.
/// §FS-replica.6 item 4
fn answers(
    s: &Session<'_>,
    (row, slot): (&Row, &mut Option<Staging>),
    check: &UnitCheck<'_>,
    open: &BTreeSet<ObjectId>,
    b: &mut Built,
    r: &mut impl Read,
) -> Result<Option<Step>, Failed> {
    let first = b.first;
    let withheld = |o: &ObjectId| check.withheld(o);
    let mut now = BTreeSet::new();
    while now.len() < open.len() {
        let (oid, size) = match answer(r, &row.id, open, &mut now, &withheld, true)? {
            Answer::Object(oid, size) => (oid, size),
            Answer::Gone(oid) => {
                b.unit.gone.insert(oid);
                continue;
            }
            Answer::Abort => return Ok(Some(Step::Aborted)),
            Answer::Next => return Ok(Some(Step::Out(Out::Next))),
            Answer::End => return Ok(Some(Step::Out(Out::Input))),
            Answer::Refused(rf) => return refuse(rf, first).map(Some),
        };
        if let Err(rf) = s.budget.object(size, b.sent) {
            return refuse(rf, first).map(Some);
        }
        let st = match need::staging(s, row, slot) {
            Ok(st) => st,
            Err(rf) => return refuse(rf, first).map(Some),
        };
        match st.fill(r, &oid, size)? {
            Filled::Buffer(p) => b.unit.buffers.push((oid, p)),
            Filled::Refused(c) => return refuse((c, Some(Detail::Object(oid))), first).map(Some),
            Filled::End => return Ok(Some(Step::Out(Out::Input))),
        }
        (b.sent.bytes, b.objects) = (b.sent.bytes + size, b.objects + 1);
    }
    Ok(None)
}

/// Commits a unit as one append through the store's admission entry, the
/// vault lock waited for within its bound, then removes its buffers. An
/// admitted unit writes its ledger line; the receipt goes only once `HEAD`
/// is fsynced, else the scope is refused `io_failed`. `None` lets the scope
/// go on.
/// §FS-replica.5 item 5 §FS-replica.6 item 6 §FS-replica.7 item 3
fn commit(
    s: &mut Session<'_>,
    sc: &mut Scope,
    b: Built,
    w: &mut impl Write,
) -> Result<Option<Out>, Failed> {
    let o = &mut sc.opened;
    let got = {
        let _work = s.progress.work();
        let (store, view) = (
            o.store.as_ref().expect("opened"),
            o.view.as_mut().expect("opened"),
        );
        chain::admit(store, view, &b.unit, failpoint::scaled(lock::BOUND))
    };
    if let Some(st) = &sc.staging {
        st.remove(b.unit.buffers.iter().map(|(_, p)| p));
    }
    let done = match got {
        Err(e) => return Ok(Some(Out::Refused((e.code, detail_of(&e, None)), b.first))),
        Ok(done) => done,
    };
    s.budget.spend(b.sent);
    let view = o.view.as_ref().expect("opened");
    let head = Head {
        seq: view.head_record().seq,
        head: done.record,
    };
    let line = Event::Unit {
        head: &head,
        records: b.sent.records,
        objects: b.objects,
        bytes: b.sent.bytes,
        record_bytes: b.largest,
        half: b.largest.saturating_mul(2) >= s.max_record,
    };
    s.ledger.epoch(&o.row.id, o.row.epoch, &line);
    if done.unsynced.is_some() {
        return Ok(Some(Out::Refused(("io_failed", None), b.first)));
    }
    let receipt = Receipt {
        scope: o.row.id.clone(),
        epoch: o.row.epoch,
        head,
    };
    frame::write_json(w, Type::Receipt, &receipt.to_value()).map_err(|_| "io_failed")?;
    w.flush().map_err(|_| "io_failed")?;
    Ok(None)
}
