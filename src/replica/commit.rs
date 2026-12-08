//! A unit's commit: one append through the store's admission entry, the
//! vault lock waited for within its bound. A new epoch's vault and its
//! genesis are made at its first commit, and what that commit made, and
//! nothing else, is removed again when it is refused, so a refused or cut
//! unit leaves no vault. The commit, the removal of its buffers, its budget
//! and its `unit` line run under the work lock, so a cut lets them all
//! finish; the receipt goes only once `HEAD` is fsynced, else the scope is
//! refused `io_failed`.
//! §FS-replica.5 item 5 §FS-replica.6 items 6-7 §FS-replica.7 items 2-3
//! §FS-replica.13 item 1 §FS-replica.14 item 5

use std::io::Write;
use std::path::PathBuf;

use super::admit_session::{detail_of, Out, Scope, Session};
use super::frame::{self, Type};
use super::ledger::Event;
use super::limits::Refusal;
use super::proto::{Head, Receipt};
use super::receive::Failed;
use super::unit::Built;
use super::verdict::Opened;
use crate::failpoint;
use crate::store::admit::{self, Made, Unit};
use crate::store::chain::{self, Appended};
use crate::store::vault::Modes;
use crate::store::{lock, Error};

/// Commits a taken unit and answers it: a receipt, or a refusal of the
/// scope with the first `seq` of the unit. `None` lets the scope go on.
pub(super) fn commit(
    s: &mut Session<'_>,
    sc: &mut Scope,
    b: Built,
    w: &mut impl Write,
) -> Result<Option<Out>, Failed> {
    let first = b.first;
    let progress = s.progress.clone();
    let work = progress.work();
    let admitted = admit(s, sc, b);
    drop(work);
    let head = match admitted {
        Ok((head, true)) => head,
        Ok((_, false)) => return Ok(Some(Out::Refused(("io_failed", None), first))),
        Err(rf) => return Ok(Some(Out::Refused(rf, first))),
    };
    let o = &sc.opened;
    let receipt = Receipt {
        scope: o.row.id.clone(),
        epoch: o.row.epoch,
        head,
    };
    frame::write_json(w, Type::Receipt, &receipt.to_value()).map_err(|_| "io_failed")?;
    w.flush().map_err(|_| "io_failed")?;
    Ok(None)
}

/// Under the work lock: the unit admitted and its buffers removed, then,
/// admitted, its budget spent and its `unit` line written, one even when
/// `HEAD`'s fsync failed, since `HEAD` moved. The new head, and whether
/// `HEAD` was fsynced.
fn admit(s: &mut Session<'_>, sc: &mut Scope, b: Built) -> Result<(Head, bool), Refusal> {
    let buffers: Vec<PathBuf> = b.unit.buffers.iter().map(|(_, p)| p.clone()).collect();
    let got = admit_unit(&mut sc.opened, b.unit);
    if let Some(st) = &sc.staging {
        st.remove(&buffers);
    }
    let done = got.map_err(|e| (e.code, detail_of(&e, None)))?;
    s.budget.spend(b.sent);
    let o = &sc.opened;
    let head = Head {
        seq: o.view.as_ref().expect("opened").head_record().seq,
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
    Ok((head, done.unsynced.is_none()))
}

/// Admits `unit`, first making the epoch's vault and its genesis when the
/// view is the derived genesis alone; a first commit that is refused
/// removes what it made and nothing else. §FS-replica.6 item 7
/// §FS-replica.1 item 4
fn admit_unit(o: &mut Opened, unit: Unit) -> Result<Appended, Error> {
    let mut made = None;
    if o.store.is_none() {
        let m = made.insert(Made::default());
        match admit::make_epoch(&o.root, &o.row.id, Modes::REPLICA, m) {
            Ok(store) => o.store = Some(store),
            Err(e) => {
                admit::unmake_epoch(&o.root, &o.row.id, m);
                return Err(e);
            }
        }
    }
    let (store, view) = (o.store.as_ref(), o.view.as_mut());
    let (store, view) = (store.expect("made"), view.expect("opened"));
    let got = chain::admit(store, view, unit, failpoint::scaled(lock::BOUND));
    if let (Err(_), Some(m)) = (&got, &made) {
        o.store = None;
        admit::unmake_epoch(&o.root, &o.row.id, m);
    }
    got
}
