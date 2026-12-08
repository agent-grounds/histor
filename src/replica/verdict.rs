//! The state frame home answers one offered scope with: the first refusal
//! that holds, in a fixed order, or the verdict computed from the live
//! epoch's vault opened read-only, and the repair pages it opens with. Home
//! opens no vault but an enrolled scope's live epoch at its layout path,
//! and refuses one whose genesis is not the pinned id: the guard against an
//! accident, not authentication. A scope it admits into keeps the view and
//! its control's sets for the session. §FS-replica.4 item 3
//! §FS-replica.1 item 3 §FS-replica.8 items 1-2

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::control::{self, Suspension};
use super::enroll::{Receiver, Row};
use super::epoch;
use super::guard::Process;
use super::hello::{ControlDigest, KindName, Offered};
use super::layout;
use super::proto::{Code, Head};
use super::state_frame::{State, Verdict};
use crate::model::ids::{ObjectId, RecordId};
use crate::store::records::Kind;
use crate::store::vault::Modes;
use crate::store::view::{Pins, SessionView};
use crate::store::{chain, fsync_renamed, Store};

/// What a scope home admits into keeps from its state frame: its row, its
/// epoch's vault path, the live control's carried set and rejected suffix,
/// the offer and the ids its repair pages ask for. The vault and its view
/// are opened again at the scope's turn, so a session holds one scope's
/// view at a time. §FS-replica.6 item 7 §FS-replica.8 item 2
pub struct Opened {
    pub row: Row,
    pub root: PathBuf,
    pub pins: Pins,
    pub store: Option<Store>,
    pub view: Option<SessionView>,
    pub carried: BTreeSet<ObjectId>,
    pub rejected: BTreeSet<RecordId>,
    pub offer: Option<Head>,
    pub repair: Vec<ObjectId>,
}

/// Whether home admits records of a kind a hello declares: every kind it
/// knows but `observe`, which has no writer. §FS-replica.4 item 6
/// §FS-replica.6 item 2
fn admissible(k: &KindName) -> bool {
    matches!(k.kind(), Some(kind) if kind != Kind::Observe)
}

/// The state frame of one offered scope, and what admission keeps of a
/// `send` or `noop` scope. `max_record` is the hello's. §FS-replica.4 item 3
pub fn state(
    entry: &Receiver,
    p: &Process,
    max_record: u64,
    o: &Offered,
    suspended: &Suspension,
) -> (State, Option<Opened>) {
    let limits = entry.limits;
    let base = State {
        scope: o.scope.clone(),
        epoch: None,
        verdict: Verdict::Refused,
        code: None,
        head: None,
        fork_seq: None,
        max_record_bytes: limits.max_record_bytes.min(max_record),
        max_object_bytes: limits.max_object_bytes,
        session_bytes: limits.session_bytes,
        repair: false,
        acks: Vec::new(),
        resume: None,
        control: None,
    };
    let refuse = |s: State, code: &'static str| State {
        code: Some(Code::of(code)),
        ..s
    };
    let Some(row) = entry.row(&o.scope) else {
        return (refuse(base, "scope_forbidden"), None);
    };
    let s = State {
        epoch: Some(row.epoch),
        ..base
    };
    if !o.kinds.iter().all(admissible) {
        return (refuse(s, "protocol_unsupported"), None);
    }
    if suspended.holds(&row.id) {
        return (refuse(s, "home_suspended"), None);
    }
    let checked = epoch::check(&entry.control, row, p)
        .and_then(|c| epoch::covers(entry, row, &c.0, p).map(|()| c));
    let (control, relayed) = match checked {
        Ok(c) => c,
        Err(_) => return (refuse(s, "epoch_control_invalid"), None),
    };
    if o.epoch != row.epoch {
        let s = State {
            control: Some(relayed),
            ..refuse(s, "epoch_unaccepted")
        };
        return (s, None);
    }
    // Home admits under no record but the one the sender accepted, which
    // its hello names past epoch 1. §FS-replica.11 items 2-3
    let named = (row.epoch > 1).then(|| ControlDigest::of(&relayed.statement));
    if o.control != named {
        return (refuse(s, "epoch_control_invalid"), None);
    }
    let pins = Pins {
        scope: row.id.clone(),
        policies: row.policies.clone(),
        max_record_bytes: s.max_record_bytes,
        max_object_bytes: s.max_object_bytes,
    };
    let root = layout::vault(&entry.tree, &row.id, row.epoch);
    let (store, mut view) = match view(&root, pins.clone()) {
        Err(code) => return (refuse(s, code), None),
        Ok(Some((store, view))) => (Some(store), Some(view)),
        Ok(None) => (None, None),
    };
    let (verdict, head, fork_seq) = judge(view.as_ref(), o.offer.as_ref());
    let s = State {
        verdict,
        head,
        fork_seq,
        ..s
    };
    if !matches!(verdict, Verdict::Send | Verdict::Noop) {
        return (s, None);
    }
    if let Some(v) = view.as_mut() {
        v.carried = control.carried.clone();
    }
    let repair = match (&store, &view) {
        (Some(st), Some(v)) => repair_ids(entry, row, p, st, v),
        _ => Vec::new(),
    };
    let opened = Opened {
        row: row.clone(),
        root,
        pins,
        store: None,
        view: None,
        carried: control.carried,
        rejected: control.rejected,
        offer: o.offer.clone(),
        repair,
    };
    let s = State {
        repair: !opened.repair.is_empty(),
        ..s
    };
    (s, Some(opened))
}

/// The ids the repair pages ask for: those the host's list names that a
/// record at or below home's head names, less every effective erasure
/// target and carried id. §FS-replica.8 items 1-2
fn repair_ids(
    entry: &Receiver,
    row: &Row,
    p: &Process,
    store: &Store,
    view: &SessionView,
) -> Vec<ObjectId> {
    let mut listed = control::repair_list(&entry.control, &row.id, row.epoch, p);
    listed.retain(|id| !view.withheld(id));
    let mut named = BTreeSet::new();
    for item in chain::walk(&store.vault, view.head()) {
        let Ok((_, r)) = item else {
            break;
        };
        named.extend(r.objects.iter().filter(|o| listed.contains(*o)).cloned());
    }
    named.into_iter().collect()
}

/// The live epoch's vault and view, read-only, or `None` while its vault
/// does not exist: no directory, no `VAULT_FORMAT` and no `HEAD`, or a vault
/// whose genesis is not yet written. A vault home cannot build a view of
/// refuses the scope with the code it failed with. The `HEAD` read is made
/// durable before it is reported, as a refused commit may have left its
/// rename unsynced. §FS-replica.6 item 7 §FS-replica.4 item 3
fn view(root: &std::path::Path, pins: Pins) -> Result<Option<(Store, SessionView)>, &'static str> {
    let store = match Store::open_replica(root, Modes::REPLICA) {
        Ok(s) => s,
        Err(e) if e.code == "scope_unknown" => return Ok(None),
        Err(e) => return Err(e.code),
    };
    if chain::head_absent(&store.vault) {
        return Ok(None);
    }
    let view = SessionView::build(&store.vault, pins).map_err(|e| e.code)?;
    let head = chain::head_path(&store.vault);
    fsync_renamed(&store.vault, &head).map_err(|_| "io_failed")?;
    Ok(Some((store, view)))
}

/// The verdict from home's view against the offer, home's head, and the
/// `seq` it forks at. §FS-replica.4 item 3
pub(super) fn judge(
    view: Option<&SessionView>,
    offer: Option<&Head>,
) -> (Verdict, Option<Head>, Option<u64>) {
    let Some(view) = view else {
        return match offer {
            None => (Verdict::Noop, None, None),
            Some(_) => (Verdict::Send, None, None),
        };
    };
    let head = Head {
        seq: view.head_record().seq,
        head: view.head().clone(),
    };
    let (verdict, fork_seq) = match offer {
        None if head.seq == 0 => (Verdict::Noop, None),
        None => (Verdict::Behind, None),
        Some(o) if head.seq < o.seq => (Verdict::Send, None),
        Some(o) if view.at(o.seq) != Some(&o.head) => (Verdict::Diverged, Some(o.seq)),
        Some(o) if head.seq == o.seq => (Verdict::Noop, None),
        Some(_) => (Verdict::Behind, None),
    };
    (verdict, Some(head), fork_seq)
}
