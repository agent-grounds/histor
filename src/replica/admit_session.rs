//! One offered scope's exchange after the state frames: its repair pages,
//! then, for a `send` verdict, its units; a refusal ends its scope only, and
//! is written to the epoch's ledger. §FS-replica.4 item 4 §FS-replica.5
//! §FS-replica.6 §FS-replica.14 item 5

use std::io::{Read, Write};
use std::sync::Arc;

use serde_json::Value;

use super::enroll::Receiver;
use super::frame::{self, Type};
use super::ledger::{Event, Ledger};
use super::limits::{Budget, Progress, Refusal};
use super::need;
use super::proto::{abort_scope, is_empty, Code, Detail, Limit, Refused};
use super::receive::{next, payload, Failed};
use super::stage::Staging;
use super::state_frame::{State, Verdict};
use super::unit;
use super::verdict::Opened;
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::store::vault::{Modes, Vault};
use crate::store::view::SessionView;
use crate::store::{chain, Error, Store};

/// What every scope of a session shares. §FS-replica.13
pub struct Session<'a> {
    pub entry: &'a Receiver,
    pub progress: Arc<Progress>,
    pub budget: Budget,
    pub ledger: Ledger,
    /// The session's `max_record_bytes`. §FS-replica.6 item 1
    pub max_record: u64,
}

/// A scope home admits into, and its session directory once made.
pub struct Scope {
    pub opened: Opened,
    pub staging: Option<Staging>,
}

/// How a scope's exchange ended, the session going on.
#[derive(Debug)]
pub enum Out {
    Next,
    /// End of input.
    Input,
    /// A refusal of the scope, and the first `seq` of the unit it cut.
    Refused(Refusal, Option<u64>),
}

/// A code the wire knows: a store code the wire does not name is reported
/// as the nearest it does. §FS-replica.14 item 2
pub(super) fn wire(code: &'static str) -> &'static str {
    match Code::from_value(&Value::from(code)) {
        Ok(Code::Known(c)) => c,
        _ if code == "record_missing" => "bytes_missing",
        _ => "io_failed",
    }
}

/// The typed detail of a store refusal. §FS-replica.4 item 1
pub(super) fn detail_of(e: &Error, record: Option<&RecordId>) -> Option<Detail> {
    match e.code {
        "unit_too_large" => Some(Detail::Limit(match e.detail.as_str() {
            "record" => Limit::Record,
            "unit" => Limit::Unit,
            _ => Limit::Object,
        })),
        "policy_unpinned" => ObjectId::parse(&e.detail).map(Detail::Policy),
        _ => record.cloned().map(Detail::Record),
    }
}

/// Takes one offered scope's frames to its `next`; `false` is end of
/// input. A scope home does not admit into takes `next` and `abort` alone.
/// A refusal is sent, written to the epoch's ledger, and the frames the
/// sender had already sent are discarded. §FS-replica.4 item 4
pub fn scope(
    s: &mut Session<'_>,
    st: &State,
    opened: Option<Opened>,
    r: &mut impl Read,
    w: &mut impl Write,
) -> Result<bool, Failed> {
    let Some(opened) = opened else {
        return plain(r, &st.scope).map(|o| matches!(o, Out::Next));
    };
    let mut sc = Scope {
        opened,
        staging: None,
    };
    let out = match st.repair {
        true => match open_vault(s, &mut sc.opened) {
            Ok(()) => need::repair(s, &mut sc, r, w)?,
            Err(e) => Some(Out::Refused((e.code, None), None)),
        },
        false => None,
    };
    let out = match out {
        Some(o) => o,
        None if st.verdict == Verdict::Send => unit::units(s, &mut sc, r, w)?,
        None => plain(r, &st.scope)?,
    };
    let out = match out {
        Out::Refused((code, detail), seq) => {
            let code = wire(code);
            let id = sc.opened.row.id.clone();
            let refused = Refused {
                scope: Some(id.clone()),
                code: Code::of(code),
                detail: detail.clone(),
            };
            let e = Event::Refused {
                code: refused.code,
                detail: detail.as_ref(),
                seq: Some(seq),
            };
            s.ledger.epoch(&id, sc.opened.row.epoch, &e);
            frame::write_json(w, Type::Refused, &refused.to_value()).map_err(|_| "io_failed")?;
            w.flush().map_err(|_| "io_failed")?;
            need::drain(r)?
        }
        o => o,
    };
    Ok(matches!(out, Out::Next))
}

/// A scope's frames to its `next` when it admits nothing: `abort` naming
/// it discards nothing. §FS-replica.4 item 4
fn plain(r: &mut impl Read, id: &ScopeId) -> Result<Out, Failed> {
    loop {
        let Some(h) = next(r, &[Type::Next, Type::Abort], 0)? else {
            return Ok(Out::Input);
        };
        let Some(v) = payload(r, &h)? else {
            return Ok(Out::Input);
        };
        match h.kind {
            Type::Next => {
                return is_empty(&v)
                    .map(|_| Out::Next)
                    .map_err(|_| "protocol_violation")
            }
            _ if abort_scope(&v).ok().as_ref() == Some(id) => {}
            _ => return Err("protocol_violation"),
        }
    }
}

/// Opens the epoch's vault and builds its view at the scope's turn,
/// creating a new epoch's vault on its first record, its genesis derived
/// from the pinned id. §FS-replica.1 item 4 §FS-replica.6 items 2 and 7
pub(super) fn open_vault(s: &Session<'_>, o: &mut Opened) -> Result<(), Error> {
    if o.view.is_some() {
        return Ok(());
    }
    let _work = s.progress.work();
    let modes = Modes::REPLICA;
    if !Vault::exists(&o.root) || chain::head_absent(&Vault::at(&o.root)) {
        let v = Vault::create_replica(&o.root, modes)?;
        if chain::head_absent(&v) {
            chain::genesis(&v, &o.row.id)?;
        }
    }
    let store = Store::open_replica(&o.root, modes)?;
    let mut view = SessionView::build(&store.vault, o.pins.clone())?;
    view.carried = o.carried.clone();
    view.rejected = o.rejected.clone();
    (o.store, o.view) = (Some(store), Some(view));
    Ok(())
}

/// The session's ledger of `entry`'s tree. §FS-replica.7 item 1
pub fn ledger(entry: &Receiver) -> Ledger {
    Ledger {
        tree: entry.tree.clone(),
    }
}
