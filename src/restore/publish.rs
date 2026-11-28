//! Staging beside the destination and one no-replace rename. A destination
//! that exists, or appears meanwhile, is refused. §FS-restore.3

use std::fs;
use std::path::{Path, PathBuf};

use crate::store::{fsync_dir, random_hex, Error};

/// A fresh staging path in the destination's parent directory; nothing is
/// created yet. Refuses an existing destination with `destination_exists`.
pub fn staging(to: &Path) -> Result<PathBuf, Error> {
    if fs::symlink_metadata(to).is_ok() {
        return Err(Error::new(
            "destination_exists",
            format!("{} exists", to.display()),
        ));
    }
    let name = to
        .file_name()
        .ok_or_else(|| Error::new("usage", "--to names no directory"))?;
    let parent = match to.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    if !parent.is_dir() {
        return Err(Error::new(
            "io_failed",
            format!("{} is not a directory", parent.display()),
        ));
    }
    let tag = random_hex(8)?;
    Ok(parent.join(format!(".{}.histor-staging-{tag}", name.to_string_lossy())))
}

/// Renames the staged tree onto `to` only if `to` does not exist, then
/// fsyncs the parent. §FS-restore.3
pub fn publish(staged: &Path, to: &Path) -> Result<(), Error> {
    no_replace_rename(staged, to)?;
    fsync_dir(
        to.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )
}

/// Removes a staged tree after a refusal; nothing is published.
pub fn discard(staged: &Path) {
    let _ = fs::remove_dir_all(staged);
}

#[cfg(target_os = "linux")]
fn no_replace_rename(from: &Path, to: &Path) -> Result<(), Error> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| {
        CString::new(p.as_os_str().as_bytes())
            .map_err(|_| Error::new("io_failed", "a NUL in a path"))
    };
    let (f, t) = (c(from)?, c(to)?);
    // SAFETY: both arguments are valid NUL-terminated paths for the call.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            f.as_ptr(),
            libc::AT_FDCWD,
            t.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    if e.kind() == std::io::ErrorKind::AlreadyExists {
        return Err(Error::new(
            "destination_exists",
            format!("{} appeared meanwhile", to.display()),
        ));
    }
    Err(Error::io("publish", e))
}

#[cfg(not(target_os = "linux"))]
fn no_replace_rename(from: &Path, to: &Path) -> Result<(), Error> {
    // Without renameat2 the check and the rename are two steps.
    if fs::symlink_metadata(to).is_ok() {
        return Err(Error::new(
            "destination_exists",
            format!("{} appeared meanwhile", to.display()),
        ));
    }
    fs::rename(from, to).map_err(|e| Error::io("publish", e))
}
