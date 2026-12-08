//! Repair of a held object that is missing or corrupt, in place, from
//! bytes the sender sent again, under the bounded lock. It appends no record
//! and owes nothing to a transaction, so what it published stays when the
//! session ends or a later unit is cut. Home decodes no held object to judge
//! it: the host's repair list names it. §FS-replica.8 §AR-store item 4

use std::path::PathBuf;
use std::time::Duration;

use super::admit::restage;
use super::vault::Vault;
use super::view::SessionView;
use super::{lock, objects, reclaim_staging, Error, Store};
use crate::model::ids::ObjectId;

/// Repair's entry, beside `chain::admit`: under the lock, waited for at
/// most `lock_limit`, puts each re-staged replacement in place of a missing
/// or corrupt held copy. An erased or carried id refuses the batch `erased`
/// before any store call, and again once the view is rechecked under the
/// lock. §FS-replica.8 item 3 §AR-store item 4
pub fn repair_objects(
    store: &Store,
    view: &mut SessionView,
    repairs: &[(ObjectId, PathBuf)],
    lock_limit: Duration,
) -> Result<usize, Error> {
    refuse_withheld(view, repairs)?;
    let vault = &store.vault;
    let _lock = lock::exclusive_bounded(vault, lock_limit)?;
    reclaim_staging(vault);
    view.recheck(vault)?;
    refuse_withheld(view, repairs)?;
    replace(vault, view, repairs)
}

/// Refuses the batch, `erased`, when the view withholds any id of it: an
/// effective erasure target or a carried id is never repaired.
/// §FS-replica.8 item 2
fn refuse_withheld(view: &SessionView, repairs: &[(ObjectId, PathBuf)]) -> Result<(), Error> {
    match repairs.iter().find(|(id, _)| view.withheld(id)) {
        Some((id, _)) => Err(Error::new(
            "erased",
            format!("{id} is withheld, never repaired"),
        )),
        None => Ok(()),
    }
}

/// Re-stages each replacement from its buffer, as admission does, and puts
/// it in place of the held copy, which is not read. Returns how many were
/// replaced; a refusal of one leaves the ones before it in place.
/// §FS-replica.8 item 3
fn replace(
    vault: &Vault,
    view: &SessionView,
    repairs: &[(ObjectId, PathBuf)],
) -> Result<usize, Error> {
    for buffer in repairs {
        let staged = restage(
            vault,
            std::slice::from_ref(buffer),
            view.pins().max_object_bytes,
        )?;
        for s in staged {
            objects::place(vault, s)?;
        }
    }
    Ok(repairs.len())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::repair_objects;
    use crate::store::admit_tests::{capture, erasure, home, pins, scope, tip, LIMIT, POLICY};
    use crate::store::view::SessionView;
    use crate::store::{chain, objects, Store};

    /// §FS-replica.8 item 3: a repaired missing object is still held once
    /// the session's view and store are gone, and a corrupt one is
    /// replaced; an erased or a carried id refuses the batch `erased` and
    /// leaves the vault unchanged.
    #[test]
    fn repair_replaces_in_place_and_never_an_erased_or_carried_id() {
        let mut h = home("repair");
        let c = capture(&h.tip(), b"body", &[]);
        let unit = h.unit(&[&c], &[POLICY, b"body"]);
        h.admit(&unit).unwrap();
        let body = objects::hash(b"body");
        let held = objects::path(&h.store.vault, &body);

        fs::remove_file(&held).unwrap();
        let fix = [h.buffer(b"body")];
        let n = repair_objects(&h.store, &mut h.view, &fix, LIMIT).unwrap();
        assert_eq!(n, 1);
        // Nothing undoes it: not a refused unit's cleanup, not the session's end.
        let never = objects::hash(b"never sent");
        let refused = h.unit(&[&capture(&tip(&c), b"x", &[&never])], &[b"x"]);
        assert_eq!(h.admit(&refused).unwrap_err().code, "bytes_missing");
        let reopened = Store::open(h.store.vault.root()).unwrap();
        assert!(
            objects::check(&reopened.vault, &body).is_ok(),
            "the repair stayed"
        );

        fs::write(&held, b"not a frame").unwrap();
        let fix = [h.buffer(b"body")];
        repair_objects(&h.store, &mut h.view, &fix, LIMIT).unwrap();
        assert!(
            objects::check(&h.store.vault, &body).is_ok(),
            "corrupt replaced"
        );

        let i = erasure(&tip(&c), &[&body], None);
        let e = erasure(&tip(&i), &[&body], Some(tip(&i).0));
        let unit = h.unit(&[&i, &e], &[]);
        h.admit(&unit).unwrap();
        fs::remove_file(&held).unwrap();
        let carried = objects::hash(b"carried");
        h.view.carried.insert(carried.clone());
        let before = h.files();
        for bytes in [&b"body"[..], b"carried"] {
            let fix = [h.buffer(bytes)];
            let err = repair_objects(&h.store, &mut h.view, &fix, LIMIT).unwrap_err();
            assert_eq!(err.code, "erased");
        }
        assert_eq!(h.files(), before);
        assert!(!objects::held(&h.store.vault, &carried));
    }

    /// §FS-replica.8 item 2: an erasure another writer committed after the
    /// session's view was built is seen once the view is rechecked under the
    /// lock, and its target is refused `erased`, never put back.
    #[test]
    fn repair_refuses_an_id_erased_after_the_view_was_built() {
        let mut h = home("repair-stale");
        let c = capture(&h.tip(), b"body", &[]);
        let unit = h.unit(&[&c], &[POLICY, b"body"]);
        h.admit(&unit).unwrap();
        let body = objects::hash(b"body");
        let mut other = SessionView::build(&h.store.vault, pins(scope())).unwrap();
        let i = erasure(&tip(&c), &[&body], None);
        let e = erasure(&tip(&i), &[&body], Some(tip(&i).0));
        let unit = h.unit(&[&i, &e], &[]);
        chain::admit(&h.store, &mut other, unit.clone(), LIMIT).unwrap();
        fs::remove_file(objects::path(&h.store.vault, &body)).unwrap();
        assert!(!h.view.withheld(&body), "the session's view is stale");
        let fix = [h.buffer(b"body")];
        let err = repair_objects(&h.store, &mut h.view, &fix, LIMIT).unwrap_err();
        assert_eq!(err.code, "erased");
        assert!(!objects::held(&h.store.vault, &body));
        assert!(h.view.withheld(&body));
    }
}
