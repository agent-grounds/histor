//! The vault, its chain and its one byte form. This module is the only code
//! that writes inside a vault. §AR-store §FS-vault

pub mod admit;
#[cfg(test)]
mod admit_tests;
pub mod canonical;
pub mod chain;
pub mod checked;
mod closure;
pub mod confirm;
pub mod erasure;
pub mod index;
pub mod kinds;
pub mod lock;
pub mod objects;
pub mod records;
pub mod repair;
pub mod safe;
pub mod vault;
pub mod view;
pub mod withheld;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use serde_json::{json, Value};

use crate::model::ids::{hex, ObjectId, RecordId, ScopeId};
use records::Record;
use vault::{Modes, Vault};
use withheld::Withheld;

/// A store failure: an error code of §FS-cli.6, or a verify finding code
/// of §FS-verify.3 when a finding caused it, and a detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub code: &'static str,
    pub detail: String,
}

impl Error {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Error {
        Error {
            code,
            detail: detail.into(),
        }
    }

    /// An I/O failure: `disk_full` when the device or a quota is full,
    /// ENOSPC or EDQUOT, `io_failed` otherwise. §FS-cli.6 §FS-replica.13 item 3
    pub fn io(context: &str, e: io::Error) -> Error {
        let code = match e.raw_os_error() {
            Some(libc::ENOSPC | libc::EDQUOT) => "disk_full",
            _ => "io_failed",
        };
        Error::new(code, format!("{context}: {e}"))
    }
}

/// Verify findings that always fail. §FS-verify.3
pub const FAILING: [&str; 19] = [
    "head_missing",
    "record_hash_mismatch",
    "record_noncanonical",
    "record_invalid",
    "parent_missing",
    "sequence_invalid",
    "scope_mismatch",
    "unsupported_version",
    "object_missing",
    "object_mismatch",
    "native_verify_failed",
    "dependency_missing",
    "erase_pending",
    "index_inconsistent",
    "witness_ahead",
    "witness_conflict",
    "witness_foreign",
    "witness_invalid_signature",
    "epoch_control_invalid",
];

/// Informational verify findings. §FS-verify.3
pub const INFORMATIONAL: [&str; 7] = [
    "erased",
    "erased_present",
    "external_dependency_unchecked",
    "orphan_staging",
    "unreferenced_object",
    "index_missing",
    "index_stale",
];

/// One finding row `{code, record, object, detail}`. §FS-verify.3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub code: &'static str,
    pub record: Option<RecordId>,
    pub object: Option<ObjectId>,
    pub detail: String,
}

impl Finding {
    pub fn new(
        code: &'static str,
        record: Option<&RecordId>,
        object: Option<&ObjectId>,
        detail: impl Into<String>,
    ) -> Finding {
        Finding {
            code,
            record: record.cloned(),
            object: object.cloned(),
            detail: detail.into(),
        }
    }

    pub fn failing(&self) -> bool {
        FAILING.contains(&self.code)
    }

    pub fn to_value(&self) -> Value {
        json!({
            "code": self.code,
            "record": self.record.as_ref().map(ToString::to_string),
            "object": self.object.as_ref().map(ToString::to_string),
            "detail": self.detail,
        })
    }
}

/// Sorts by `(code, record, object)`, null before any value, then by
/// canonical row bytes. §FS-verify.3 §FS-output.3
pub fn sort_findings(findings: &mut Vec<Finding>) {
    findings.sort_by(|a, b| {
        (a.code, &a.record, &a.object, &a.detail).cmp(&(b.code, &b.record, &b.object, &b.detail))
    });
    findings.dedup();
}

/// `n` random bytes as lowercase hex, read from `/dev/urandom`.
pub fn random_hex(n: usize) -> Result<String, Error> {
    let mut buf = vec![0u8; n];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|e| Error::io("/dev/urandom", e))?;
    Ok(hex(&buf))
}

/// fsyncs a directory, making its entries durable. §FS-append.1 step 5
pub fn fsync_dir(dir: &Path) -> Result<(), Error> {
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(|e| Error::io(&format!("fsync {}", dir.display()), e))
}

#[cfg(test)]
thread_local! {
    /// A target whose directory fsync fails, as EIO would, past `n` passes.
    pub static FAIL_FSYNC_AFTER: std::cell::RefCell<Option<(PathBuf, u32)>> =
        const { std::cell::RefCell::new(None) };
}

/// fsyncs the directory a rename put `target` in, which a test can make
/// fail for one target. §FS-append.1 step 5 §FS-replica.14 item 5
pub fn fsync_renamed(vault: &Vault, target: &Path) -> Result<(), Error> {
    #[cfg(test)]
    if FAIL_FSYNC_AFTER.with(|t| match &mut *t.borrow_mut() {
        Some((p, n)) if p == target => n.checked_sub(1).map(|m| *n = m).is_none(),
        _ => false,
    }) {
        return Err(Error::new("io_failed", "simulated fsync after a rename"));
    }
    fsync_dir(target.parent().unwrap_or(vault.root()))
}

/// Creates `dir` in `vault` if missing, with the vault's directory mode, and
/// when it was created fsyncs its parent. §FS-replica.3 item 5
pub fn ensure_dir(vault: &Vault, dir: &Path) -> Result<(), Error> {
    match vault.create_dir(dir) {
        Ok(()) => fsync_dir(dir.parent().unwrap_or(Path::new("/"))),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(Error::io(&format!("create {}", dir.display()), e)),
    }
}

fn staging_name(vault: &Vault) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    vault
        .tmp()
        .join(format!("{}-{n}-{nanos}", std::process::id()))
}

/// Removes what `tmp/` holds. Every writer stages there only under the
/// lock, so to the lock's holder anything left is a crashed writer's and
/// confers nothing. Best effort: a leftover that stays is still reported by
/// verify as `orphan_staging`. §FS-append.2 item 1
pub fn reclaim_staging(vault: &Vault) {
    for e in fs::read_dir(vault.tmp()).into_iter().flatten().flatten() {
        let _ = match e.file_type() {
            Ok(t) if t.is_dir() => fs::remove_dir_all(e.path()),
            _ => fs::remove_file(e.path()),
        };
    }
}

/// Stages `bytes` in the vault's `tmp/`, fsyncs it, renames it over `target`
/// and fsyncs the touched directory links. §FS-append.1 step 5
pub fn publish_file(vault: &Vault, target: &Path, bytes: &[u8]) -> Result<(), Error> {
    match replace_file(vault, target, bytes)? {
        None => Ok(()),
        Some(e) => Err(e),
    }
}

/// [`publish_file`] for a rename that is a commit point. `Err` leaves
/// `target` as it was; `Ok(Some(e))` means `target` was replaced but fsyncing
/// its directory failed, so the change is made and not yet durable.
/// §FS-append.2 item 4
pub fn replace_file(vault: &Vault, target: &Path, bytes: &[u8]) -> Result<Option<Error>, Error> {
    replace_from(vault, target, &mut &bytes[..])
}

/// [`publish_file`] for bytes copied from `src` through one fixed buffer,
/// as a scope image copies an object's frame. §FS-append.1 step 4
pub fn publish_from(vault: &Vault, target: &Path, src: &mut impl io::Read) -> Result<(), Error> {
    match replace_from(vault, target, src)? {
        None => Ok(()),
        Some(e) => Err(e),
    }
}

fn replace_from(
    vault: &Vault,
    target: &Path,
    src: &mut impl io::Read,
) -> Result<Option<Error>, Error> {
    let staged = staging_name(vault);
    let dir = target.parent().unwrap_or(vault.root());
    let renamed = (|| {
        let mut f = vault
            .create_file(&staged)
            .map_err(|e| Error::io("stage", e))?;
        io::copy(src, &mut f).map_err(|e| Error::io("stage", e))?;
        f.sync_all().map_err(|e| Error::io("fsync", e))?;
        ensure_dir(vault, dir)?;
        fs::rename(&staged, target).map_err(|e| Error::io("publish", e))
    })();
    if renamed.is_err() {
        let _ = fs::remove_file(&staged);
    }
    renamed?;
    Ok(fsync_renamed(vault, target).err())
}

/// An open vault, for reading and for the one append path in [`chain`].
pub struct Store {
    pub vault: Vault,
    erasures: OnceLock<chain::Erasures>,
    withheld: Withheld, // the verified carried set, §FS-replica.11 item 5
}

impl Store {
    /// Opens a vault whose `VAULT_FORMAT` is this version's. §FS-vault.1
    pub fn open(root: &Path) -> Result<Store, Error> {
        Ok(Store {
            vault: Vault::open(root)?,
            erasures: OnceLock::new(),
            withheld: Withheld::default(),
        })
    }

    /// Opens a replica epoch's vault, whose writers create every file and
    /// directory with `modes`. §FS-replica.3 item 5
    pub fn open_replica(root: &Path, modes: Modes) -> Result<Store, Error> {
        Ok(Store {
            vault: Vault::open(root)?.with_modes(modes),
            erasures: OnceLock::new(),
            withheld: Withheld::default(),
        })
    }

    /// The authoritative `HEAD`.
    pub fn head(&self) -> Result<RecordId, Error> {
        chain::read_head(&self.vault)
    }

    /// A record whose bytes hash to its name, are canonical and well shaped.
    pub fn record(&self, id: &RecordId) -> Result<Record, Error> {
        records::read(&self.vault, id)
            .map(|(r, _)| r)
            .map_err(|(code, detail)| match code {
                "record_missing" => Error::new("bytes_missing", detail),
                _ => Error::new(code, detail),
            })
    }

    /// The scope id the chain carries, read from `HEAD`'s record.
    pub fn scope_id(&self) -> Result<ScopeId, Error> {
        Ok(self.record(&self.head()?)?.scope)
    }

    /// The effective erasures: every target of an `erase-intent` up to
    /// `HEAD`, whatever cut a reader answers from. §FS-erase.3
    pub fn erasures(&self) -> Result<&chain::Erasures, Error> {
        if let Some(e) = self.erasures.get() {
            return Ok(e);
        }
        let e = chain::erasures(&self.vault, &self.head()?, &self.withheld)?;
        Ok(self.erasures.get_or_init(|| e))
    }

    /// The bytes of an object, refused when erased, missing or corrupt.
    /// §FS-show item 5 §FS-erase.3
    pub fn object(&self, id: &ObjectId) -> Result<Vec<u8>, Error> {
        self.erasures()?.refuse(id)?;
        objects::read(&self.vault, id).map_err(|(code, detail)| Error::new(code, detail))
    }

    /// [`Store::object`] as a stream: the object is checked through one
    /// fixed buffer, then its bytes are decoded as the caller copies them.
    /// §FS-append.1 step 4 §FS-show item 5 §FS-erase.3
    pub fn open_object(&self, id: &ObjectId) -> Result<objects::Reader, Error> {
        self.erasures()?.refuse(id)?;
        objects::open(&self.vault, id).map_err(|(code, detail)| Error::new(code, detail))
    }

    /// Every record id in the chain from `from` to genesis, newest first.
    pub fn chain(&self, from: &RecordId) -> Result<Vec<(RecordId, Record)>, Error> {
        chain::walk(&self.vault, from).collect()
    }

    /// The object ids every record in `chain` names.
    pub fn referenced(chain: &[(RecordId, Record)]) -> BTreeSet<ObjectId> {
        chain
            .iter()
            .flat_map(|(_, r)| r.objects.iter().cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full quota is a full disk to every writer. §FS-replica.13 item 3
    #[test]
    fn a_full_device_or_quota_is_disk_full() {
        for errno in [libc::ENOSPC, libc::EDQUOT] {
            let e = Error::io("write", io::Error::from_raw_os_error(errno));
            assert_eq!(e.code, "disk_full", "{errno}");
        }
        let e = Error::io("write", io::Error::from_raw_os_error(libc::EIO));
        assert_eq!(e.code, "io_failed");
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::PathBuf;

    /// A fresh directory under the system temp dir, removed on drop.
    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new(tag: &str) -> TempDir {
            let unique = super::staging_name(&super::Vault::at(std::path::Path::new("")));
            let name = unique.file_name().unwrap().to_string_lossy().into_owned();
            let dir = std::env::temp_dir().join(format!("histor-unit-{tag}-{name}"));
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
