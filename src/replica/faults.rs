//! The organization's fault a forged acknowledgement or a control record
//! that fails makes: recorded in the run's one [`Faults`], so its entry
//! names the one before it in `faults.json` as every other fault's does,
//! before any scope's unit, and the run held by it. §FS-replica.13 item 6
//! §FS-replica.9 item 6 §FS-replica.10 item 6 §FS-replica.11 item 3

use super::output::{Detail, Ended};
use super::resume::{Cause, Faults};
use super::scope;
use super::send::Scope;
use super::state::StateDir;
use crate::store::canonical;

/// Records a fault of its cause for each scope of `found`, by index, before
/// any scope's unit, then holds the run. Once recorded, the organization is
/// sticky: a scope that ended with its own sticky code keeps it; a scope a
/// fault was found on ends `refused` with that fault's code, its first if
/// several, and `protocol_violation` as its detail for a request; and every
/// other scope, held only by the organization, ends `refused` with the
/// organization's code, the last fault's, and a null detail. A fault that
/// cannot be recorded ends `io_failed` the scope it was found on, whatever
/// ended it, its own code stored first, so the run says the fault went
/// unrecorded, and each other scope not yet ended other than by a
/// judgement that sent nothing. §FS-replica.13 item 6 §FS-replica.10 item 6
pub fn stick(
    scopes: &mut [Scope],
    found: &[(usize, Cause)],
    (organization, faults): (&str, &mut Faults),
    dir: &StateDir,
) {
    if found.is_empty() {
        return;
    }
    let at = canonical::utc_time(crate::failpoint::now());
    let recorded = found.iter().try_for_each(|&(i, cause)| {
        let s = &scopes[i];
        faults.add(dir, organization, (cause, &s.row.id, s.epoch()), &at)
    });
    let ok = recorded.is_ok();
    let org = match faults.sticky() {
        Some((code, _)) if ok => code,
        _ => "io_failed",
    };
    for (i, s) in scopes.iter_mut().enumerate() {
        let cause = found.iter().find(|(j, _)| *j == i).map(|(_, c)| *c);
        s.ended = Some(match (ok, cause) {
            (true, _) if s.own() => continue,
            (true, Some(c)) => {
                let detail = (c == Cause::Request).then_some(Detail::ProtocolViolation);
                Ended::code(c.code(), detail)
            }
            (false, Some(_)) => {
                scope::stick(s, dir);
                Ended::code("io_failed", None)
            }
            (false, None) if s.refused() => continue,
            (_, None) => Ended::code(org, None),
        });
    }
}
