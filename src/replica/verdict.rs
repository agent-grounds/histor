//! The state frame home answers one offered scope with: the first refusal
//! that holds, in a fixed order, or the verdict computed from the live
//! epoch's vault opened read-only. Home opens no vault but an enrolled
//! scope's live epoch at its layout path, and refuses one whose genesis is
//! not the pinned id: the guard against an accident, not authentication.
//! §FS-replica.4 item 3 §FS-replica.1 item 3

use super::enroll::{Receiver, Row};
use super::epoch;
use super::guard::Process;
use super::hello::{KindName, Offered};
use super::layout;
use super::proto::{Code, Head};
use super::state_frame::{State, Verdict};
use crate::store::chain;
use crate::store::records::Kind;
use crate::store::vault::Vault;
use crate::store::view::{Pins, SessionView};

/// Whether home admits records of a kind a hello declares: every kind it
/// knows but `observe`, which has no writer. §FS-replica.4 item 6
/// §FS-replica.6 item 2
fn admissible(k: &KindName) -> bool {
    matches!(k.kind(), Some(kind) if kind != Kind::Observe)
}

/// The state frame of one offered scope. `max_record` is the hello's.
/// §FS-replica.4 item 3
pub fn state(entry: &Receiver, p: &Process, max_record: u64, o: &Offered) -> State {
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
        return refuse(base, "scope_forbidden");
    };
    let s = State {
        epoch: Some(row.epoch),
        ..base
    };
    if !o.kinds.iter().all(admissible) {
        return refuse(s, "protocol_unsupported");
    }
    let control = match epoch::check(&entry.control, row, p) {
        Ok((_, relayed)) => relayed,
        Err(_) => return refuse(s, "epoch_control_invalid"),
    };
    if o.epoch != row.epoch {
        return State {
            control: Some(control),
            ..refuse(s, "epoch_unaccepted")
        };
    }
    let pins = Pins {
        scope: row.id.clone(),
        policies: row.policies.clone(),
        max_record_bytes: s.max_record_bytes,
        max_object_bytes: s.max_object_bytes,
    };
    match view(entry, row, pins) {
        Err(code) => refuse(s, code),
        Ok(view) => {
            let (verdict, head, fork_seq) = judge(view.as_ref(), o.offer.as_ref());
            State {
                verdict,
                head,
                fork_seq,
                ..s
            }
        }
    }
}

/// The live epoch's view, read-only, or `None` while its vault does not
/// exist: no directory, no `VAULT_FORMAT` and no `HEAD`, or a vault whose
/// genesis is not yet written. A vault home cannot build a view of refuses
/// the scope with the code it failed with. §FS-replica.6 item 7
fn view(entry: &Receiver, row: &Row, pins: Pins) -> Result<Option<SessionView>, &'static str> {
    let root = layout::vault(&entry.tree, &row.id, row.epoch);
    let vault = match Vault::open(&root) {
        Ok(v) => v,
        Err(e) if e.code == "scope_unknown" => return Ok(None),
        Err(e) => return Err(e.code),
    };
    if chain::head_absent(&vault) {
        return Ok(None);
    }
    SessionView::build(&vault, pins)
        .map(Some)
        .map_err(|e| e.code)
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
