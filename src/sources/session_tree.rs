//! The folder beside a Claude Code or other harness transcript: what stands
//! there, and the walk that holds its tree as the session's own files.
//! §FS-sources.3 §DF-whole-session §DF-unreadable-session-file-is-a-gap

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::capture::{Body, File, Part};
use super::rhei;
use super::sessions::UNREADABLE;
use crate::model::trees::Mode;
use crate::store::Error;

/// What stands beside a transcript, at the path named by its file name
/// without its extension.
pub(super) enum Beside {
    /// The session's directory, with that name.
    Dir(PathBuf, OsString),
    /// A symlink or special file, never followed. §DF-whole-session
    Special(OsString),
    Nothing,
}

/// The session's directory beside its transcript, when one stands there as
/// a directory; a link or special file there is not followed.
/// §FS-sources.3 §DF-whole-session
pub(super) fn session_dir(path: &Path) -> Beside {
    // Without an extension, the stem is the transcript itself.
    let (Some(_), Some(stem)) = (path.extension(), path.file_stem()) else {
        return Beside::Nothing;
    };
    let dir = path.with_file_name(stem);
    match fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() => Beside::Dir(dir, stem.to_os_string()),
        Ok(m) if !m.is_file() => Beside::Special(stem.to_os_string()),
        _ => Beside::Nothing,
    }
}

/// What a walk of a session's tree held and could not read.
#[derive(Default)]
pub(super) struct Tally {
    pub(super) held: usize,
    pub(super) unread: Vec<Vec<u8>>,
}

impl Tally {
    fn unreadable(&mut self, p: &mut Part, rel: &[u8]) {
        p.omitted.push((rel.to_vec(), UNREADABLE.into()));
        self.unread.push(rel.to_vec());
    }

    /// The gap reason of the files it could not read, if any.
    /// §DF-unreadable-session-file-is-a-gap
    pub(super) fn reason(&mut self) -> Option<String> {
        let n = self.unread.len();
        self.unread.sort();
        let names: Vec<_> = self
            .unread
            .iter()
            .map(|r| String::from_utf8_lossy(r))
            .collect();
        let (all, names) = (n + self.held, names.join(", "));
        (n > 0).then(|| format!("{n} of {all} files beside its transcript cannot be read: {names}"))
    }
}

/// Holds every regular file of a session directory's tree as a transcript
/// entry under `rel`, in byte order; a secrets file is a `secret` omission,
/// anything else neither a file nor a directory a `special-file` omission,
/// never followed. A file that cannot be read, or a directory that cannot be
/// listed, is an `unreadable` omission; one gone since it was listed refuses.
/// §FS-sources.3 §FS-privacy.3 §DF-whole-session
/// §DF-unreadable-session-file-is-a-gap
pub(super) fn walk(dir: &Path, rel: &[u8], p: &mut Part, t: &mut Tally) -> Result<(), Error> {
    let list = match fs::read_dir(dir) {
        Ok(list) => list,
        Err(e) if e.kind() == ErrorKind::NotFound => return Err(unread(dir, &e)),
        Err(_) => {
            t.unreadable(p, rel);
            return Ok(());
        }
    };
    let mut entries: Vec<fs::DirEntry> = list.flatten().collect();
    entries.sort_by(|a, b| a.file_name().as_bytes().cmp(b.file_name().as_bytes()));
    for e in entries {
        let mut r = rel.to_vec();
        r.push(b'/');
        r.extend_from_slice(e.file_name().as_bytes());
        let ft = e.file_type().map_err(|e| Error::io("file type", e))?;
        if rhei::is_secret(e.file_name().as_bytes()) {
            p.omitted.push((r, "secret".into()));
        } else if ft.is_dir() {
            walk(&e.path(), &r, p, t)?;
        } else if ft.is_file() {
            match fs::File::open(e.path()) {
                Err(err) if err.kind() == ErrorKind::NotFound => {
                    return Err(unread(&e.path(), &err))
                }
                Err(_) => t.unreadable(p, &r),
                Ok(_) => {
                    t.held += 1;
                    p.files.push(File {
                        path: r,
                        kind: "transcript",
                        mode: Mode::File,
                        body: Body::Path(e.path()),
                    });
                }
            }
        } else {
            p.omitted.push((r, "special-file".into()));
        }
    }
    Ok(())
}

/// The `bytes_missing` of a session file that cannot be read.
pub(super) fn unread(path: &Path, e: &std::io::Error) -> Error {
    Error::new(
        "bytes_missing",
        format!("its transcript {} cannot be read: {e}", path.display()),
    )
}

/// Only readability is checked here: the bytes are read once, under the
/// lock, as they are staged. §FS-append.1 step 4
pub(super) fn readable(path: &Path) -> Result<(), Error> {
    fs::File::open(path).map(drop).map_err(|e| unread(path, &e))
}
