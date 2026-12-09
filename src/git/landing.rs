//! How a merged pull request landed, read in a checkout that has its merge
//! commit: the style and the commits that land it, whatever the base did
//! before the merge. Every call here only reads the source repository.
//! §FS-revisions.7 item 1 §DF-merge-styles §DF-rebase-copies

use std::collections::BTreeSet;
use std::path::Path;

use super::cli;
use super::revision::{is_full_oid, resolve};

/// How a merged pull request landed, and the commits that landed it, newest
/// first. §FS-revisions.7 item 1 §DF-merge-styles
#[derive(Debug, PartialEq, Eq)]
pub struct Landing {
    /// `merge`, `rebase`, `squash`, or `None` when it cannot be told.
    pub style: Option<&'static str>,
    pub commits: Vec<String>,
    /// Why the style is `None` although the checkout held every commit the
    /// landing reads; `None` when something was missing. §DF-rebase-copies
    pub why: Option<String>,
}

fn oids(dir: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let out = cli::text(dir, args)?;
    Ok(out.split_whitespace().map(str::to_string).collect())
}

/// A commit as a rebase sees it: how many parents it has, and what a rebase
/// keeps of it, its author line, any `encoding` header and its message, byte
/// for byte. §DF-rebase-copies
struct Commit {
    parents: usize,
    kept: Vec<u8>,
}

fn read(dir: &Path, oid: &str) -> Result<Commit, String> {
    let raw = cli::run(dir, &["cat-file", "commit", oid])?;
    let cut = raw.windows(2).position(|w| w == b"\n\n");
    let (head, message) = match cut {
        Some(i) => (&raw[..i], &raw[i + 2..]),
        None => (&raw[..], &[][..]),
    };
    let mut c = Commit {
        parents: 0,
        kept: Vec::new(),
    };
    for line in head.split(|b| *b == b'\n') {
        if line.starts_with(b"parent ") {
            c.parents += 1;
        } else if line.starts_with(b"author ") || line.starts_with(b"encoding ") {
            c.kept.extend_from_slice(line);
            c.kept.push(b'\n');
        }
    }
    c.kept.push(b'\n');
    c.kept.extend_from_slice(message);
    Ok(c)
}

/// Whether `copy` keeps what a rebase keeps of `of`, neither a merge.
fn keeps(dir: &Path, of: &str, copy: &str) -> Result<bool, String> {
    let (a, b) = (read(dir, of)?, read(dir, copy)?);
    Ok(a.parents <= 1 && b.parents <= 1 && a.kept == b.kept)
}

/// The `diff-tree` arguments for a change: one commit's against its parent,
/// or from one tree-ish to another.
fn diff_tree<'a>(flags: &[&'a str], change: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["diff-tree", "-r", "--no-renames"];
    args.extend_from_slice(flags);
    if change.len() == 1 {
        args.extend(["--root", "--no-commit-id"]);
    }
    args.extend_from_slice(change);
    args
}

/// The stable patch-id of a change computed without context lines, so an
/// edit the base made beside it does not change it; `None` for no change.
fn change_id(dir: &Path, change: &[&str]) -> Result<Option<String>, String> {
    let diff = cli::run(dir, &diff_tree(&["-p", "-U0", "--binary"], change))?;
    let out = cli::run_input(dir, &["patch-id", "--stable"], &diff)?;
    let out = String::from_utf8_lossy(&out);
    Ok(out.split_whitespace().next().map(str::to_string))
}

/// The paths a change touches.
fn paths(dir: &Path, change: &[&str]) -> Result<BTreeSet<Vec<u8>>, String> {
    let out = cli::run(dir, &diff_tree(&["-z", "--name-only"], change))?;
    let paths = out.split(|b| *b == 0).filter(|p| !p.is_empty());
    Ok(paths.map(<[u8]>::to_vec).collect())
}

/// Whether commit `c` makes `change`, whose result is `result`: one patch-id
/// without context, or `c` touches no path `change` does not and holds
/// `result`'s version of every path `change` touches, as a copy the base
/// already made empty does. §FS-revisions.7 item 1 §DF-rebase-copies
fn makes(dir: &Path, change: &[&str], result: &str, c: &str) -> Result<bool, String> {
    let id = change_id(dir, &[c])?;
    if id.is_some() && id == change_id(dir, change)? {
        return Ok(true);
    }
    let touched = paths(dir, change)?;
    if !paths(dir, &[c])?.is_subset(&touched) {
        return Ok(false);
    }
    Ok(paths(dir, &[result, c])?.is_disjoint(&touched))
}

/// What pairing the pull request's commits `own` with the first-parent
/// commits `landed` ending at the merge commit shows.
enum Pairing {
    /// Each is a copy of its pair.
    Rebase,
    /// The merge commit is no copy of the head, so it may be a squash.
    NoCopy,
    /// The merge commit copies the head, but the rebase it ends cannot be
    /// paired, for the reason given.
    Broken(String),
}

fn pair(dir: &Path, own: &[String], landed: &[String]) -> Result<Pairing, String> {
    for (i, of) in own.iter().enumerate() {
        let copy = landed.get(i).map(String::as_str);
        let kept = match copy {
            Some(c) => keeps(dir, of, c)?,
            None => false,
        };
        let Some(copy) = copy.filter(|_| kept) else {
            if i == 0 {
                return Ok(Pairing::NoCopy);
            }
            let (m, h) = (&landed[0], &own[0]);
            let c = copy.unwrap_or("no commit");
            let why =
                format!("its merge commit {m} copies its head {h}, but {c} is no copy of {of}");
            return Ok(Pairing::Broken(why));
        };
        // A copy that makes another change: a conflict resolved in the
        // rebase. §DF-rebase-copies
        if !makes(dir, &[of], of, copy)? {
            let why = format!("its rebased copy {copy} of {of} makes another change than {of}");
            return Ok(Pairing::Broken(why));
        }
    }
    Ok(Pairing::Rebase)
}

/// Whether the single-parent merge commit `merge` squashes the pull request
/// whose head is `head`: it makes the change from the merge base of its
/// parent and the head to the head. §FS-revisions.7 item 1 §DF-rebase-copies
fn squashes(dir: &Path, merge: &str, parent: &str, head: &str) -> Result<bool, String> {
    let fork = match cli::text(dir, &["merge-base", parent, head]) {
        Ok(f) if is_full_oid(&f) => f,
        _ => return Ok(false),
    };
    makes(dir, &[&fork, head], head, merge)
}

/// The commits of a pull request the repository has besides its head:
/// `git rev-list HEAD ^BASE`, or `^MERGE` without the base, and none without
/// the head or either bound. §FS-revisions.8 item 6 §DF-pr-commits-are-part-of-it
pub fn commits(
    dir: &Path,
    head: Option<&str>,
    base: Option<&str>,
    merge: Option<&str>,
) -> Result<Vec<String>, String> {
    let known = |o: Option<&str>| -> Result<Option<String>, String> {
        match o.filter(|o| is_full_oid(o)) {
            Some(o) => resolve(dir, o),
            None => Ok(None),
        }
    };
    let Some(head) = known(head)? else {
        return Ok(Vec::new());
    };
    match known(base)?.map_or_else(|| known(merge), |b| Ok(Some(b)))? {
        Some(bound) => oids(dir, &["rev-list", &head, &format!("^{bound}"), "--"]),
        None => Ok(Vec::new()),
    }
}

/// The landing of a merged pull request whose merge commit `merge` the
/// repository has: `merge` when it has two parents (it and every commit behind
/// its second parent and not its first land); `rebase` when the pull request's
/// N commits, `head` not `base`, pair in order with the N first-parent commits
/// ending at `merge`, each a copy of its pair (each lands); `squash` when
/// `merge` makes the pull request's whole change (it lands). Without `base` in
/// the repository the pull request's commits are `head` not `merge`. Without
/// `head`, with none of its commits, with a copy that makes another change or
/// with neither a rebase nor a squash, the style is unknown and the merge
/// commit lands. `None` when `merge` is absent. §FS-revisions.7 item 1
/// §DF-merge-styles §DF-landing-without-base §DF-rebase-copies
pub fn landing(
    dir: &Path,
    merge: &str,
    head: Option<&str>,
    base: Option<&str>,
) -> Result<Option<Landing>, String> {
    if resolve(dir, merge)?.as_deref() != Some(merge) {
        return Ok(None);
    }
    let parents = oids(dir, &["rev-list", "--parents", "-n", "1", merge, "--"])?;
    let parents = parents.get(1..).unwrap_or_default();
    if let [first, second] = parents {
        let mut commits = vec![merge.to_string()];
        commits.extend(oids(
            dir,
            &["rev-list", second, &format!("^{first}"), "--"],
        )?);
        let style = Some("merge");
        return Ok(Some(Landing {
            style,
            commits,
            why: None,
        }));
    }
    let known = |o: Option<&str>| -> Result<Option<String>, String> {
        match o.filter(|o| is_full_oid(o)) {
            Some(o) => resolve(dir, o),
            None => Ok(None),
        }
    };
    let only_merge = |style, why| Landing {
        style,
        commits: vec![merge.to_string()],
        why,
    };
    let Some(head) = known(head)? else {
        return Ok(Some(only_merge(None, None)));
    };
    // A forge rebase or squash writes new commits, so the head's commits the
    // merge commit lacks are the base's selection. §DF-landing-without-base
    let base = known(base)?.unwrap_or_else(|| merge.to_string());
    let own = oids(dir, &["rev-list", &head, &format!("^{base}"), "--"])?;
    if own.is_empty() {
        return Ok(Some(only_merge(None, None)));
    }
    let n = own.len().to_string();
    let landed = oids(dir, &["rev-list", "--first-parent", "-n", &n, merge, "--"])?;
    match pair(dir, &own, &landed)? {
        Pairing::Rebase => {
            return Ok(Some(Landing {
                style: Some("rebase"),
                commits: landed,
                why: None,
            }))
        }
        Pairing::Broken(why) => return Ok(Some(only_merge(None, Some(why)))),
        Pairing::NoCopy => {}
    }
    if let [parent] = parents {
        if squashes(dir, merge, parent, &head)? {
            return Ok(Some(only_merge(Some("squash"), None)));
        }
    }
    // Never a squash by elimination: a misread squash hides a gap.
    // §DF-rebase-copies
    let why =
        format!("its merge commit {merge} is neither a rebase nor a squash of its {n} commits");
    Ok(Some(only_merge(None, Some(why))))
}
