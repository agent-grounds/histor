//! The disposal boundary: who owns it, its contained rhei roots, its
//! authorized uncommitted files with path, mode and bytes, the tracked files
//! it deleted, the rebuildable caches left out as omissions, and its HEAD with
//! the commits only HEAD or a local branch keeps. Nothing here deletes.
//! §FS-workspace.2 §AR-sources

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::capture::File;
use super::rhei::{self, is_secret, read_file, Root};
use super::scope::Declarations;
use crate::git;
use crate::store::Error;

/// Cache directory names: a path git ignores under one of them is omitted,
/// never held. §FS-workspace.2 item 1 §DF-git-decides-authored
pub const CACHES: [&[u8]; 13] = [
    b"target",
    b"node_modules",
    b"__pycache__",
    b".venv",
    b"venv",
    b".cache",
    b".pytest_cache",
    b".mypy_cache",
    b".gradle",
    b"build",
    b"dist",
    b".next",
    b".tox",
];

/// What a disposal holds.
#[derive(Clone, Debug, Default)]
pub struct Boundary {
    pub dir: PathBuf,
    /// The enrolled repository owning the boundary, if a git worktree.
    pub repository: Option<String>,
    pub roots: Vec<Root>,
    /// Uncommitted files, relative to `dir`.
    pub files: Vec<File>,
    pub omitted: Vec<(Vec<u8>, String)>,
    /// Listed files whose bytes could not be read, relative to `dir`, each
    /// lost alone. §FS-workspace.3
    pub missing: Vec<(Vec<u8>, Error)>,
    /// The worktree's object format, empty outside git.
    pub format: String,
    /// HEAD's oid, the base the uncommitted files apply to; `None` outside
    /// git or on an unborn branch. §FS-workspace.2 item 3
    pub head: Option<String>,
    /// HEAD and local-branch tips no remote-tracking ref and no custodian
    /// reaches: held as produced revisions. §FS-workspace.2 item 3
    pub tips: Vec<String>,
    /// The names each of `tips` was read under, in the same order: `HEAD`
    /// and the refs whose commit it is. §FS-workspace.2 item 3 §DF-dispose-observes-refs
    pub tip_refs: Vec<Vec<String>>,
    /// The names `head` was read under when no tip is `head`, because a
    /// remote-tracking or custodian ref keeps it; empty otherwise.
    /// §FS-workspace.2 item 3 §DF-dispose-names-unheld-head
    pub head_refs: Vec<String>,
    /// Paths of `head`, relative to `dir`, the worktree no longer has as a
    /// file, sorted. §FS-workspace.2 item 1 §DF-dispose-records-deletions
    pub deleted: Vec<Vec<u8>>,
    /// Where `dir` sits in `head`'s tree, as `git rev-parse --show-prefix`
    /// prints it; `None` outside git. §FS-workspace.2 item 3 §DF-dispose-records-prefix
    pub prefix: Option<Vec<u8>>,
}

/// Where a boundary sits in its worktree: the top level, the pathspec that
/// limits git to the boundary, and the prefix to strip from git's paths.
struct Place {
    top: PathBuf,
    spec: OsString,
    prefix: Vec<u8>,
}

/// The boundary's path below the top level goes to git literally, its own
/// bytes, so no name, one starting with `:`, holding a glob character or not
/// UTF-8, makes git list other files or none. §FS-workspace.2 item 1
fn place(dir: &Path) -> Result<Place, Error> {
    let top = git::revision::toplevel(dir).map_err(|d| Error::new("io_failed", d))?;
    let rel_dir = dir
        .strip_prefix(&top)
        .unwrap_or(Path::new(""))
        .to_path_buf();
    let (spec, prefix) = if rel_dir.as_os_str().is_empty() {
        (OsString::from("."), Vec::new())
    } else {
        let mut p = rel_dir.as_os_str().as_bytes().to_vec();
        let spec = [b":(literal)".as_slice(), &p].concat();
        p.push(b'/');
        (OsString::from_vec(spec), p)
    };
    Ok(Place { top, spec, prefix })
}

impl Place {
    /// `git -C top args... -- <the boundary>`.
    fn git(&self, args: &[&str]) -> Result<Vec<u8>, Error> {
        let mut all: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
        all.extend([OsStr::new("--"), &self.spec]);
        git::cli::run_os(&self.top, &all).map_err(|d| Error::new("io_failed", d))
    }

    fn rel(&self, path: &[u8]) -> Vec<u8> {
        path.strip_prefix(self.prefix.as_slice())
            .unwrap_or(path)
            .to_vec()
    }

    /// `lstat` of `path`, relative to the top level, as git reads it, never
    /// through a symbolic link: a path beneath a link, or beneath a file, is
    /// not found however the link resolves, so a tracked file whose directory
    /// became a link is deleted and never held through it.
    /// §FS-workspace.2 item 1 §DF-dispose-records-deletions
    fn lstat(&self, path: &[u8]) -> std::io::Result<fs::Metadata> {
        let mut dir = self.top.clone();
        let mut parts: Vec<&[u8]> = path.split(|c| *c == b'/').collect();
        parts.pop();
        for part in parts {
            dir.push(OsStr::from_bytes(part));
            if fs::symlink_metadata(&dir).is_ok_and(|m| !m.is_dir()) {
                return Err(std::io::ErrorKind::NotFound.into());
            }
        }
        fs::symlink_metadata(self.top.join(OsStr::from_bytes(path)))
    }
}

fn unknown(detail: String) -> Error {
    Error::new("ownership_unknown", detail)
}

/// A nested repository is unknown ownership, untracked, ignored or outside
/// git: its commits are not the worktree's. Neither its declaration nor
/// `--allow-loss` changes that, so the detail names the way out: dispose it on
/// its own, which only its declaration lets a scope own (§FS-scope-file.5
/// item 1), or push its commits, then remove it.
/// §FS-workspace.2 item 2 §DF-dispose-refuses-nested-repositories
fn nested(dir: &Path) -> Error {
    let dir = dir.display();
    unknown(format!(
        "{dir} is a nested repository, which a disposal around it never holds \
         or loses, declared or not, --allow-loss or not: dispose it on its own \
         once a scope's [repositories.*] paths declare it \
         (histor keep --dispose {dir}), or push its commits, then remove it"
    ))
}

/// A submodule's repository goes with its worktree's removal; the way out is
/// git's. §FS-workspace.2 item 2 §DF-dispose-refuses-nested-repositories
fn submodule(what: String, way: &str) -> Error {
    unknown(format!(
        "{what}, which a disposal of its worktree never holds or loses, \
         --allow-loss or not: {way}"
    ))
}

/// Whether `rel` lies in (or, for a directory, is) a cache directory. A
/// file's own name never makes it a cache.
fn is_cache(rel: &[u8], is_dir: bool) -> bool {
    let mut parts: Vec<&[u8]> = rel.split(|b| *b == b'/').collect();
    if !is_dir {
        parts.pop();
    }
    parts.iter().any(|c| CACHES.contains(c))
}

/// The enrolled repository whose common git directory `dir` shares.
pub fn owning_repository(decl: &Declarations, dir: &Path) -> Option<String> {
    let common = git::revision::common_dir(dir).ok()?;
    decl.repositories
        .iter()
        .find(|r| {
            r.paths
                .iter()
                .any(|p| git::revision::common_dir(Path::new(p)).ok().as_ref() == Some(&common))
        })
        .map(|r| r.id.clone())
}

/// A scope owns a boundary its repositories or plan roots declare.
/// §FS-scope-file.5
pub fn owns(decl: &Declarations, dir: &Path) -> bool {
    owning_repository(decl, dir).is_some() || under_plan_root(decl, dir)
}

/// The outermost rhei roots in the boundary that `decl` does not enroll and
/// other scopes do, each with the scopes `others` names for it; a root
/// inside one `decl` enrolls follows that root.
/// §FS-workspace.2 item 2 §DF-dispose-refuses-mixed-ownership
pub fn foreign_roots(
    decl: &Declarations,
    dir: &Path,
    others: &dyn Fn(&Path) -> Vec<String>,
) -> Vec<(PathBuf, Vec<String>)> {
    let mut found = Vec::new();
    let within = |p: &Path| under_plan_root(decl, p) || !others(p).is_empty();
    rhei::find_roots(dir, &within, &mut found);
    found
        .into_iter()
        .filter(|p| !under_plan_root(decl, p))
        .map(|p| {
            let by = others(&p);
            (p, by)
        })
        .collect()
}

fn under_plan_root(decl: &Declarations, dir: &Path) -> bool {
    decl.origins
        .iter()
        .flat_map(|o| o.plan_roots.iter())
        .any(|p| rhei::expand(p).iter().any(|r| dir.starts_with(r)))
}

fn push_file(b: &mut Boundary, path: &Path, rel: Vec<u8>) -> Result<(), Error> {
    match read_file(path, rel.clone()) {
        Ok(f) => b.files.push(f),
        Err(e) if e.code == "disk_full" => return Err(e),
        Err(e) => b.missing.push((rel, e)),
    }
    Ok(())
}

fn in_root(b: &Boundary, path: &Path) -> bool {
    b.roots.iter().any(|r| path.starts_with(&r.path))
}

/// A directory's entries in byte order, or why they cannot be listed.
fn listing(path: &Path) -> std::io::Result<Vec<fs::DirEntry>> {
    let mut v = fs::read_dir(path)?.collect::<std::io::Result<Vec<_>>>()?;
    v.sort_by(|x, y| x.file_name().as_bytes().cmp(y.file_name().as_bytes()));
    Ok(v)
}

/// A directory whose entries cannot be listed is lost as its own path: its
/// files cannot be named, and an empty `directory` entry would answer held
/// for them. The boundary's own directory cannot be lost: the call fails.
/// §FS-workspace.3 §DF-unlisted-directory-is-lost
fn lose_dir(b: &mut Boundary, path: &Path, rel: Vec<u8>, e: std::io::Error) -> Result<(), Error> {
    let err = Error::io(&path.display().to_string(), e);
    if rel.is_empty() {
        return Err(err);
    }
    b.missing.push((rel, err));
    Ok(())
}

/// Whether `rel` lies under a directory already lost. §DF-unlisted-directory-is-lost
fn under_lost(b: &Boundary, rel: &[u8]) -> bool {
    b.missing
        .iter()
        .any(|(p, _)| rel.len() > p.len() && rel.starts_with(p) && rel[p.len()] == b'/')
}

/// Walks files under `path` (relative `rel` to the boundary), skipping
/// contained roots and leaving secrets out. Caches are left out only where
/// `cacheable`: git ignores the path, or there is no git to ask; a tracked or
/// untracked, not ignored path is authored. §DF-git-decides-authored A
/// `.git` outside a cache, a directory or a submodule's or worktree's pointer
/// file, refuses as a nested repository. §DF-dispose-refuses-nested-repositories
fn walk(b: &mut Boundary, path: &Path, rel: Vec<u8>, cacheable: bool) -> Result<(), Error> {
    if in_root(b, path) {
        return Ok(());
    }
    let name = rel.rsplit(|c| *c == b'/').next().unwrap_or(&rel).to_vec();
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let gone = format!("{} vanished", path.display());
            b.missing.push((rel, Error::new("bytes_missing", gone)));
            return Ok(());
        }
        Err(e) => {
            b.missing
                .push((rel, Error::io(&path.display().to_string(), e)));
            return Ok(());
        }
    };
    if name == b".git" && !(cacheable && is_cache(&rel, m.is_dir())) {
        return Err(nested(path.parent().unwrap_or(path)));
    }
    if m.is_dir() {
        if cacheable && is_cache(&rel, true) {
            b.omitted.push((rel, "rebuildable-cache".into()));
            return Ok(());
        }
        let entries = match listing(path) {
            Ok(v) => v,
            Err(e) => return lose_dir(b, path, rel, e),
        };
        if entries.is_empty() && !rel.is_empty() {
            b.files.push(File::directory(rel.clone())); // §DF-git-modes
        }
        for e in entries {
            let mut r = rel.clone();
            if !r.is_empty() {
                r.push(b'/');
            }
            r.extend_from_slice(e.file_name().as_bytes());
            walk(b, &e.path(), r, cacheable)?;
        }
        return Ok(());
    }
    if cacheable && is_cache(&rel, false) {
        b.omitted.push((rel, "rebuildable-cache".into()));
    } else if is_secret(&name) {
        b.omitted.push((rel, "secret".into()));
    } else if m.is_file() || m.file_type().is_symlink() {
        push_file(b, path, rel)?;
    } else {
        b.omitted.push((rel, "special-file".into()));
    }
    Ok(())
}

/// The uncommitted files of a git boundary: untracked, modified and ignored
/// paths under `dir`, from `git status`, never an invented oid. Only an
/// ignored (`!!`) path can be a cache; a deleted path still on disk (a
/// conflict, or one untracked again) is held, an absent one is recorded by
/// [`deleted`]. A nested repository git lists as an untracked directory
/// refuses, unless a contained root holds it: that root's capture omits its
/// `.git` (§FS-workspace.2 item 2). Returns the ignored paths, which
/// [`empty_dirs`] leaves alone, and every path listed, which [`flagged`]
/// leaves alone.
fn uncommitted(b: &mut Boundary, at: &Place) -> Result<Listed, Error> {
    let (mut ignored, mut listed) = (HashSet::new(), HashSet::new());
    let raw = at.git(&[
        "status",
        "--porcelain=v1",
        "-z",
        "--no-renames",
        "--untracked-files=all",
        "--ignored=matching",
    ])?;
    for entry in raw.split(|c| *c == 0).filter(|e| e.len() > 3) {
        let (xy, path) = (&entry[..2], &entry[3..]);
        let dir_entry = path.ends_with(b"/");
        let path = path.strip_suffix(b"/").unwrap_or(path);
        let rel = at.rel(path);
        let abs = at.top.join(std::ffi::OsStr::from_bytes(path));
        if xy.contains(&b'D') && at.lstat(path).is_err() {
            continue;
        }
        if xy == b"??" && dir_entry && !in_root(b, &abs) {
            return Err(nested(&abs));
        }
        walk(b, &abs, rel, xy == b"!!")?;
        if xy == b"!!" {
            ignored.insert(abs.clone());
        }
        listed.insert(abs);
    }
    Ok((ignored, listed))
}

/// Paths `git status` listed: (the ignored ones, all of them).
type Listed = (HashSet<PathBuf>, HashSet<PathBuf>);

/// The tracked files `git status` never reads: a skip-worktree or
/// assume-unchanged bit tells git a file is unchanged, so each flagged index
/// entry status did not list (whose index matches HEAD) is compared here, mode
/// and bytes on disk against the index blob. A file that differs, or a
/// directory where it stood, is walked and held; an assume-unchanged file gone
/// from disk is a deletion; a skip-worktree file absent from disk lies outside
/// a sparse checkout, no deletion. §FS-workspace.2 item 1
/// §DF-dispose-reads-flagged-files
fn flagged(b: &mut Boundary, at: &Place, listed: &HashSet<PathBuf>) -> Result<(), Error> {
    let io = |d: String| Error::new("io_failed", d);
    let raw = at.git(&["ls-files", "-z", "-v", "-s"])?;
    let mut same: Vec<(PathBuf, Vec<u8>, bool, String)> = Vec::new();
    for entry in raw.split(|c| *c == 0) {
        // `<tag> <mode> <oid> <stage>\t<path>`; a lowercase tag is
        // assume-unchanged, `S` or `s` skip-worktree.
        let Some(tab) = entry.iter().position(|c| *c == b'\t') else {
            continue;
        };
        let (fields, path) = (&entry[..tab], &entry[tab + 1..]);
        let fields: Vec<&[u8]> = fields.split(|c| *c == b' ').collect();
        let [tag, mode, oid, b"0"] = fields[..] else {
            continue;
        };
        let skip = tag.eq_ignore_ascii_case(b"s");
        if !(skip || tag.iter().all(u8::is_ascii_lowercase)) || mode == b"160000" {
            continue;
        }
        let abs = at.top.join(std::ffi::OsStr::from_bytes(path));
        let rel = at.rel(path);
        if listed.contains(&abs) || in_root(b, &abs) {
            continue;
        }
        let m = match at.lstat(path) {
            Ok(m) => m,
            Err(e)
                if matches!(e.kind(), std::io::ErrorKind::NotFound)
                    || e.raw_os_error() == Some(libc::ENOTDIR) =>
            {
                if !skip && !under_lost(b, &rel) {
                    b.deleted.push(rel);
                }
                continue;
            }
            Err(e) => {
                b.missing
                    .push((rel, Error::io(&abs.display().to_string(), e)));
                continue;
            }
        };
        let link = m.file_type().is_symlink();
        let disk: &[u8] = if link {
            b"120000"
        } else if m.permissions().mode() & 0o111 != 0 {
            b"100755"
        } else {
            b"100644"
        };
        if m.is_dir() || ((m.is_file() || link) && disk != mode) {
            walk(b, &abs, rel, false)?;
        } else if m.is_file() || link {
            same.push((abs, rel, link, String::from_utf8_lossy(oid).into_owned()));
        }
        // A special file here is omitted by [`special_files`].
    }
    if same.is_empty() {
        return Ok(());
    }
    let input: Vec<u8> = same
        .iter()
        .flat_map(|s| format!("{}\n", s.3).into_bytes())
        .collect();
    let out = git::cli::run_input(&at.top, &["cat-file", "--batch"], &input).map_err(io)?;
    let mut rest = out.as_slice();
    for (abs, rel, link, _) in same {
        let blob = next_blob(&mut rest);
        let now = if link {
            fs::read_link(&abs).map(|t| t.into_os_string().into_vec())
        } else {
            fs::read(&abs)
        };
        if blob.is_none() || now.ok().as_deref() != blob {
            walk(b, &abs, rel, false)?;
        }
    }
    Ok(())
}

/// The next object of `git cat-file --batch` output, `None` for a missing one.
fn next_blob<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let nl = rest.iter().position(|c| *c == b'\n')?;
    let header = std::str::from_utf8(&rest[..nl]).ok()?.to_string();
    *rest = &rest[nl + 1..];
    let size: usize = header.rsplit(' ').next()?.parse().ok()?;
    if header.ends_with(" missing") || rest.len() < size {
        return None;
    }
    let (blob, tail) = rest.split_at(size);
    *rest = tail.strip_prefix(b"\n").unwrap_or(tail);
    Some(blob)
}

/// The empty directories of a git boundary, which `git status` hides: each
/// untracked directory `git ls-files --others --directory` names is searched
/// for directories holding nothing, held as `directory` entries. An ignored
/// path is left to [`uncommitted`], a contained root to its own capture.
/// §FS-workspace.2 item 1 §DF-git-modes
fn empty_dirs(b: &mut Boundary, at: &Place, ignored: &HashSet<PathBuf>) -> Result<(), Error> {
    let args = [
        "ls-files",
        "-z",
        "--others",
        "--directory",
        "--exclude-standard",
    ];
    let raw = at.git(&args)?;
    for path in raw.split(|c| *c == 0) {
        let Some(path) = path.strip_suffix(b"/") else {
            continue;
        };
        let abs = at.top.join(std::ffi::OsStr::from_bytes(path));
        empties(b, &abs, at.rel(path), ignored)?;
    }
    Ok(())
}

fn empties(
    b: &mut Boundary,
    path: &Path,
    rel: Vec<u8>,
    ignored: &HashSet<PathBuf>,
) -> Result<(), Error> {
    if in_root(b, path)
        || ignored.contains(path)
        || !fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
    {
        return Ok(());
    }
    if path.file_name().is_some_and(|n| n == ".git") {
        return Err(nested(path.parent().unwrap_or(path)));
    }
    // An unlisted directory is lost by [`special_files`], which reads every
    // directory. §DF-unlisted-directory-is-lost
    let Ok(entries) = listing(path) else {
        return Ok(());
    };
    if entries.is_empty() && !rel.is_empty() {
        b.files.push(File::directory(rel)); // §DF-git-modes
        return Ok(());
    }
    for e in entries {
        let mut r = rel.clone();
        if !r.is_empty() {
            r.push(b'/');
        }
        r.extend_from_slice(e.file_name().as_bytes());
        empties(b, &e.path(), r, ignored)?;
    }
    Ok(())
}

/// The special files of a git boundary, which git never lists: every
/// directory under `path` is read, outside contained roots and the ignored
/// paths [`uncommitted`] walked, and each FIFO, socket or device met is a
/// `special-file` omission. A directory it cannot list is lost, which git,
/// warning only, never reports. A `.git` other than the worktree's own at
/// `top` refuses as a nested repository, one git lists not at all.
/// §FS-objects.3 §FS-workspace.2 items 1 and 2
/// §DF-dispose-omits-special-files §DF-unlisted-directory-is-lost
/// §DF-dispose-refuses-nested-repositories
fn special_files(
    b: &mut Boundary,
    path: &Path,
    rel: &[u8],
    ignored: &HashSet<PathBuf>,
    top: &Path,
) -> Result<(), Error> {
    let entries = match listing(path) {
        Ok(v) => v,
        Err(e) => return lose_dir(b, path, rel.to_vec(), e),
    };
    for e in entries {
        let (p, name) = (e.path(), e.file_name());
        if in_root(b, &p) || ignored.contains(&p) {
            continue;
        }
        if name == ".git" {
            // In a tracked directory git lists a nested repository's files
            // as the worktree's, never the repository. §FS-workspace.2 item 2
            if path != top {
                return Err(nested(path));
            }
            continue;
        }
        let mut r = rel.to_vec();
        if !r.is_empty() {
            r.push(b'/');
        }
        r.extend_from_slice(name.as_bytes());
        match e.file_type() {
            Ok(t) if t.is_dir() => special_files(b, &p, &r, ignored, top)?,
            Ok(t) if t.is_file() || t.is_symlink() => {}
            _ => b.omitted.push((r, "special-file".into())),
        }
    }
    Ok(())
}

/// Refuses a submodule checked out under the boundary, which `git status`
/// lists only when it changed, and a linked worktree whose git directory holds
/// `modules/`: their repositories go with the removal, which `git worktree
/// remove` refuses unless forced. §FS-workspace.2 item 2 §DF-dispose-refuses-nested-repositories
fn submodules(b: &Boundary, at: &Place) -> Result<(), Error> {
    let io = |d: String| Error::new("io_failed", d);
    let raw = at.git(&["ls-files", "-s", "-z"])?;
    for entry in raw.split(|c| *c == 0).filter(|e| e.starts_with(b"160000 ")) {
        let Some(tab) = entry.iter().position(|c| *c == b'\t') else {
            continue;
        };
        let abs = at.top.join(std::ffi::OsStr::from_bytes(&entry[tab + 1..]));
        if fs::symlink_metadata(abs.join(".git")).is_ok() {
            let what = format!("{} is a submodule", abs.display());
            let way =
                "push its commits, then deinitialize it and remove its repository from modules/";
            return Err(submodule(what, way));
        }
    }
    if b.dir != at.top {
        return Ok(());
    }
    let args = ["rev-parse", "--path-format=absolute", "--git-dir"];
    let dir = PathBuf::from(git::cli::text(&at.top, &args).map_err(io)?);
    let linked =
        fs::canonicalize(&dir).ok() != Some(git::revision::common_dir(&at.top).map_err(io)?);
    if linked && dir.join("modules").is_dir() {
        let what = format!(
            "{} holds submodule repositories",
            dir.join("modules").display()
        );
        return Err(submodule(what, "push their commits, then remove them"));
    }
    Ok(())
}

/// The paths of HEAD under the boundary the worktree no longer has as a
/// file, staged or not: what `git diff --diff-filter=D HEAD` lists, absent
/// from disk, now a directory or beneath a link ([`Place::lstat`]). A path
/// HEAD lacks is no deletion, nor is one that cannot be looked at: under a
/// lost directory it is that loss, elsewhere it is lost itself.
/// §FS-workspace.2 item 1 §DF-dispose-records-deletions
/// §DF-unlisted-directory-is-lost
fn deleted(b: &mut Boundary, at: &Place) -> Result<(), Error> {
    if b.head.is_none() {
        return Ok(());
    }
    let args = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--diff-filter=D",
        "HEAD",
    ];
    let raw = at.git(&args)?;
    for path in raw.split(|c| *c == 0).filter(|p| !p.is_empty()) {
        let abs = at.top.join(std::ffi::OsStr::from_bytes(path));
        let rel = at.rel(path);
        match at.lstat(path) {
            Ok(m) if !m.is_dir() => {}
            _ if under_lost(b, &rel) => {}
            Err(e)
                if !matches!(e.kind(), std::io::ErrorKind::NotFound)
                    && e.raw_os_error() != Some(libc::ENOTDIR) =>
            {
                b.missing
                    .push((rel, Error::io(&abs.display().to_string(), e)));
            }
            _ => b.deleted.push(rel),
        }
    }
    b.deleted.sort();
    b.deleted.dedup();
    Ok(())
}

/// The worktree's HEAD and the tips only HEAD or a local branch keeps: on
/// no remote-tracking ref and not reached by a custodian ref of `id`; for a
/// main checkout, also every commit only its git directory keeps.
/// §FS-workspace.2 item 3 §DF-dispose-holds-head §DF-dispose-holds-own-repository
fn head(decl: &Declarations, b: &mut Boundary, id: &str) -> Result<(), Error> {
    let io = |d: String| Error::new("io_failed", d);
    b.format = git::cli::object_format(&b.dir).map_err(io)?;
    b.head = git::revision::resolve(&b.dir, "HEAD").map_err(io)?;
    let custodians: Vec<git::bundle::Custodian> = decl
        .custodians
        .iter()
        .filter(|c| c.repository == id)
        .map(|c| (c.name.clone(), c.locator.clone(), c.refs.clone()))
        .collect();
    let kept: Vec<String> = git::bundle::tips(&b.dir, &custodians)
        .map_err(io)?
        .into_iter()
        .map(|t| t.oid)
        .collect();
    b.tips = git::revision::unkept_tips(&b.dir, b.head.as_deref(), &kept).map_err(io)?;
    // A main checkout's removal deletes the repository, and with it every
    // commit only its git directory reaches. §DF-dispose-holds-own-repository
    if git::revision::common_dir(&b.dir)
        .map_err(io)?
        .starts_with(&b.dir)
    {
        let held: Vec<String> = kept.into_iter().chain(b.tips.iter().cloned()).collect();
        b.tips
            .extend(git::revision::repository_tips(&b.dir, &held).map_err(io)?);
        b.tips.sort();
        b.tips.dedup();
    }
    b.tip_refs = git::revision::ref_names(&b.dir, b.head.as_deref(), &b.tips).map_err(io)?;
    // A head a remote keeps is named, not held. §DF-dispose-names-unheld-head
    if let Some(h) = b.head.clone().filter(|h| !b.tips.contains(h)) {
        let names = git::revision::ref_names(&b.dir, Some(&h), std::slice::from_ref(&h));
        b.head_refs = names.map_err(io)?.pop().unwrap_or_default();
    }
    Ok(())
}

/// Inventories a disposal boundary. Unknown ownership refuses before a byte
/// is read. §FS-workspace.2
pub fn inventory(decl: &Declarations, dir: &Path) -> Result<Boundary, Error> {
    let dir = fs::canonicalize(dir)
        .map_err(|e| Error::new("bytes_missing", format!("{}: {e}", dir.display())))?;
    let repository = owning_repository(decl, &dir);
    if repository.is_none() && !under_plan_root(decl, &dir) {
        return Err(unknown(format!(
            "no declaration of scope {} owns {}",
            decl.name,
            dir.display()
        )));
    }
    let mut found = Vec::new();
    rhei::find_roots(&dir, &|p| under_plan_root(decl, p), &mut found);
    let mut b = Boundary {
        dir: dir.clone(),
        repository,
        ..Boundary::default()
    };
    for path in found {
        let root = rhei::at_path(decl, &path).ok_or_else(|| {
            unknown(format!(
                "{} is a rhei root no origin enrolls",
                path.display()
            ))
        })?;
        b.roots.push(root);
    }
    if let Some(id) = b.repository.clone() {
        let at = place(&b.dir)?;
        b.prefix = Some(at.prefix.clone());
        submodules(&b, &at)?;
        let (ignored, listed) = uncommitted(&mut b, &at)?;
        flagged(&mut b, &at, &listed)?;
        empty_dirs(&mut b, &at, &ignored)?;
        special_files(&mut b, &dir, &[], &ignored, &at.top)?;
        head(decl, &mut b, &id)?;
        deleted(&mut b, &at)?;
    } else {
        walk(&mut b, &dir.clone(), Vec::new(), true)?;
    }
    b.files.sort_by(|x, y| x.path.cmp(&y.path));
    b.files.dedup_by(|x, y| x.path == y.path);
    b.omitted.sort();
    b.omitted.dedup();
    b.missing.sort_by(|x, y| x.0.cmp(&y.0));
    b.missing.dedup_by(|x, y| x.0 == y.0);
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_are_recognized_by_a_directory_component() {
        assert!(is_cache(b"target", true) && is_cache(b"a/node_modules/x", false));
        assert!(!is_cache(b"src/main.rs", false) && !is_cache(b"scripts/build", false));
    }
}
