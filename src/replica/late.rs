//! Home's refusal of a scope the sender left by `abort` before home's empty
//! page, read late. Home sent it at an earlier answer of that page, and the
//! sender reads nothing between a page's answers, so it may be the first
//! frame the sender reads after that scope's `next`: in a later scope, or
//! after `bye`. It is kept for that scope rather than taken for a frame
//! outside the protocol, and ends it with home's code in place of `sent` or
//! `held`. §FS-replica.4 item 4 §FS-replica.9 item 5

use super::exchange::refused;
use super::frame::Type;
use super::proto::{parse, Refused};
use super::send::Scope;
use super::state::StateDir;
use crate::model::ids::ScopeId;

/// The scope whose refusal may be the next frame home sends, and that
/// refusal once read.
#[derive(Debug, Default)]
pub struct Late {
    owed: Option<ScopeId>,
    kept: Option<(ScopeId, Vec<u8>)>,
}

impl Late {
    /// The sender left `scope`'s unit before home's empty page.
    pub fn owe(&mut self, scope: &ScopeId) {
        self.owed = Some(scope.clone());
    }

    /// Whether the next frame home sends may still be a late refusal.
    pub fn owed(&self) -> bool {
        self.owed.is_some()
    }

    /// Passes on a frame read, the first since `owe` included, unless it is
    /// a `refused` that names the owed scope: that one is kept, and `None`
    /// says to read on. A second refusal of that scope is not kept.
    pub fn pass(&mut self, kind: Type, payload: Vec<u8>) -> Option<Vec<u8>> {
        let Some(scope) = self.owed.take() else {
            return Some(payload);
        };
        let names = kind == Type::Refused
            && parse(&payload)
                .ok()
                .and_then(|v| Refused::from_value(&v).ok())
                .is_some_and(|r| r.scope.as_ref() == Some(&scope));
        match names {
            true => {
                self.kept = Some((scope, payload));
                None
            }
            false => Some(payload),
        }
    }

    /// Ends the scope a kept refusal names with home's code, unless a code
    /// of the sender's own has already ended it.
    pub fn apply(&mut self, scopes: &mut [Scope], dir: &StateDir) {
        let Some((id, payload)) = self.kept.take() else {
            return;
        };
        let ours = |s: &Scope| s.ended.as_ref().is_some_and(|e| !e.status.ok());
        for s in scopes.iter_mut().filter(|s| s.row.id == id && !ours(s)) {
            // It names this scope, so it ends it and never the session.
            let _ = refused(s, &payload, dir);
        }
    }
}
