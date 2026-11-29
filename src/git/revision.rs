//! Revision capture for `keep` and `hook pre-push`: canonical top-levels,
//! full oids, the presence of an object closure, and git's ref-update
//! tuples. Every call here only reads the source repository.
//! §FS-revisions §FS-hook.2 §AR-git

use std::path::{Path, PathBuf};

use super::cli;

/// The canonical top-level of the checkout holding `dir`. §FS-begin.1 item 1
pub fn toplevel(dir: &Path) -> Result<PathBuf, String> {
    let top = cli::text(dir, &["rev-parse", "--show-toplevel"])?;
    if top.is_empty() {
        return Err(format!("{} has no git top-level", dir.display()));
    }
    std::fs::canonicalize(&top).map_err(|e| format!("{top}: {e}"))
}

/// The canonical common git directory: equal for every worktree of one
/// repository, which is how an enrolled path is recognized.
pub fn common_dir(dir: &Path) -> Result<PathBuf, String> {
    let d = cli::text(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    std::fs::canonicalize(&d).map_err(|e| format!("{d}: {e}"))
}

/// Resolves a revision or local ref to the full oid of the object it names,
/// which must peel to a commit, or `None` when the repository does not have
/// one. An annotated tag stays the tag, never peeled. A spec starting with
/// `-` is never passed to git as an option. §FS-revisions.4 item 4
pub fn resolve(dir: &Path, spec: &str) -> Result<Option<String>, String> {
    if spec.is_empty() || spec.starts_with('-') {
        return Err(format!("{spec:?} is not a revision"));
    }
    let verify = |s: &str| match cli::text(dir, &["rev-parse", "--verify", "--quiet", s]) {
        Ok(oid) if !oid.is_empty() => Some(oid),
        _ => None,
    };
    Ok(verify(&format!("{spec}^{{commit}}")).and_then(|_| verify(spec)))
}

/// Whether the repository has the object `oid`, whatever its type.
/// §FS-hook.2 item 3
pub fn has(dir: &Path, oid: &str) -> bool {
    !oid.starts_with('-') && cli::run(dir, &["cat-file", "-e", oid]).is_ok()
}

/// Whether `oid` is a commit rather than a tag object.
pub fn is_commit(dir: &Path, oid: &str) -> bool {
    cli::text(dir, &["cat-file", "-t", oid]).is_ok_and(|t| t == "commit")
}

/// Whether a pre-push tuple moving a ref from `old` to `new` is a
/// fast-forward: `old` is a commit and an ancestor of `new`, so it stays on
/// the ref. A tag object or an object missing locally is never one.
/// §FS-hook.2 item 1
pub fn is_fast_forward(dir: &Path, old: &str, new: &str) -> bool {
    is_commit(dir, old) && cli::run(dir, &["merge-base", "--is-ancestor", old, new]).is_ok()
}

/// The tips among `head` and the local branches that no remote-tracking ref
/// and none of the `kept` oids reaches, in byte order: the commits only HEAD
/// or a local branch keeps. §FS-workspace.2 item 3 §DF-dispose-holds-head
pub fn unkept_tips(dir: &Path, head: Option<&str>, kept: &[String]) -> Result<Vec<String>, String> {
    let heads = cli::text(
        dir,
        &["for-each-ref", "--format=%(objectname)", "refs/heads/"],
    )?;
    let mut tips: Vec<String> = heads.lines().map(str::to_string).collect();
    tips.extend(head.map(str::to_string));
    tips.sort();
    tips.dedup();
    let mut out = Vec::new();
    for t in tips {
        let mut args = vec![
            "rev-list",
            "--max-count=1",
            t.as_str(),
            "--not",
            "--remotes",
        ];
        args.extend(kept.iter().map(String::as_str));
        if !cli::text(dir, &args)?.is_empty() {
            out.push(t);
        }
    }
    Ok(out)
}

/// The commits a repository's git directory alone keeps beyond `kept`: what
/// git's own reachability counts, every ref, each worktree's HEAD and every
/// reflog entry, that neither a remote-tracking ref nor a commit of `kept`
/// reaches, as the fewest of those named commits that reach the rest.
/// §FS-workspace.2 item 3 §DF-dispose-holds-own-repository
pub fn repository_tips(dir: &Path, kept: &[String]) -> Result<Vec<String>, String> {
    let named = cli::text(dir, &["rev-list", "--no-walk", "--all", "--reflog"])?;
    let mut args = vec!["rev-list", "--all", "--reflog", "--not", "--remotes"];
    args.extend(kept.iter().map(String::as_str));
    let unkept = cli::text(dir, &args)?;
    let unkept: std::collections::HashSet<&str> = unkept.lines().collect();
    let mut left: Vec<&str> = named.lines().filter(|c| unkept.contains(c)).collect();
    left.sort_unstable();
    left.dedup();
    if left.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec!["merge-base", "--independent"];
    args.extend(left);
    let mut out: Vec<String> = cli::text(dir, &args)?.lines().map(str::to_string).collect();
    out.sort();
    Ok(out)
}

/// The names each of `tips` was read under, sorted and without duplicates:
/// `HEAD` for `head` and every ref whose commit it is, an annotated tag
/// peeled to its commit. §FS-workspace.2 item 3 §DF-dispose-observes-refs
pub fn ref_names(
    dir: &Path,
    head: Option<&str>,
    tips: &[String],
) -> Result<Vec<Vec<String>>, String> {
    let refs = cli::text(
        dir,
        &[
            "for-each-ref",
            "--format=%(objectname) %(*objectname) %(refname)",
        ],
    )?;
    let named: Vec<(&str, &str)> = refs
        .lines()
        .filter_map(|l| {
            let (oid, rest) = l.split_once(' ')?;
            let (peeled, name) = rest.split_once(' ')?;
            Some((if peeled.is_empty() { oid } else { peeled }, name))
        })
        .collect();
    Ok(tips
        .iter()
        .map(|t| {
            let mut names: Vec<String> = named
                .iter()
                .filter(|(oid, _)| oid == t)
                .map(|(_, n)| (*n).to_string())
                .chain((head == Some(t.as_str())).then(|| "HEAD".to_string()))
                .collect();
            names.sort();
            names.dedup();
            names
        })
        .collect())
}

/// The full ref name `spec` resolves through, as `git rev-parse
/// --symbolic-full-name` prints it: `refs/heads/release/1` for `release/1`,
/// the checked-out branch for `HEAD`; none for an oid or an expression.
/// §FS-revisions.7 item 2
pub fn full_ref(dir: &Path, spec: &str) -> Option<String> {
    if spec.is_empty() || spec.starts_with('-') {
        return None;
    }
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--symbolic-full-name",
        spec,
    ];
    cli::text(dir, &args)
        .ok()
        .filter(|r| r.starts_with("refs/"))
}

/// Whether every object reachable from `oid`, down to `base` when given, is
/// present locally. Missing objects refuse before any rewrite.
/// §FS-revisions.3 item 4
pub fn has_closure(dir: &Path, oid: &str, base: Option<&str>) -> bool {
    let not = base.map(|b| format!("^{b}"));
    let mut args = vec!["rev-list", "--objects", "--quiet", oid];
    if let Some(n) = &not {
        args.push(n);
    }
    cli::run(dir, &args).is_ok()
}

/// The values of the commit's `key` trailers, in message order, as
/// `git log -1 --format=%(trailers:key=KEY,valueonly)` prints them.
/// §FS-revisions.8 item 4
pub fn trailers(dir: &Path, oid: &str, key: &str) -> Result<Vec<String>, String> {
    let format = format!("--format=%(trailers:key={key},valueonly)");
    let out = cli::text(
        dir,
        &["log", "-1", "--no-show-signature", &format, oid, "--"],
    )?;
    Ok(out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect())
}

/// The commits `git log --all` reaches, from every ref and worktree `HEAD`,
/// with a `key` trailer value that `wanted` accepts, sorted. A commit whose message has no line starting with `key` is never
/// parsed. §FS-keep.7 item 1
pub fn carrying(
    dir: &Path,
    key: &str,
    wanted: impl Fn(&str) -> bool,
) -> Result<Vec<String>, String> {
    let format = format!("--format=%H%x00%(trailers:key={key},valueonly,separator=%x00)");
    let grep = format!("--grep=^{key}");
    let args = [
        "log",
        "--all",
        "--no-show-signature",
        "--regexp-ignore-case",
        &grep,
        &format,
        "--",
    ];
    let mut out: Vec<String> = cli::text(dir, &args)?
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\0');
            let oid = f.next()?;
            f.any(|v| wanted(v.trim())).then(|| oid.to_string())
        })
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// The commits a bundle of `oid` cut at `not` carries, each with its `key`
/// trailers' values as [`trailers`] reads them, in `git log` order.
/// §FS-revisions.4 item 5 §FS-revisions.8 item 4
pub fn carried(
    dir: &Path,
    oid: &str,
    not: Option<&str>,
    key: &str,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let format = format!("--format=%H%n%(trailers:key={key},valueonly)");
    let not = not.map(|b| format!("^{b}"));
    let mut args = vec!["log", "-z", "--no-show-signature", &format, oid];
    if let Some(n) = &not {
        args.push(n);
    }
    args.push("--");
    let out = cli::text(dir, &args)?;
    Ok(out
        .split('\0')
        .filter_map(|c| {
            let mut lines = c.lines().map(str::trim).filter(|l| !l.is_empty());
            let oid = lines.next()?.to_string();
            Some((oid, lines.map(str::to_string).collect()))
        })
        .collect())
}

/// How a merged pull request landed, and the commits that landed it, newest
/// first. §FS-revisions.7 item 1 §DF-merge-styles
#[derive(Debug, PartialEq, Eq)]
pub struct Landing {
    /// `merge`, `rebase`, `squash`, or `None` when the pull request's own
    /// commits are not in the repository.
    pub style: Option<&'static str>,
    pub commits: Vec<String>,
}

fn oids(dir: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let out = cli::text(dir, args)?;
    Ok(out.split_whitespace().map(str::to_string).collect())
}

/// The stable patch-id of a non-merge commit's change, `None` for an empty
/// change or a merge.
fn patch_id(dir: &Path, oid: &str) -> Result<Option<String>, String> {
    let diff = cli::run(dir, &["diff-tree", "-p", "--root", "--no-commit-id", oid])?;
    let out = cli::run_input(dir, &["patch-id", "--stable"], &diff)?;
    let out = String::from_utf8_lossy(&out);
    Ok(out.split_whitespace().next().map(str::to_string))
}

/// The landing of a merged pull request whose merge commit `merge` the
/// repository has: `merge` when it has two parents (it and every commit behind
/// its second parent and not its first land); `rebase` when the pull request's
/// N commits, `head` not `base`, match the N first-parent commits ending at
/// `merge` by patch-id in order (each lands); otherwise `squash` (the merge
/// commit lands). Without `base` in the repository the pull request's commits
/// are `head` not `merge`. Without `head`, or with none of its commits, the
/// style is unknown and the merge commit lands. `None` when `merge` is absent.
/// §FS-revisions.7 item 1 §DF-merge-styles §DF-landing-without-base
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
    if let [_, first, second] = &parents[..] {
        let mut commits = vec![merge.to_string()];
        commits.extend(oids(
            dir,
            &["rev-list", second, &format!("^{first}"), "--"],
        )?);
        let style = Some("merge");
        return Ok(Some(Landing { style, commits }));
    }
    let known = |o: Option<&str>| -> Result<Option<String>, String> {
        match o.filter(|o| is_full_oid(o)) {
            Some(o) => resolve(dir, o),
            None => Ok(None),
        }
    };
    let only_merge = |style| Landing {
        style,
        commits: vec![merge.to_string()],
    };
    let Some(head) = known(head)? else {
        return Ok(Some(only_merge(None)));
    };
    // A forge rebase or squash writes new commits, so the head's commits the
    // merge commit lacks are the base's selection. §DF-landing-without-base
    let base = known(base)?.unwrap_or_else(|| merge.to_string());
    let own = oids(dir, &["rev-list", &head, &format!("^{base}"), "--"])?;
    if own.is_empty() {
        return Ok(Some(only_merge(None)));
    }
    let n = own.len().to_string();
    let landed = oids(dir, &["rev-list", "--first-parent", "-n", &n, merge, "--"])?;
    let mut rebased = landed.len() == own.len();
    for (a, b) in own.iter().zip(&landed) {
        if !rebased {
            break;
        }
        let pa = patch_id(dir, a)?;
        rebased = pa.is_some() && pa == patch_id(dir, b)?;
    }
    Ok(Some(if rebased {
        Landing {
            style: Some("rebase"),
            commits: landed,
        }
    } else {
        only_merge(Some("squash"))
    }))
}

/// An all-zeros oid of either object format. §FS-hook.2 item 1
pub fn is_zero(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b == b'0')
}

/// Whether `s` is a full lowercase oid of either format.
pub fn is_full_oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// One pre-push ref-update tuple. §FS-hook.2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tuple {
    pub local_ref: String,
    pub local_oid: String,
    pub remote_ref: String,
    pub remote_oid: String,
}

/// Parses git's raw pre-push stdin: `<local-ref> <local-oid> <remote-ref>
/// <remote-oid>` per line. §FS-hook.2 item 2
pub fn parse_tuples(input: &[u8]) -> Result<Vec<Tuple>, String> {
    let text = std::str::from_utf8(input).map_err(|_| "pre-push input is not UTF-8")?;
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<&str> = line.split(' ').collect();
        if f.len() != 4 || !is_full_oid(f[1]) || !is_full_oid(f[3]) {
            return Err(format!("malformed pre-push line {line:?}"));
        }
        out.push(Tuple {
            local_ref: f[0].into(),
            local_oid: f[1].into(),
            remote_ref: f[2].into(),
            remote_oid: f[3].into(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_oids_of_both_formats() {
        assert!(is_zero(&"0".repeat(40)) && is_zero(&"0".repeat(64)));
        assert!(!is_zero(&"0".repeat(39)) && !is_zero(&format!("1{}", "0".repeat(39))));
    }

    #[test]
    fn tuples_parse_and_refuse_malformed_lines() {
        let a = "a".repeat(40);
        let z = "0".repeat(40);
        let input = format!("refs/heads/x {a} refs/heads/x {z}\n(delete) {z} refs/heads/y {a}\n");
        let t = parse_tuples(input.as_bytes()).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].local_ref, "(delete)");
        assert!(parse_tuples(b"refs/heads/x abc refs/heads/x def\n").is_err());
    }
}
