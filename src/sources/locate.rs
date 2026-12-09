//! Where a session's transcript is, and whether what stands there is its
//! transcript at all: a file that holds no bytes, or whose bytes never name
//! the session's native id, holds none of the session. No line is decoded:
//! the bytes are searched for the id. §FS-sources.3 §DF-sessions-located-by-id
//! §DF-transcript-names-its-session

use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use super::rhei::{self, Session};
use super::scope::Declarations;
use super::sessions;

/// Why a located transcript that holds no bytes is not the session's.
pub const EMPTY: &str = "its transcript is empty";

/// Why a located transcript whose bytes never name the session's native id
/// is not the session's.
pub const FOREIGN: &str = "its transcript never names its session id";

/// What locating a session's transcript found.
pub enum Located {
    /// The transcript to hold, or to refuse by its name or kind.
    At(PathBuf),
    /// Nothing: no path is named and no locator finds one.
    Nowhere,
    /// Files that cannot be the session's transcript, with the reason.
    Not(String, Vec<PathBuf>),
}

/// The paths the session's transcript may be at: the absolute path its
/// accounting names, else each regular file a locator of its harness finds
/// by its native id, in locator order, then byte order. A native id that
/// could escape a pattern or widen it finds none.
/// §FS-sources.3 §FS-scope-file.3 item 4 §DF-sessions-located-by-id
pub fn candidates(d: &Declarations, s: &Session) -> Vec<PathBuf> {
    if let Some(path) = &s.store_path {
        return vec![path.clone()];
    }
    let id = &s.native_id;
    if id.is_empty() || id.starts_with('.') || id.contains(['/', '*', '?', '{', '}']) {
        return Vec::new();
    }
    d.locators(&s.harness)
        .iter()
        .flat_map(|l| rhei::expand_files(&l.replace("{id}", id)))
        .collect()
}

/// The first candidate, the path a refusal names. §FS-keep.5
pub fn first(d: &Declarations, s: &Session) -> Option<PathBuf> {
    candidates(d, s).into_iter().next()
}

/// What a file's bytes are to a session, read once in chunks, a match
/// across a chunk boundary included.
#[derive(Debug, PartialEq, Eq)]
enum Content {
    Empty,
    Names,
    Foreign,
}

fn content(path: &Path, id: &[u8]) -> std::io::Result<Content> {
    let mut f = fs::File::open(path)?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut carry: Vec<u8> = Vec::new();
    let mut any = false;
    loop {
        let n = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        any = true;
        carry.extend_from_slice(&buf[..n]);
        if !id.is_empty() && carry.windows(id.len()).any(|w| w == id) {
            return Ok(Content::Names);
        }
        let keep = id.len().saturating_sub(1).min(carry.len());
        carry.drain(..carry.len() - keep);
    }
    Ok(if any {
        Content::Foreign
    } else {
        Content::Empty
    })
}

/// Whether histor may open the file at all: never a secrets file or one that
/// is not a regular file, which the session part refuses by its omission.
/// §DF-secret-transcript-is-not-taken §DF-special-transcript-is-not-opened
fn openable(path: &Path) -> bool {
    !sessions::is_secret(path) && !sessions::is_special(path)
}

/// The session's transcript: the first candidate, unless its bytes are empty
/// or never name the session's native id, when it is none of the session's.
/// A secrets file, a file that is not a regular one and one that cannot be
/// read are returned unread, for the session part to refuse as before.
/// §FS-sources.3 §DF-transcript-names-its-session
pub fn choose(d: &Declarations, s: &Session) -> Located {
    let Some(path) = first(d, s) else {
        return Located::Nowhere;
    };
    if !openable(&path) {
        return Located::At(path);
    }
    match content(&path, s.native_id.as_bytes()) {
        Ok(Content::Names) | Err(_) => Located::At(path),
        Ok(Content::Empty) => Located::Not(EMPTY.into(), vec![path]),
        Ok(Content::Foreign) => Located::Not(FOREIGN.into(), vec![path]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_found_across_a_chunk_boundary_and_nowhere_else() {
        let dir = std::env::temp_dir().join(format!("histor-locate-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.jsonl");
        let id = b"0f1e2d3c-aaaa";
        let mut bytes = vec![b'x'; 64 * 1024 - 4];
        bytes.extend_from_slice(id);
        fs::write(&p, &bytes).unwrap();
        assert_eq!(content(&p, id).unwrap(), Content::Names);
        fs::write(&p, b"{\"sessionId\":\"other\"}\n").unwrap();
        assert_eq!(content(&p, id).unwrap(), Content::Foreign);
        fs::write(&p, b"").unwrap();
        assert_eq!(content(&p, id).unwrap(), Content::Empty);
        fs::remove_dir_all(&dir).unwrap();
    }
}
