//! The advisory exclusive lock on the vault's `lock` file: waited for,
//! never stolen. §FS-append.2 item 3 §AR-store

use std::fs::{File, OpenOptions};

use super::vault::Vault;
use super::Error;

/// Held while alive; dropping it closes the file and releases the lock.
pub struct Lock {
    _file: File,
}

/// Takes the scope's exclusive lock, waiting for any other writer.
/// §FS-append.1 step 1
pub fn exclusive(vault: &Vault) -> Result<Lock, Error> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(vault.lock_file())
        .map_err(|e| Error::new("lock_failed", format!("open lock: {e}")))?;
    file.lock()
        .map_err(|e| Error::new("lock_failed", format!("lock: {e}")))?;
    Ok(Lock { _file: file })
}
