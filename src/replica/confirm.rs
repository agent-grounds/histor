//! `histor replica erase-confirm SCOPE_ID EPOCH INTENT`, run at home as the
//! receiving uid after the owner's decision, which the host authenticates
//! and histor does not: the arguments and the umask, then the enrollment,
//! read as receive reads it, its entry, row and epoch, live or frozen, and
//! the epoch's vault at its layout path; then the store deletes the intent's
//! target files and the epoch's ledger gets its `erase_confirmed` line.
//! Naming no enrolled replica epoch guards against an accident, such as an
//! origin vault; it authenticates nothing. §FS-replica.10 item 2
//! §FS-replica.1 item 3

use std::fs;
use std::path::Path;

use super::admit_session;
use super::enroll;
use super::guard::Process;
use super::layout;
use super::ledger::Event;
use crate::model::ids::{RecordId, ScopeId};
use crate::model::trees::parse_decimal;
use crate::store::vault::Modes;
use crate::store::{confirm, lock, Store};

/// Why erase-confirm stopped: its code, its detail and its exit, and the
/// intent when it had deleted a file first, which its result then reports.
/// §FS-cli.5 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    pub code: &'static str,
    pub detail: String,
    pub exit: i32,
    pub changed: Option<RecordId>,
}

fn failed(code: &'static str, detail: impl Into<String>, exit: i32) -> Failed {
    Failed {
        code,
        detail: detail.into(),
        exit,
        changed: None,
    }
}

fn usage(detail: impl Into<String>) -> Failed {
    failed("usage", detail, 2)
}

/// The arguments: a full 32-hex scope id, a canonical decimal epoch of at
/// least 1, and the 64-hex id of a record. Anything else is `usage`.
/// §FS-replica.10 item 2
fn arguments(scope: &str, epoch: &str, intent: &str) -> Result<(ScopeId, u64, RecordId), Failed> {
    let scope =
        ScopeId::from_hex(scope).ok_or_else(|| usage("SCOPE_ID is not 32 lowercase hex"))?;
    let epoch = parse_decimal(epoch)
        .filter(|n| *n >= 1)
        .ok_or_else(|| usage("EPOCH is not a decimal of at least 1"))?;
    let intent =
        RecordId::from_hex(intent).ok_or_else(|| usage("INTENT is not 64 lowercase hex"))?;
    Ok((scope, epoch, intent))
}

/// Runs erase-confirm and returns the intent whose targets are now all
/// gone from the epoch. Each refusal before the store is called deletes
/// nothing; a store error after a deletion carries the intent.
/// §FS-replica.10 item 2 §FS-replica.14 item 3
pub fn run(
    enrollment: &Path,
    scope: &str,
    epoch: &str,
    intent: &str,
    p: &Process,
) -> Result<RecordId, Failed> {
    let (scope, n, intent) = arguments(scope, epoch, intent)?;
    if !p.umask_allows_group_read() {
        return Err(usage(
            "the umask masks group read or search; erase-confirm needs one such as 027",
        ));
    }
    let e = enroll::load(enrollment, p).map_err(|why| {
        let d = format!(
            "the enrollment {} is refused: {}",
            enrollment.display(),
            why.0
        );
        usage(d)
    })?;
    let forbidden = |d: &str| failed("scope_forbidden", d, 1);
    let entry = e
        .of_uid(p.uid())
        .ok_or_else(|| forbidden("this uid is no enrolled receiver"))?;
    let row = entry
        .row(&scope)
        .ok_or_else(|| forbidden("the entry enrolls no row of SCOPE_ID"))?;
    if n != row.epoch && !row.frozen.contains(&n) {
        return Err(forbidden(
            "EPOCH is neither the row's live epoch nor a frozen one",
        ));
    }
    let root = layout::vault(&entry.tree, &scope, n);
    let unknown = || failed("scope_unknown", "the epoch has no vault's directory", 1);
    if !fs::symlink_metadata(&root).is_ok_and(|m| m.is_dir()) {
        return Err(unknown());
    }
    let store = Store::open_replica(&root, Modes::REPLICA).map_err(|_| unknown())?;
    let wait = crate::failpoint::scaled(lock::BOUND);
    match confirm::delete_targets(&store, &scope, &intent, wait) {
        Ok(_) => {
            let line = Event::EraseConfirmed { intent: &intent };
            admit_session::ledger(entry).epoch(&scope, n, &line);
            Ok(intent)
        }
        Err((deleted, e)) => {
            let exit = match e.code {
                "selector_invalid" => 2,
                _ => 1,
            };
            Err(Failed {
                changed: (deleted > 0).then_some(intent),
                ..failed(e.code, e.detail, exit)
            })
        }
    }
}
