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
/// scope's unit, then holds the run. Once recorded, the organization is
/// sticky: a scope that ended with its own sticky code keeps it, and every
/// other scope, the ones the faults were found on and any that ended
/// otherwise among them, ends `refused` with the fault's code, which for an
/// `ack` fault is the organization's too, and a null detail. A fault that
/// cannot be recorded ends `io_failed` each scope not yet ended other than
/// by a judgement that sent nothing. §FS-replica.13 item 6
/// §FS-replica.10 item 6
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
    let ok = recorded.is_ok();
    let code = if ok { Cause::Ack.code() } else { "io_failed" };
    let ended = Ended::code(code, None);
    for s in scopes.iter_mut() {
        let held = if ok { s.own() } else { s.refused() };
        if !held {
            s.ended = Some(ended.clone());
        }
    }
}
