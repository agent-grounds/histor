//! The deletion `erase-confirm` makes in a replica epoch, after the owner's
//! decision the host authenticates: one intent's target files, under the
//! epoch's bounded lock, with the loop a local erasure's completion deletes
//! with. It appends no record and leaves `HEAD`, `refs/` and `index/` as
//! they were. §FS-replica.10 item 2

use std::time::Duration;

use super::records::Kind;
use super::{chain, erasure, lock, Error, Store};
use crate::model::ids::{RecordId, ScopeId};

/// Deletes the target files of `intent` from the replica epoch `store`, under
/// its lock waited for within `wait`, and appends nothing: `HEAD`, `refs/`
/// and `index/` stay as they were. The chain `HEAD` reaches must end in the
/// genesis of `scope`, else `identity_conflict`; `intent` must be one of its
/// erase-intents, else `selector_invalid`. How many files it deleted, a
/// file already gone counting as done, so a rerun deletes nothing; on an
/// error, with how many it had deleted first. §FS-replica.10 item 2
pub fn delete_targets(
    store: &Store,
    scope: &ScopeId,
    intent: &RecordId,
    wait: Duration,
) -> Result<usize, (usize, Error)> {
    let fail = |e| (0, e);
    let _lock = lock::exclusive_for(&store.vault, wait).map_err(fail)?;
    let head = chain::read_head(&store.vault).map_err(fail)?;
    let (mut targets, mut genesis) = (None, None);
    for item in chain::walk(&store.vault, &head) {
        let (id, r) = item.map_err(fail)?;
        if let (Kind::EraseIntent, Some(h), true) = (r.kind, &r.erasure, id == *intent) {
            targets = Some(h.targets.clone());
        }
        genesis = (r.seq == 0).then_some(r.scope);
    }
    if genesis.as_ref() != Some(scope) {
        let d = "the epoch's chain does not end in the genesis of its scope id";
        return Err(fail(Error::new("identity_conflict", d)));
    }
    // Each target of an intent of the chain is an effective erasure target
    // of it: the intent is all there is to check. §FS-replica.10 item 2
    let d = "INTENT is no erase-intent of the epoch's chain";
    let targets = targets.ok_or_else(|| fail(Error::new("selector_invalid", d)))?;
    match erasure::delete(
        &store.vault,
        &targets,
        |n| failpoint!("erase_confirm.after_delete_one" if n == 1),
    ) {
        (n, Ok(())) => Ok(n),
        (n, Err(e)) => Err((n, e)),
    }
}
