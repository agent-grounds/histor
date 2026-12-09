//! Where a session's transcript is, and whether what stands there is its
//! transcript at all: a file that holds no bytes, or whose bytes never name
//! the session's native id, holds none of the session, and among several
//! files that name it the session's own is chosen by their bytes and the
//! start record of the invocation that ran it, or none is. No line is
//! decoded: the bytes are searched for the id. §FS-sources.3
//! §DF-sessions-located-by-id §DF-transcript-names-its-session
//! §DF-transcript-chosen-by-its-start-record

use std::fs;
use std::io::{ErrorKind, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::rhei::{self, Session};
use super::scope::Declarations;
use super::{sessions, started};
use crate::model::ids::hex;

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
    read_content(fs::File::open(path)?, id)
}

/// Whether bytes read from `r` hold the session of native id `id`: they are
/// not empty and name it, as a transcript must to be held. A read that
/// fails holds none. §DF-held-transcript-is-judged
pub fn holds(r: impl Read, id: &[u8]) -> bool {
    matches!(read_content(r, id), Ok(Content::Names))
}

fn read_content(mut f: impl Read, id: &[u8]) -> std::io::Result<Content> {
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

/// Why several files name the session with bytes that differ, and neither
/// their bytes nor its start record decide which is its transcript.
pub const AMBIGUOUS: &str =
    "its transcript is ambiguous: files with different bytes name its session id \
     and its start record decides none of them";

/// The variable a harness reads its store's directory from, which a start
/// record's `env` wrapper sets. §DF-transcript-chosen-by-its-start-record
fn store_variable(harness: &str) -> Option<&'static str> {
    match harness {
        "claude-code" => Some("CLAUDE_CONFIG_DIR"),
        "codex" => Some("CODEX_HOME"),
        _ => None,
    }
}

/// The project directory name Claude Code keeps a session of `cwd` under:
/// each byte that is not an ASCII letter or digit becomes `-`.
fn slug(cwd: &str) -> String {
    let dash = |b: u8| {
        if b.is_ascii_alphanumeric() {
            b as char
        } else {
            '-'
        }
    };
    cwd.bytes().map(dash).collect()
}

/// A candidate that names the session, with its size and digest.
struct Copy {
    path: PathBuf,
    size: u64,
    sha: String,
}

/// The SHA-256 of the first `len` bytes of the file at `path`, or of all of
/// it, with the count it read, in one pass.
fn digest(path: &Path, len: u64) -> Option<(u64, String)> {
    let mut h = Sha256::new();
    let n = std::io::copy(&mut fs::File::open(path).ok()?.take(len), &mut h).ok()?;
    Some((n, hex(&h.finalize())))
}

fn copy(path: &Path) -> Option<Copy> {
    let (size, sha) = digest(path, u64::MAX)?;
    let path = path.to_path_buf();
    Some(Copy { path, size, sha })
}

/// The one transcript `copies` are, if they are one: all the same bytes, or
/// each a prefix of the longest, which holds every byte any of them holds,
/// as a harness that moves a session to another store copies its transcript
/// and goes on writing it there. The first longest in candidate order is it.
/// §DF-transcript-chosen-by-its-start-record
fn one(copies: &[&Copy]) -> Option<PathBuf> {
    let longest = *copies.iter().rev().max_by_key(|c| c.size)?;
    let within = |c: &Copy| {
        c.sha == longest.sha
            || (c.size < longest.size
                && digest(&longest.path, c.size).is_some_and(|(_, sha)| sha == c.sha))
    };
    let all = copies.iter().all(|c| within(c));
    all.then(|| longest.path.clone())
}

/// What the start record of the session's naming invocation says of where
/// its harness keeps the transcript: under the store its `env` wrapper set,
/// as an absolute path, and for Claude Code in the project directory of the
/// directory it started in, named from that directory as recorded and as
/// resolved. §DF-transcript-chosen-by-its-start-record
/// §DF-transcript-inside-its-start-record
struct Kept {
    store: Option<PathBuf>,
    projects: Vec<String>,
}

fn real(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn kept(root: Option<&Path>, s: &Session) -> Option<Kept> {
    let start = started::of(root?, &s.invocation)?;
    let store = store_variable(&s.harness).and_then(|v| start.env(v));
    let store = store
        .filter(|d| d.starts_with('/'))
        .map(|d| real(Path::new(d)));
    let mut projects = Vec::new();
    if let Some(cwd) = start.cwd.as_deref().filter(|_| s.harness == "claude-code") {
        projects.push(slug(cwd));
        let resolved = slug(&real(Path::new(cwd)).to_string_lossy());
        if resolved != projects[0] {
            projects.push(resolved);
        }
    }
    Some(Kept { store, projects })
}

impl Kept {
    fn in_store(&self, p: &Path) -> bool {
        self.store.as_ref().is_none_or(|d| real(p).starts_with(d))
    }

    fn is_project(&self, dir: Option<&std::ffi::OsStr>) -> bool {
        dir.is_some_and(|n| self.projects.iter().any(|p| n.as_bytes() == p.as_bytes()))
    }

    /// Whether a diverged copy is the one the start record names: under its
    /// store and in its project directory, where it names them.
    fn chooses(&self, p: &Path) -> bool {
        let dir = p.parent().and_then(Path::file_name);
        self.in_store(p) && (self.projects.is_empty() || self.is_project(dir))
    }

    /// Whether the start record rules a transcript out: under another store
    /// than the one it names, when `store` asks that, or in a Claude Code
    /// project directory, under a `projects` directory, other than its own.
    /// A file outside that layout is not ruled out by the project.
    /// §DF-transcript-inside-its-start-record
    fn rules_out(&self, p: &Path, store: bool) -> bool {
        let dir = p.parent();
        let layout = dir
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_some_and(|n| n == "projects");
        let elsewhere =
            layout && !self.projects.is_empty() && !self.is_project(dir.and_then(Path::file_name));
        (store && !self.in_store(p)) || elsewhere
    }
}

/// Why the one transcript found lies where its start record says its
/// harness did not keep it. §DF-transcript-inside-its-start-record
pub const OUTSIDE: &str =
    "its transcript is outside the store or project directory its start record names";

/// The transcript `path`, unless its start record rules it out; `store`
/// asks the store too, which the longest of prefix copies is not asked: a
/// harness that moved the session went on writing it under another store.
fn inside(kept: Option<&Kept>, path: PathBuf, store: bool) -> Located {
    match kept.is_some_and(|k| k.rules_out(&path, store)) {
        true => Located::Not(OUTSIDE.into(), vec![path]),
        false => Located::At(path),
    }
}

/// The session's transcript among its candidates. Only a candidate whose
/// bytes name the session's native id can be it: with none, what was found
/// holds none of the session. Candidates of the same bytes, or each a prefix
/// of the longest, are one transcript. Copies that differ otherwise are
/// narrowed to those the session's start record allows, and are ambiguous
/// unless those are one transcript. The one transcript, a lone candidate or
/// the longest of prefix copies, is none of the session's when its start
/// record rules it out. A secrets file, one that is not a regular file and
/// one that cannot be read are left to the session part to refuse, as
/// before, when no other candidate names the session.
/// §FS-sources.3 §DF-transcript-names-its-session
/// §DF-transcript-chosen-by-its-start-record §DF-transcript-inside-its-start-record
pub fn choose(d: &Declarations, root: Option<&Path>, s: &Session) -> Located {
    let all = candidates(d, s);
    if all.is_empty() {
        return Located::Nowhere;
    }
    let id = s.native_id.as_bytes();
    let read: Vec<(&PathBuf, std::io::Result<Content>)> = all
        .iter()
        .filter(|p| openable(p))
        .map(|p| (p, content(p, id)))
        .collect();
    let naming: Vec<&PathBuf> = read
        .iter()
        .filter(|(_, c)| matches!(c, Ok(Content::Names)))
        .map(|(p, _)| *p)
        .collect();
    if naming.is_empty() {
        // Nothing it could read names the session: one it may not or cannot
        // read is refused by name. §DF-transcript-names-its-session
        let unread = read.iter().find(|(_, c)| c.is_err()).map(|(p, _)| *p);
        if let Some(p) = all.iter().find(|p| !openable(p)).or(unread) {
            return Located::At(p.clone());
        }
        let empty = read.iter().all(|(_, c)| matches!(c, Ok(Content::Empty)));
        let why = if empty { EMPTY } else { FOREIGN };
        return Located::Not(why.into(), all);
    }
    let kept = kept(root, s);
    if let [only] = naming[..] {
        return inside(kept.as_ref(), only.clone(), true);
    }
    let copies: Vec<Copy> = naming.iter().filter_map(|p| copy(p)).collect();
    if let Some(p) = one(&copies.iter().collect::<Vec<_>>()) {
        return inside(kept.as_ref(), p, false);
    }
    let chooses = |c: &&Copy| kept.as_ref().is_none_or(|k| k.chooses(&c.path));
    let allowed: Vec<&Copy> = copies.iter().filter(chooses).collect();
    match one(&allowed) {
        Some(p) => Located::At(p),
        None => Located::Not(AMBIGUOUS.into(), naming.into_iter().cloned().collect()),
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
