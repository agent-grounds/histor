//! Staging beside the destination and one no-replace rename. A destination
//! that exists, or appears meanwhile, is refused. §FS-restore.3

use std::ffi::OsString;
use std::fs::{self, File};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::store::{fsync_dir, random_hex, Error};

/// A staging directory beside the destination, held under an exclusive lock
/// while alive; a killed restore's lock goes with it. §DF-restore-staging-reclaimed
pub struct Stage {
    pub path: PathBuf,
    _lock: File,
}

/// Creates and locks a fresh, empty staging directory in the destination's
/// parent, after removing the staging no live restore holds. Refuses an
/// existing destination with `destination_exists`. §FS-restore.3
pub fn staging(to: &Path) -> Result<Stage, Error> {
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
    let prefix = [b".", name.as_bytes(), b".histor-staging-"].concat();
    reclaim(&parent, &prefix);
    // A concurrent restore may reclaim a fresh directory before its lock is
    // taken; the creator then sees it gone and takes another name.
    for _ in 0..8 {
        let tag = random_hex(8)?;
        let path = parent.join(OsString::from_vec([&prefix[..], tag.as_bytes()].concat()));
        fs::create_dir(&path).map_err(|e| Error::io("create staging", e))?;
        let lock = File::open(&path).map_err(|e| Error::io("open staging", e))?;
        if lock.try_lock().is_ok() && same_file(&path, &lock) {
            return Ok(Stage { path, _lock: lock });
        }
    }
    Err(Error::new("io_failed", "staging was reclaimed meanwhile"))
}

/// Removes each staging sibling named by `prefix` and a 16-hex tag whose lock
/// can be taken: no live restore holds it. §FS-restore.3 §DF-restore-staging-reclaimed
fn reclaim(parent: &Path, prefix: &[u8]) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(tag) = name.as_bytes().strip_prefix(prefix) else {
            continue;
        };
        let hex = tag.len() == 16 && tag.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !hex || !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = e.path();
        if let Ok(f) = File::open(&path) {
            if f.try_lock().is_ok() && same_file(&path, &f) {
                let _ = fs::remove_dir_all(&path);
            }
        }
    }
}

/// Whether `path` still names the directory `f` holds open.
fn same_file(path: &Path, f: &File) -> bool {
    match (fs::symlink_metadata(path), f.metadata()) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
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
