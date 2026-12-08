//! The advisory exclusive lock on the vault's `lock` file: waited for,
//! never stolen. A local writer waits without bound; admission waits within
//! one. §FS-append.2 item 3 §FS-replica.13 item 1 §AR-store

use std::fs::{File, OpenOptions, TryLockError};
use std::time::{Duration, Instant};

use super::vault::Vault;
use super::Error;

/// How long admission and repair wait for a vault's lock. §FS-replica.13 item 1
pub const BOUND: Duration = Duration::from_secs(60);

/// How often a bounded wait tries the lock again.
const POLL: Duration = Duration::from_millis(50);

/// Held while alive; dropping it closes the file and releases the lock.
pub struct Lock {
    _file: File,
}

fn open(vault: &Vault) -> Result<File, Error> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(vault.lock_file())
        .map_err(|e| Error::new("lock_failed", format!("open lock: {e}")))
}

/// Takes the scope's exclusive lock, waiting for any other writer.
/// §FS-append.1 step 1
pub fn exclusive(vault: &Vault) -> Result<Lock, Error> {
    let file = open(vault)?;
    file.lock()
        .map_err(|e| Error::new("lock_failed", format!("lock: {e}")))?;
    Ok(Lock { _file: file })
}

/// Takes the lock as [`exclusive`] does, but waits at most `limit`, trying
/// it again every 50 ms; a lock still held then is `lock_failed`. Only
/// foreign admission and repair wait this way. §FS-replica.6 item 6 step 1
pub fn exclusive_bounded(vault: &Vault, limit: Duration) -> Result<Lock, Error> {
    let file = open(vault)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Lock { _file: file }),
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(e)) => {
                return Err(Error::new("lock_failed", format!("lock: {e}")))
            }
        }
        let waited = start.elapsed();
        if waited >= limit {
            return Err(Error::new(
                "lock_failed",
                format!("the lock is still held after {} ms", limit.as_millis()),
            ));
        }
        std::thread::sleep(POLL.min(limit - waited));
    }
}

/// The lock a writer of `vault` takes: a replica vault's within `limit`,
/// as [`exclusive_bounded`], and a local vault's without bound.
/// §FS-replica.13 item 1 §FS-append.2 item 3
pub fn exclusive_for(vault: &Vault, limit: Duration) -> Result<Lock, Error> {
    match vault.modes() {
        Some(_) => exclusive_bounded(vault, limit),
        None => exclusive(vault),
    }
}
