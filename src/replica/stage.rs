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
use super::frame::{self, Type};
use super::layout;
use super::limits::Progress;
use super::receive::Failed;
use crate::model::ids::{hex, ObjectId, ScopeId};
use crate::store::vault::Modes;
use crate::store::{random_hex, Error};

/// The one buffer an object's data streams through. §FS-replica.3 item 3
const CHUNK: usize = 64 * 1024;

/// A buffer's mode. §FS-replica.3 item 3
const BUFFER_MODE: u32 = 0o600;

/// Whether receive may start with this entry: `incoming` and `tree` on
/// two devices, unless a test build's entry allows one. Either one that
/// cannot be read refuses. §FS-replica.3 item 3
pub fn separate(entry: &Receiver) -> Result<(), &'static str> {
    let dev = |p: &Path| fs::metadata(p).map(|m| m.dev());
    match (dev(&entry.tree), dev(&entry.incoming)) {
        (Ok(_), Ok(_)) if entry.allow_same_device => Ok(()),
        (Ok(t), Ok(i)) if t != i => Ok(()),
        (Ok(_), Ok(_)) => Err("incoming and tree are on one device"),
        _ => Err("tree or incoming cannot be read"),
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
    /// `incoming`, with the replica's directory mode, and takes its flock.
    /// §FS-replica.3 items 3 and 5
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
        dirs(&dir).map_err(|e| Error::io("create session", e))?;
        let lock = File::open(&dir).map_err(|e| Error::io("open session", e));
        let lock = lock.and_then(|f| match f.try_lock() {
            Ok(()) => Ok(f),
            Err(_) => Err(Error::new("io_failed", "the session's flock is held")),
        });
        let lock = lock.inspect_err(|_| drop(fs::remove_dir(&dir)))?;
        progress.stage(&dir);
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
    /// stream stays in step. §FS-replica.6 item 4 §FS-replica.13 item 3
    pub fn fill(&mut self, r: &mut impl Read, id: &ObjectId, size: u64) -> Result<Filled, Failed> {
        let path = self.dir.join(self.made.to_string());
        self.made += 1;
        let opened = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW)
            .mode(BUFFER_MODE)
            .open(&path);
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

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
        self.progress.unstage(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::store::objects;
    use crate::store::testing::TempDir;

    fn data(bytes: &[u8], frames: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for c in bytes.chunks(bytes.len().div_ceil(frames).max(1)) {
            frame::write(&mut out, Type::Data, c).unwrap();
        }
        out
    }

    /// §FS-replica.3 item 3: a fresh, flocked session directory of mode
    /// 0750 and buffers of mode 0600, whatever the umask, removed with it.
    #[test]
    fn a_buffer_is_fresh_hashed_and_private() {
        let t = TempDir::new("stage");
        let id = crate::replica::receive_tests::id('a');
        let progress = Progress::new();
        let mut s = Staging::open(&t.0, &id, 1, &progress).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o777;
        assert_eq!(mode(s.dir()), 0o750);
        assert!(
            File::open(s.dir()).unwrap().try_lock().is_err(),
            "its flock is held"
        );
        let bytes = vec![7u8; 3 * CHUNK + 5];
        let oid = objects::hash(&bytes);
        let input = data(&bytes, 3);
        let got = s.fill(&mut &input[..], &oid, bytes.len() as u64).unwrap();
        let Filled::Buffer(p) = got else {
            panic!("{got:?}")
        };
        assert_eq!((fs::read(&p).unwrap(), mode(&p)), (bytes.clone(), 0o600));
        let other = objects::hash(b"other");
        let input = data(&bytes, 2);
        let got = s.fill(&mut &input[..], &other, bytes.len() as u64);
        assert_eq!(got, Ok(Filled::Refused("object_mismatch")));
        let cut = &input[..input.len() - 1];
        assert_eq!(
            s.fill(&mut &cut[..], &oid, bytes.len() as u64),
            Ok(Filled::End)
        );
        assert_eq!(
            fs::read_dir(s.dir()).unwrap().count(),
            1,
            "only the good buffer"
        );
        let dir = s.dir().to_path_buf();
        drop(s);
        assert!(!dir.exists());
    }

    /// §FS-replica.6 item 5: no receive code decodes zstd or reads a held
    /// object: nothing in `src/replica/` names a decoder or the store's
    /// object reader. The needles are split so this file does not hold them.
    #[test]
    fn no_replica_code_decodes_an_object() {
        let needles = [
            concat!("zstd::", "stream::decode"),
            concat!("zstd::", "decode_all"),
            concat!("Decoder", "::new"),
            concat!("objects::", "open"),
        ];
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/replica");
        for e in fs::read_dir(&dir).unwrap().flatten() {
            let text = fs::read_to_string(e.path()).unwrap();
            for n in needles {
                assert!(!text.contains(n), "{} names {n}", e.path().display());
            }
        }
    }

    /// §FS-replica.4 item 4: data frames that are empty, overrun the size
    /// or are of another type are a violation, and no buffer stays.
    #[test]
    fn data_frames_must_fill_the_size_exactly() {
        let t = TempDir::new("stage-frames");
        let progress = Progress::new();
        let mut s =
            Staging::open(&t.0, &crate::replica::receive_tests::id('a'), 1, &progress).unwrap();
        let oid = objects::hash(b"abc");
        let mut empty = Vec::new();
        frame::write(&mut empty, Type::Data, b"").unwrap();
        let mut gone = Vec::new();
        frame::write(&mut gone, Type::Gone, b"{}\n").unwrap();
        for input in [data(b"abcd", 1), empty, gone] {
            assert_eq!(s.fill(&mut &input[..], &oid, 3), Err("protocol_violation"));
        }
        assert_eq!(fs::read_dir(s.dir()).unwrap().count(), 0);
        fs::set_permissions(s.dir(), fs::Permissions::from_mode(0o500)).unwrap();
        let input = data(b"abc", 1);
        if File::create(s.dir().join("probe")).is_err() {
            assert_eq!(
                s.fill(&mut &input[..], &oid, 3),
                Ok(Filled::Refused("io_failed"))
            );
        }
        fs::set_permissions(s.dir(), fs::Permissions::from_mode(0o750)).unwrap();
    }
}
