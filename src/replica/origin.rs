//! The sender's reads of an origin vault, as the protected identity: every
//! file through the safe opener, owned by `origin_uid` with one link, read
//! capped, and every object through the store's bounded decoder. It never
//! takes the vault's lock and never writes in a vault. A refused file is
//! reported, never skipped. §FS-replica.9 item 2 §DA-replica-transport
//!
//! This gives neither path containment nor provenance: a parent directory
//! swapped for a symlink to files the owner owns is read, and what is read
//! must still hash to the id a record names.

use std::fs::File;
use std::io;
use std::path::Path;

use super::output::{Detail, Ended};
use super::proto::Limit;
use crate::model::ids::{ObjectId, RecordId};
use crate::store::chain;
use crate::store::checked::{self, CheckedReader};
use crate::store::objects;
use crate::store::records::{self, Record};
use crate::store::safe::{self, Case, Rule};
use crate::store::vault::{Vault, VAULT_FORMAT};

/// The caps of `HEAD` and `VAULT_FORMAT`. §FS-replica.9 item 2
pub const HEAD_CAP: u64 = 80;
pub const FORMAT_CAP: u64 = 32;

/// Why an origin read failed, each a scope's code and typed detail.
/// §FS-replica.9 item 2 §FS-replica.5 items 2 and 4
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The safe opener refused the file: `origin_file_refused` with its case.
    Refused(Case),
    /// A vault file that cannot be read or is not what it must be.
    Unreadable,
    /// A needed object that is absent: `bytes_missing`.
    Missing,
    /// A record or object past its cap: `unit_too_large`.
    TooLarge(Limit),
    /// An object whose frame or bytes are not its id's: `object_mismatch`.
    Mismatch,
    /// A genesis that is not the configured id: `identity_conflict`.
    Identity,
    /// The receipt or the cut left the chain: `origin_rewritten`, with
    /// `truncated` for a shorter chain.
    Rewritten { truncated: bool },
}

impl Fault {
    /// How the fault ends its scope. §FS-replica.9 item 7
    pub fn ended(self) -> Ended {
        match self {
            Fault::Refused(c) => Ended::code("origin_file_refused", Some(Detail::Case(c))),
            Fault::Unreadable => Ended::code("origin_file_refused", None),
            Fault::Missing => Ended::code("bytes_missing", None),
            Fault::TooLarge(l) => Ended::code("unit_too_large", Some(Detail::Limit(l))),
            Fault::Mismatch => Ended::code("object_mismatch", None),
            Fault::Identity => Ended::code("identity_conflict", None),
            Fault::Rewritten { truncated } => {
                Ended::code("origin_rewritten", truncated.then_some(Detail::Truncated))
            }
        }
    }
}

/// One origin vault, as the sender reads it.
#[derive(Clone, Debug)]
pub struct Origin {
    vault: Vault,
    rule: Rule,
    max_record: u64,
}

impl Origin {
    /// The vault at `root`, whose files `uid` owns; records are capped at
    /// `max_record` bytes. §FS-replica.9 item 2
    pub fn new(root: &Path, uid: u32, max_record: u64) -> Origin {
        Origin {
            vault: Vault::at(root),
            rule: Rule {
                owner: Some(uid),
                one_link: true,
            },
            max_record,
        }
    }

    /// Opens a vault file through the safe opener. An absent file is
    /// `missing`, any other failure `Unreadable`.
    fn open(&self, path: &Path, missing: Fault) -> Result<File, Fault> {
        match safe::open(path, self.rule) {
            Ok((f, _)) => Ok(f),
            Err(safe::Refusal::Case(c)) => Err(Fault::Refused(c)),
            Err(safe::Refusal::Io(e)) if e.kind() == io::ErrorKind::NotFound => Err(missing),
            Err(safe::Refusal::Io(_)) => Err(Fault::Unreadable),
        }
    }

    /// Reads a vault file capped; past the cap is `over`.
    fn read(&self, path: &Path, cap: u64, over: Fault) -> Result<Vec<u8>, Fault> {
        let f = self.open(path, Fault::Unreadable)?;
        safe::read_capped(f, cap).map_err(|e| match e.kind() {
            io::ErrorKind::FileTooLarge => over,
            _ => Fault::Unreadable,
        })
    }

    /// One safe read of `HEAD`, after `VAULT_FORMAT` is checked: the cut.
    /// §FS-replica.5 item 2
    pub fn head(&self) -> Result<RecordId, Fault> {
        let format = self.read(&self.vault.format_file(), FORMAT_CAP, Fault::Unreadable)?;
        if format != VAULT_FORMAT.as_bytes() {
            return Err(Fault::Unreadable);
        }
        let head = self.read(&chain::head_path(&self.vault), HEAD_CAP, Fault::Unreadable)?;
        std::str::from_utf8(&head)
            .ok()
            .and_then(|s| s.strip_suffix('\n'))
            .and_then(RecordId::parse)
            .ok_or(Fault::Unreadable)
    }

    /// One record, read capped at `max_record_bytes` and checked: its bytes
    /// hash to its id, are canonical and well shaped. §FS-replica.9 item 2
    pub fn record(&self, id: &RecordId) -> Result<(Record, Vec<u8>), Fault> {
        let path = records::path(&self.vault, id);
        let bytes = self.read(&path, self.max_record, Fault::TooLarge(Limit::Record))?;
        let r = records::parse_checked(id, &bytes).map_err(|_| Fault::Unreadable)?;
        Ok((r, bytes))
    }

    /// Walks from `from` toward genesis, newest first, checking that each
    /// `seq` is its parent's plus one. With `stop`, it ends before that
    /// record, which must be met at its own `seq`, else the chain was
    /// rewritten, and whose child must be at the next `seq`.
    /// §FS-replica.5 item 2
    pub fn walk(
        &self,
        from: &RecordId,
        stop: Option<(u64, &RecordId)>,
    ) -> Result<Vec<(RecordId, Record)>, Fault> {
        let mut out: Vec<(RecordId, Record)> = Vec::new();
        let mut next = Some(from.clone());
        while let Some(id) = next.take() {
            if let Some((seq, stop_id)) = stop {
                if &id == stop_id {
                    // A record past the stop whose `seq` skips ahead.
                    let child = out.last().map(|(_, c)| c.seq);
                    return match child.is_none_or(|c| Some(c) == seq.checked_add(1)) {
                        true => Ok(out),
                        false => Err(Fault::Unreadable),
                    };
                }
                // Another record at the stop's `seq`: the chain forked there.
                if out.last().and_then(|(_, c)| c.seq.checked_sub(1)) == Some(seq) {
                    return Err(Fault::Rewritten { truncated: false });
                }
            }
            let (r, _) = self.record(&id)?;
            if out
                .last()
                .is_some_and(|(_, c)| r.seq.checked_add(1) != Some(c.seq))
            {
                return Err(Fault::Unreadable);
            }
            match stop {
                Some((seq, _)) if out.is_empty() && r.seq <= seq => {
                    return Err(Fault::Rewritten {
                        truncated: r.seq < seq,
                    })
                }
                _ => {}
            }
            next = r.parent.clone();
            out.push((id, r));
        }
        match out.last() {
            Some((_, g)) if g.seq == 0 && stop.is_none() => Ok(out),
            _ => Err(Fault::Unreadable),
        }
    }

    /// An object for streaming: opened safely, then decoded through the
    /// bounded decoder, its frame within the compress bound of `limit`, the
    /// object limit, and at most `max` bytes. §FS-replica.9 item 2
    pub fn object(&self, id: &ObjectId, limit: u64, max: u64) -> Result<CheckedReader, Fault> {
        let f = self.open(&objects::path(&self.vault, id), Fault::Missing)?;
        checked::bounded(f, id, limit, max).map_err(|_| Fault::Mismatch)
    }
}

/// How a failed bounded read ends: past its cap, or bytes that are not the
/// id's. §FS-replica.5 item 4
pub fn read_fault(r: &CheckedReader) -> Fault {
    match r.failure_code() {
        Some("unit_too_large") => Fault::TooLarge(Limit::Object),
        _ => Fault::Mismatch,
    }
}
