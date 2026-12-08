//! The session's buffers in `incoming`: a fresh session directory per
//! epoch, named by 32 random hex digits and flocked for its life, and one
//! buffer per object, created `O_CREAT|O_EXCL|O_NOFOLLOW` with mode 0600 and
//! filled from the object's data frames through one fixed buffer, hashed as
//! it is written. Nothing is written to the system's temporary directory,
//! and no byte is decoded: objects arrive as plaintext.
//! §FS-replica.3 item 3 §FS-replica.6 items 4-5

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::enroll::Receiver;
use super::frame::{self, Header, Type};
use super::layout;
use super::limits::Progress;
use super::proto::{abort_scope, is_empty};
use super::receive::{payload, Failed};
use crate::model::ids::{hex, ObjectId, ScopeId};
use crate::store::vault::Modes;
use crate::store::{random_hex, Error};

/// The one buffer an object's data streams through. §FS-replica.3 item 3
const CHUNK: usize = 64 * 1024;

/// A buffer's mode. §FS-replica.3 item 3
const BUFFER_MODE: u32 = 0o600;

/// Whether receive may start with this entry: `incoming` and `tree` each a
/// directory it can list and search, on two devices unless a test build's
/// entry allows one. §FS-replica.3 item 3
pub fn separate(entry: &Receiver) -> Result<(), &'static str> {
    // Listing needs read, and reaching `.` through it needs search.
    let dev = |p: &Path| match fs::read_dir(p).and_then(|_| fs::metadata(p.join("."))) {
        Ok(m) if m.is_dir() => Some(m.dev()),
        _ => None,
    };
    match (dev(&entry.tree), dev(&entry.incoming)) {
        (Some(_), Some(_)) if entry.allow_same_device => Ok(()),
        (Some(t), Some(i)) if t != i => Ok(()),
        (Some(_), Some(_)) => Err("incoming and tree are on one device"),
        _ => Err("tree or incoming is not a directory receive can list and search"),
    }
}

/// What filling a buffer came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Filled {
    /// Its bytes hash to the id, in a buffer at this path.
    Buffer(PathBuf),
    /// The scope is refused with this code, and the buffer is gone: a full
    /// device or quota, a failed write, or bytes of another id.
    Refused(&'static str),
    /// End of input inside the object; the buffer is gone.
    End,
    /// An `abort` of the unit between two data frames; the buffer is gone.
    Aborted,
    /// A `next` between two data frames; the buffer is gone.
    Next,
}

/// One epoch's session directory, flocked while it lives and removed with
/// what it holds when dropped. §FS-replica.3 item 3
#[derive(Debug)]
pub struct Staging {
    dir: PathBuf,
    _lock: File,
    made: u64,
    progress: Arc<Progress>,
}

impl Staging {
    /// Creates a fresh session directory for `scope`'s epoch `epoch` in
    /// `incoming`, with the replica's directory mode, and takes its flock;
    /// under the work lock, registered before it is made, so a cut that
    /// holds the lock finds it. §FS-replica.3 items 3 and 5
    /// §FS-replica.13 item 1
    pub fn open(
        incoming: &Path,
        scope: &ScopeId,
        epoch: u64,
        progress: &Arc<Progress>,
    ) -> Result<Staging, Error> {
        let dirs = |p: &Path| DirBuilder::new().mode(Modes::REPLICA.dir).create(p);
        let parent = layout::incoming(incoming, scope, epoch);
        match dirs(&parent) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => {
                return Err(Error::io("create incoming", e))
            }
            _ => {}
        }
        if !fs::symlink_metadata(&parent).is_ok_and(|m| m.is_dir()) {
            return Err(Error::new(
                "io_failed",
                "the epoch's incoming is no directory",
            ));
        }
        let dir = parent.join(random_hex(16)?);
        let _work = progress.work();
        progress.stage(&dir);
        let made = dirs(&dir).map_err(|e| Error::io("create session", e));
        let lock = made.and_then(|_| File::open(&dir).map_err(|e| Error::io("open session", e)));
        let lock = lock.and_then(|f| match f.try_lock() {
            Ok(()) => Ok(f),
            Err(_) => Err(Error::new("io_failed", "the session's flock is held")),
        });
        let lock = lock.inspect_err(|_| {
            let _ = fs::remove_dir(&dir);
            progress.unstage(&dir);
        })?;
        Ok(Staging {
            dir,
            _lock: lock,
            made: 0,
            progress: progress.clone(),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Fills a fresh buffer with `size` bytes of `id` from the data frames
    /// on `r`, each in sequence, non-empty and within what is left, through
    /// one fixed buffer, hashing as it writes. A write that fails, a full
    /// device or quota among them, still reads the object to its end, so the
    /// stream stays in step. In a unit's page, `cuts` names its scope: an
    /// `abort` of it, or a `next`, may come between two data frames and
    /// removes the buffer. §FS-replica.6 item 4 §FS-replica.13 item 3
    /// §FS-replica.4 item 4
    pub fn fill(
        &mut self,
        r: &mut impl Read,
        (id, size): (&ObjectId, u64),
        cuts: Option<&ScopeId>,
    ) -> Result<Filled, Failed> {
        let path = self.dir.join(self.made.to_string());
        self.made += 1;
        // Made under the work lock, so a cut that holds it finds every buffer.
        let work = self.progress.work();
        let opened = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW)
            .mode(BUFFER_MODE)
            .open(&path);
        drop(work);
        let (mut file, mut failed) = match opened {
            Ok(f) => (Some(f), None),
            Err(e) => (None, Some(Error::io("create buffer", e).code)),
        };
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; CHUNK];
        let mut left = size;
        while left > 0 {
            let h = match frame::read_header(r) {
                Ok(h) => h,
                Err(frame::Error::End | frame::Error::Truncated) => return Ok(self.gone(&path)),
                Err(frame::Error::Io(_)) => return Err("io_failed"),
                Err(_) => return Err("protocol_violation"),
            };
            if let (Some(scope), Type::Abort | Type::Next) = (cuts, h.kind) {
                let _ = self.gone(&path);
                return cut(r, &h, scope);
            }
            if h.kind != Type::Data || h.len == 0 || h.len > left || h.check(0).is_err() {
                let _ = self.gone(&path);
                return Err("protocol_violation");
            }
            let mut n = h.len;
            while n > 0 {
                let k = usize::try_from(n).unwrap_or(CHUNK).min(CHUNK);
                match r.read_exact(&mut buf[..k]) {
                    Ok(()) => {}
                    Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(self.gone(&path)),
                    Err(_) => return Err("io_failed"),
                }
                hasher.update(&buf[..k]);
                if let (Some(f), None) = (file.as_mut(), failed) {
                    failed = f
                        .write_all(&buf[..k])
                        .err()
                        .map(|e| Error::io("buffer", e).code);
                }
                n -= k as u64;
            }
            left -= h.len;
        }
        drop(file);
        if failed.is_none() {
            // A buffer write a test fills the device or quota at.
            let injected = failpoint_io!("receive.after_buffer");
            failed = injected.err().map(|e| Error::io("buffer", e).code);
        }
        if let Some(code) = failed {
            let _ = self.gone(&path);
            return Ok(Filled::Refused(code));
        }
        if hex(&hasher.finalize()) != id.hex() {
            let _ = self.gone(&path);
            return Ok(Filled::Refused("object_mismatch"));
        }
        Ok(Filled::Buffer(path))
    }

    /// Removes a buffer, and answers the end of input that cut it.
    fn gone(&self, path: &Path) -> Filled {
        let _ = fs::remove_file(path);
        Filled::End
    }

    /// Removes the buffers of a unit or a repair. §FS-replica.14 item 5
    pub fn remove<'a>(&self, buffers: impl IntoIterator<Item = &'a PathBuf>) {
        for p in buffers {
            let _ = fs::remove_file(p);
        }
    }
}

/// What an `abort` or a `next` between two data frames says: an `abort`
/// must name the unit's scope, and a `next` is empty. §FS-replica.4 item 4
fn cut(r: &mut impl Read, h: &Header, scope: &ScopeId) -> Result<Filled, Failed> {
    if h.check(0).is_err() {
        return Err("protocol_violation");
    }
    let Some(v) = payload(r, h)? else {
        return Ok(Filled::End);
    };
    let bad = |_| "protocol_violation";
    match h.kind {
        Type::Abort if abort_scope(&v).map_err(bad)? == *scope => Ok(Filled::Aborted),
        Type::Next => is_empty(&v).map(|_| Filled::Next).map_err(bad),
        _ => Err("protocol_violation"),
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
        self.progress.unstage(&self.dir);
    }
}
