//! The organization's fault a forged acknowledgement makes: recorded in the
//! run's one [`Faults`], so its entry names the one before it in
//! `faults.json` as every other fault's does, before any scope's unit, and
//! the run held by it. §FS-replica.13 item 6 §FS-replica.9 item 6
//! §FS-replica.10 item 6

use super::output::Ended;
use super::resume::{Cause, Faults};
use super::send::Scope;
use super::state::StateDir;
use crate::store::canonical;

/// Records an `ack` fault for each scope of `found`, by index, before any
/// scope's unit, then holds the run: each scope not yet ended other than
/// by a judgement that sent nothing ends `refused` with the fault's code and
/// a null detail, or `io_failed` when a fault cannot be recorded. A scope
/// with a code of its own keeps it. §FS-replica.13 item 6 §FS-replica.10 item 6
pub fn stick(
    scopes: &mut [Scope],
    found: &[usize],
    (organization, faults): (&str, &mut Faults),
    dir: &StateDir,
) {
    if found.is_empty() {
        return;
    }
    let at = canonical::utc_time(crate::failpoint::now());
    let recorded = found.iter().try_for_each(|&i| {
        let s = &scopes[i];
        faults.add(dir, organization, (Cause::Ack, &s.row.id, s.epoch()), &at)
    });
    let ended = match recorded {
        Ok(()) => Ended::code(Cause::Ack.code(), None),
        Err(_) => Ended::code("io_failed", None),
    };
    for s in scopes.iter_mut() {
        if s.ended.as_ref().is_none_or(|e| e.status.ok()) {
            s.ended = Some(ended.clone());
        }
    }
}
