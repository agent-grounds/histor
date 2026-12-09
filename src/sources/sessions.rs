//! Accounting-named session blobs: phase 1 holds whole, authorized sessions,
//! each its transcript and the directory beside it, that an enrolled root's
//! accounting names, and nothing else.
//! §FS-sources.3 §FS-privacy.2 §AR-sources §DF-whole-session

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::capture::{coverage, evidence, relation, Body, File, Hold, Part};
use super::locate::{self, Located};
use super::rhei::{self, Root, Session};
use super::scope::Declarations;
use super::served;
use super::subagents;
use crate::model::ids::ObjectId;
use crate::model::trees::Mode;
use crate::store::Error;

/// A session the scope names, with the index of the root whose record names it.
pub struct Named {
    pub root: usize,
    pub session: Session,
}

/// Every session the accounting of these roots names, once each, from the
/// first naming record that carries its transcript path, else the first:
/// roots in the order given, records in byte order. §FS-sources.3
/// §DF-session-named-once
pub fn named(roots: &[Root]) -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    for (i, r) in roots.iter().enumerate() {
        for s in rhei::accounting_sessions(&r.path) {
            let kept = out.iter_mut().find(|k| {
                roots[k.root].origin == r.origin
                    && k.session.harness == s.harness
                    && k.session.native_id == s.native_id
            });
            match kept {
                None => out.push(Named {
                    root: i,
                    session: s,
                }),
                Some(k) if k.session.store_path.is_none() && s.store_path.is_some() => {
                    *k = Named {
                        root: i,
                        session: s,
                    };
                }
                Some(_) => {}
            }
        }
    }
    out
}

/// Why a transcript that names a secrets file is not taken.
pub const SECRET: &str = "its transcript is a secrets file";

/// Whether the transcript at `path` is a secrets file by its whole name, as
/// named or as its symlinks resolve: histor never takes one, whatever path
/// leads to it. §FS-privacy.3 §DF-secret-transcript-is-not-taken
pub(super) fn is_secret(path: &Path) -> bool {
    let named = path.file_name().map(|n| n.to_os_string());
    let resolved = fs::canonicalize(path)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_os_string()));
    [named, resolved]
        .iter()
        .flatten()
        .any(|n| rhei::is_secret(n.as_bytes()))
}

/// Why a transcript that is not a regular file is not taken.
pub const SPECIAL: &str = "its transcript is not a regular file";

/// Whether the transcript at `path`, as its symlinks resolve, stands but is
/// not a regular file (a directory, a FIFO, a socket, a device): histor never
/// opens one, so a FIFO cannot block it and `/dev/null` is not held as an
/// empty transcript. A path that does not stand is left to `readable`.
/// §FS-sources.3 §DF-special-transcript-is-not-opened
pub(super) fn is_special(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| !m.is_file())
}

/// The transcript's name in the record: under the harness, the second path
/// component restore places it by. §FS-keep.9 item 3 §FS-restore.2
fn record_name(s: &Session, path: &Path) -> Vec<u8> {
    let mut name = format!("{}/", s.harness).into_bytes();
    name.extend(
        path.file_name()
            .map_or(&b"transcript"[..], |n| n.as_bytes()),
    );
    name
}

/// What stands beside a transcript, at the path named by its file name
/// without its extension.
enum Beside {
    /// The session's directory, with that name.
    Dir(PathBuf, OsString),
    /// A symlink or special file, never followed. §DF-whole-session
    Special(OsString),
    Nothing,
}

/// The session's directory beside its transcript, when one stands there as
/// a directory; a link or special file there is not followed.
/// §FS-sources.3 §DF-whole-session
fn session_dir(path: &Path) -> Beside {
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

/// Why a file or directory of a session's tree that cannot be read is held
/// nowhere. §DF-unreadable-session-file-is-a-gap
pub const UNREADABLE: &str = "unreadable";

/// What a walk of a session's tree held and could not read.
#[derive(Default)]
struct Tally {
    held: usize,
    unread: Vec<Vec<u8>>,
}

impl Tally {
    fn unreadable(&mut self, p: &mut Part, rel: &[u8]) {
        p.omitted.push((rel.to_vec(), UNREADABLE.into()));
        self.unread.push(rel.to_vec());
    }

    /// The gap reason of the files it could not read, if any.
    /// §DF-unreadable-session-file-is-a-gap
    fn reason(&mut self) -> Option<String> {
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
fn walk(dir: &Path, rel: &[u8], p: &mut Part, t: &mut Tally) -> Result<(), Error> {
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
fn unread(path: &Path, e: &std::io::Error) -> Error {
    Error::new(
        "bytes_missing",
        format!("its transcript {} cannot be read: {e}", path.display()),
    )
}

/// Only readability is checked here: the bytes are read once, under the
/// lock, as they are staged. §FS-append.1 step 4
fn readable(path: &Path) -> Result<(), Error> {
    fs::File::open(path).map(drop).map_err(|e| unread(path, &e))
}

/// The part holding one named session whole, its transcript and the
/// directory beside it, or why it cannot be held: `None` when nothing locates
/// it (an unheld item under `--all`, §FS-keep.7 item 4), an `unheld` part with
/// a `secret` omission when the transcript is a secrets file, with a
/// `special-file` omission when it is not a regular file, `Err` when the
/// located bytes are missing.
/// §FS-sources.3 §DF-secret-transcript-is-not-taken §DF-whole-session
/// §DF-special-transcript-is-not-opened
pub fn part(d: &Declarations, root: &Root, s: &Session) -> Result<Option<Part>, Error> {
    hold(d, &root.origin, Some(root), s)
}

/// The part holding a session of `origin` no root's accounting names, kept
/// for the work a keep names: as [`part`], `part-of` nothing but that work,
/// its item `unrecorded`. §FS-sources.3 §DF-unrecorded-session-is-kept-for-its-work
pub fn unrecorded(d: &Declarations, origin: &str, s: &Session) -> Result<Option<Part>, Error> {
    let mut p = hold(d, origin, None, s)?;
    for p in p.iter_mut() {
        p.details.insert("unrecorded".into(), json!(true));
    }
    Ok(p)
}

fn hold(
    d: &Declarations,
    origin: &str,
    root: Option<&Root>,
    s: &Session,
) -> Result<Option<Part>, Error> {
    let path = match locate::choose(d, root.map(|r| r.path.as_path()), s) {
        Located::At(path) => path,
        Located::Nowhere => return Ok(None),
        // What it found holds none of the session. §DF-transcript-names-its-session
        Located::Not(reason, paths) => {
            let mut p = unheld_of(origin, root, s, &reason);
            let paths = paths.iter().map(|p| json!(p.to_string_lossy())).collect();
            p.details.insert("paths".into(), Value::Array(paths));
            return Ok(Some(p));
        }
    };
    let path = &path;
    let refused = if is_secret(path) {
        Some((SECRET, "secret"))
    } else if is_special(path) {
        Some((SPECIAL, "special-file"))
    } else {
        None
    };
    if let Some((detail, reason)) = refused {
        let mut p = unheld_of(origin, root, s, detail);
        p.omitted.push((record_name(s, path), reason.into()));
        return Ok(Some(p));
    }
    let target = s.selector(origin);
    readable(path)?;
    let mut p = Part::new(target.clone(), Hold::Held);
    p.files.push(File {
        path: record_name(s, path),
        kind: "transcript",
        mode: Mode::File,
        body: Body::Path(path.clone()),
    });
    let mut t = Tally::default();
    let at = |name: &OsString| [format!("{}/", s.harness).as_bytes(), name.as_bytes()].concat();
    let dir = match session_dir(path) {
        Beside::Dir(dir, name) => {
            walk(&dir, &at(&name), &mut p, &mut t)?;
            Some(at(&name))
        }
        Beside::Special(name) => {
            p.omitted.push((at(&name), "special-file".into()));
            Some(at(&name))
        }
        Beside::Nothing => None,
    };
    // Its transcripts, whose served models staging reads. §FS-sources.8 item 1
    if s.harness == served::HARNESS {
        let subagents = dir.as_ref().map(|d| [&d[..], b"/subagents/"].concat());
        p.scanned = served::scanned(&p.files, subagents.as_deref());
    }
    p.inventory = json!({"harness": s.harness, "native_id": s.native_id});
    p.details.insert("kind".into(), json!("session"));
    p.details.insert("harness".into(), json!(s.harness));
    p.details.insert("native_id".into(), json!(s.native_id));
    p.details
        .insert("path".into(), json!(path.to_string_lossy()));
    // A file beside it it cannot read is a gap, and so is a subagent its
    // directory shows that it does not hold, which its inventory names so a
    // capture graded before is not repeated. §DF-subagent-is-part-of-its-session
    let unheld = dir.map_or_else(Vec::new, |d| subagents::unheld(&p, &s.harness, &d));
    if !unheld.is_empty() {
        p.inventory["unheld_subagents"] = json!(unheld);
    }
    let gaps: Vec<String> = t.reason().into_iter().chain(unheld).collect();
    let state = if gaps.is_empty() { "present" } else { "gap" };
    p.coverage.push(coverage(
        &target,
        "accounting-transcripts",
        state,
        &gaps.join("; "),
    ));
    root.inspect(|root| part_of(&mut p, root, s));
    Ok(Some(p))
}

/// The `bytes_missing` finding details of a session part's files it cannot
/// read, one per path. §FS-keep.7 item 4 §DF-unreadable-session-file-is-a-gap
pub fn unreadable(p: &Part) -> Vec<String> {
    let session = p.target.starts_with("session:");
    let unread = p.omitted.iter().filter(|(_, r)| session && r == UNREADABLE);
    let name = |o: &Vec<u8>| String::from_utf8_lossy(o).into_owned();
    unread
        .map(|(o, _)| format!("{}: {} cannot be read", p.target, name(o)))
        .collect()
}

/// What a session's accounting cannot locate: an `unheld` part, `part-of`
/// its root, with an `accounting-transcripts` gap. §FS-keep.7 item 4
pub fn unheld(root: &Root, s: &Session, detail: &str) -> Part {
    unheld_of(&root.origin, Some(root), s, detail)
}

fn unheld_of(origin: &str, root: Option<&Root>, s: &Session, detail: &str) -> Part {
    let target = s.selector(origin);
    let mut p = Part::new(target.clone(), Hold::Unheld);
    p.inventory = json!({"harness": s.harness, "native_id": s.native_id, "unheld": detail});
    p.details.insert("kind".into(), json!("session"));
    p.details.insert("harness".into(), json!(s.harness));
    p.details.insert("native_id".into(), json!(s.native_id));
    p.details.insert("unheld".into(), json!(detail));
    p.coverage
        .push(coverage(&target, "accounting-transcripts", "gap", detail));
    root.inspect(|root| part_of(&mut p, root, s));
    p
}

/// The session is `part-of` the root whose accounting names it, and of the
/// run that accounting names. §DF-runs-from-accounting
fn part_of(p: &mut Part, root: &Root, s: &Session) {
    p.relations.push(part_of_root(root, s));
    if let Some(run) = &s.run {
        let to = root.run_selector(run);
        p.relations
            .push(relation(&p.target, "part-of", &to, "recorded", invoked(s)));
    }
}

/// The session `s` is `part-of` `root`, whose record `s` names it in.
/// §FS-sources.3 §DF-session-part-of-every-naming-root
pub fn part_of_root(root: &Root, s: &Session) -> Value {
    let from = s.selector(&root.origin);
    relation(&from, "part-of", &root.selector(), "recorded", invoked(s))
}

/// The evidence of the invocation record that names `s`.
fn invoked(s: &Session) -> Value {
    evidence(
        ObjectId::from_hex(&s.invocation_sha).as_ref(),
        Some(&s.invocation),
    )
}
