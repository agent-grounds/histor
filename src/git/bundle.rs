//! Custodian base choice, the scratch bare repository with read-only
//! alternates, bundle creation, and verification in a clean repository given
//! only the bundle's prerequisites. The source repository is only read: no
//! ref of it moves and nothing is fetched into it.
//! §FS-revisions.5 §FS-revisions.6 §AR-git

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::cli;
use crate::model::ids::hex;

/// The temporary ref the scratch repository names the revision with.
pub const HEAD_REF: &str = "refs/histor/revision";

/// One resolved custodian ref. §FS-revisions.5 item 1
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tip {
    /// The custodian's position in `[revisions] custodians`.
    pub decl: usize,
    pub custodian: String,
    pub refname: String,
    pub oid: String,
}

/// A candidate base: a merge base of one tip with the revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    pub tip: Tip,
    pub base: String,
    pub distance: u64,
}

/// A custodian as base choice reads it: its name, its `locator` if declared,
/// and its ref patterns. §FS-revisions.5 item 1
pub type Custodian = (String, Option<String>, Vec<String>);

/// Every `(refname, oid)` the custodian holds, annotated tags peeled: listed
/// at `locator` by `git ls-remote`, which only reads, or the repository's own
/// refs without one. An unreachable locator lists nothing. §DF-custodian-tips
fn listed(dir: &Path, locator: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let Some(locator) = locator else {
        let format = "--format=%(refname)%00%(objectname)%00%(*objectname)";
        let raw = cli::run(dir, &["for-each-ref", format])?;
        return Ok(String::from_utf8_lossy(&raw)
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\0').collect();
                let oid = f.get(2).filter(|p| !p.is_empty()).or(f.get(1))?;
                Some((f[0].to_string(), oid.to_string()))
            })
            .collect());
    };
    let Ok(raw) = cli::run(dir, &["ls-remote", "--", locator]) else {
        return Ok(Vec::new());
    };
    let mut refs: Vec<(String, String)> = Vec::new();
    for (oid, name) in String::from_utf8_lossy(&raw)
        .lines()
        .filter_map(|l| l.split_once('\t'))
    {
        match name.strip_suffix("^{}") {
            Some(tag) => refs
                .iter_mut()
                .filter(|r| r.0 == tag)
                .for_each(|r| r.1 = oid.to_string()),
            None => refs.push((name.to_string(), oid.to_string())),
        }
    }
    Ok(refs)
}

/// `*` and `?` within one ref component.
fn wildcard(pat: &[u8], s: &[u8]) -> bool {
    match (pat.first(), s.first()) {
        (None, None) => true,
        (Some(b'*'), _) => {
            wildcard(&pat[1..], s)
                || s.first().is_some_and(|&c| c != b'/') && wildcard(pat, &s[1..])
        }
        (Some(b'?'), Some(&c)) if c != b'/' => wildcard(&pat[1..], &s[1..]),
        (Some(a), Some(b)) if a == b => wildcard(&pat[1..], &s[1..]),
        _ => false,
    }
}

/// Whether `refname` matches `pattern` as `git for-each-ref` matches it:
/// whole, up to a `/`, or as a glob. §FS-revisions.5 item 1
fn matches(pattern: &str, refname: &str) -> bool {
    let rest = refname.strip_prefix(pattern);
    rest.is_some_and(|r| r.is_empty() || r.starts_with('/') || pattern.ends_with('/'))
        || wildcard(pattern.as_bytes(), refname.as_bytes())
}

/// Resolves each custodian's declared ref patterns to full tips, each
/// pattern's refs in byte order, in declaration order. §FS-revisions.5 items 1-2
pub fn tips(dir: &Path, custodians: &[Custodian]) -> Result<Vec<Tip>, String> {
    let mut out: Vec<Tip> = Vec::new();
    for (decl, (name, locator, patterns)) in custodians.iter().enumerate() {
        let held = listed(dir, locator.as_deref())?;
        for pattern in patterns {
            let mut refs: Vec<&(String, String)> =
                held.iter().filter(|r| matches(pattern, &r.0)).collect();
            refs.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            for (refname, oid) in refs {
                if !out.iter().any(|t| t.decl == decl && t.refname == *refname) {
                    out.push(Tip {
                        decl,
                        custodian: name.clone(),
                        refname: refname.clone(),
                        oid: oid.clone(),
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Every merge base of every tip with `oid`, with its distance
/// `git rev-list --count BASE..OID`. §FS-revisions.5 items 3-4
pub fn candidates(dir: &Path, oid: &str, tips: &[Tip]) -> Result<Vec<Base>, String> {
    let mut out = Vec::new();
    for tip in tips {
        // No common base is exit 1 with no output.
        let Ok(raw) = cli::run(dir, &["merge-base", "--all", &tip.oid, oid]) else {
            continue;
        };
        for base in String::from_utf8_lossy(&raw).split_whitespace() {
            let range = format!("{base}..{oid}");
            let n = cli::text(dir, &["rev-list", "--count", &range])?;
            let distance = n
                .parse()
                .map_err(|_| format!("rev-list --count gave {n:?}"))?;
            out.push(Base {
                tip: tip.clone(),
                base: base.to_string(),
                distance,
            });
        }
    }
    Ok(out)
}

/// The base that minimizes the distance; ties break by declaration order,
/// then full ref bytes, then full base oid. §FS-revisions.5 item 5
pub fn choose(candidates: Vec<Base>) -> Option<Base> {
    candidates.into_iter().min_by(|a, b| {
        (
            a.distance,
            a.tip.decl,
            a.tip.refname.as_bytes(),
            a.base.as_bytes(),
        )
            .cmp(&(
                b.distance,
                b.tip.decl,
                b.tip.refname.as_bytes(),
                b.base.as_bytes(),
            ))
    })
}

/// The accepted bundle: its exact bytes, heads and prerequisites as its
/// header states them, and the SHA-256 of each blob it carries, sorted and
/// distinct. §FS-revisions.6 items 2 and 4
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    pub bytes: Vec<u8>,
    pub heads: Vec<(String, String)>,
    pub prerequisites: Vec<String>,
    pub blobs: Vec<String>,
}

/// Removes a scratch directory whatever happens.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn init_bare(tmp: &Path, name: String, format: &str) -> Result<Scratch, String> {
    let dir = tmp.join(name);
    let fmt = format!("--object-format={format}");
    cli::run(tmp, &["init", "--bare", "-q", &fmt, &dir.to_string_lossy()])?;
    Ok(Scratch(dir))
}

/// Builds the bundle of `oid`, thin against `base` when given, in a scratch
/// bare repository whose only link to the source is a read-only alternate,
/// then verifies it in a clean repository given only its prerequisites.
/// `tmp` is the vault's staging directory. §FS-revisions.6
pub fn build(
    source: &Path,
    oid: &str,
    base: Option<&str>,
    format: &str,
    tmp: &Path,
    tag: &str,
) -> Result<Built, String> {
    let common = super::revision::common_dir(source)?;
    let scratch = init_bare(tmp, format!("bundle-{tag}"), format)?;
    let s = &scratch.0;
    fs::write(
        s.join("objects/info/alternates"),
        format!("{}\n", common.join("objects").display()),
    )
    .map_err(|e| format!("alternates: {e}"))?;
    cli::run(s, &["update-ref", HEAD_REF, oid])?;
    let file = s.join("revision.bundle");
    let path = file.to_string_lossy().to_string();
    let not = base.map(|b| format!("^{b}"));
    let mut args = vec!["-c", "pack.threads=1", "bundle", "create", &path, HEAD_REF];
    if let Some(n) = &not {
        args.push(n);
    }
    cli::run(s, &args)?;
    let bytes = fs::read(&file).map_err(|e| format!("bundle: {e}"))?;
    let h = super::bundle_header::parse(&bytes).ok_or("the bundle has no valid header")?;
    let (heads, prerequisites) = (h.refs, h.prerequisites);
    if heads != [(oid.to_string(), HEAD_REF.to_string())] {
        return Err(format!("unexpected bundle heads {heads:?}"));
    }
    verify(s, &file, oid, &prerequisites, format, tmp, tag)?;
    let blobs = blobs(s, not.as_deref())?;
    Ok(Built {
        bytes,
        heads,
        prerequisites,
        blobs,
    })
}

/// The SHA-256 of the bytes of each blob the bundle carries: the objects
/// `bundle create` packed for the same range, sorted and distinct, so the
/// keep registers them as the bundle's members. §FS-revisions.6 item 4
fn blobs(scratch: &Path, not: Option<&str>) -> Result<Vec<String>, String> {
    let mut args = vec!["rev-list", "--objects", "--no-object-names", HEAD_REF];
    args.extend(not);
    let ids = cli::run(scratch, &args)?;
    let check = "--batch-check=%(objecttype) %(objectname)";
    let typed = cli::run_input(scratch, &["cat-file", check], &ids)?;
    let mut wanted = Vec::new();
    for oid in typed
        .split(|b| *b == b'\n')
        .filter_map(|l| l.strip_prefix(b"blob "))
    {
        wanted.extend_from_slice(oid);
        wanted.push(b'\n');
    }
    let out = cli::run_input(scratch, &["cat-file", "--batch=%(objectsize)"], &wanted)?;
    let mut rest = &out[..];
    let mut hashes = BTreeSet::new();
    while let Some(nl) = rest.iter().position(|b| *b == b'\n') {
        let size: usize = std::str::from_utf8(&rest[..nl])
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or("unreadable cat-file output")?;
        let blob = rest
            .get(nl + 1..nl + 1 + size)
            .ok_or("truncated cat-file output")?;
        hashes.insert(hex(&Sha256::digest(blob)));
        rest = rest.get(nl + 2 + size..).unwrap_or_default();
    }
    Ok(hashes.into_iter().collect())
}

/// Verifies a bundle in a clean repository holding only its prerequisites,
/// fetched from the scratch repository, never into the source.
/// §FS-revisions.6 item 2
fn verify(
    scratch: &Path,
    file: &Path,
    oid: &str,
    prerequisites: &[String],
    format: &str,
    tmp: &Path,
    tag: &str,
) -> Result<(), String> {
    let clean = init_bare(tmp, format!("verify-{tag}"), format)?;
    let c = &clean.0;
    if !prerequisites.is_empty() {
        for (i, p) in prerequisites.iter().enumerate() {
            cli::run(
                scratch,
                &["update-ref", &format!("refs/histor/prerequisite/{i}"), p],
            )?;
        }
        cli::run(
            c,
            &[
                "fetch",
                "-q",
                "--no-tags",
                "--no-write-fetch-head",
                &scratch.to_string_lossy(),
                "refs/histor/prerequisite/*:refs/histor/prerequisite/*",
            ],
        )?;
    }
    let f = file.to_string_lossy().to_string();
    cli::run(c, &["bundle", "verify", "-q", &f])?;
    let spec = format!("{HEAD_REF}:{HEAD_REF}");
    cli::run(
        c,
        &[
            "fetch",
            "-q",
            "--no-tags",
            "--no-write-fetch-head",
            &f,
            &spec,
        ],
    )?;
    let got = cli::text(c, &["rev-parse", HEAD_REF])?;
    if got != oid {
        return Err(format!("the bundle restores {got}, not {oid}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(decl: usize, refname: &str, b: &str, distance: u64) -> Base {
        Base {
            tip: Tip {
                decl,
                custodian: format!("c{decl}"),
                refname: refname.into(),
                oid: "f".repeat(40),
            },
            base: b.repeat(40),
            distance,
        }
    }

    #[test]
    fn the_nearest_base_wins_and_ties_break_in_order() {
        let pick = |v: Vec<Base>| choose(v).map(|b| (b.tip.decl, b.tip.refname, b.base));
        assert_eq!(
            pick(vec![
                base(0, "refs/heads/z", "a", 3),
                base(1, "refs/heads/a", "b", 2)
            ]),
            Some((1, "refs/heads/a".into(), "b".repeat(40)))
        );
        assert_eq!(
            pick(vec![
                base(1, "refs/heads/a", "a", 2),
                base(0, "refs/heads/z", "b", 2)
            ]),
            Some((0, "refs/heads/z".into(), "b".repeat(40))),
            "declaration order before ref bytes"
        );
        assert_eq!(
            pick(vec![
                base(0, "refs/heads/b", "a", 2),
                base(0, "refs/heads/a", "b", 2)
            ]),
            Some((0, "refs/heads/a".into(), "b".repeat(40))),
            "ref bytes before base oid"
        );
        assert_eq!(
            pick(vec![
                base(0, "refs/heads/a", "c", 2),
                base(0, "refs/heads/a", "b", 2)
            ]),
            Some((0, "refs/heads/a".into(), "b".repeat(40))),
            "the base oid last"
        );
        assert_eq!(pick(vec![]), None);
    }

    /// §FS-revisions.5 item 1: patterns match as `git for-each-ref` does.
    #[test]
    fn patterns_match_like_for_each_ref() {
        assert!(matches("refs/heads/main", "refs/heads/main"));
        assert!(matches("refs/heads", "refs/heads/main"));
        assert!(matches("refs/heads/", "refs/heads/main"));
        assert!(!matches("refs/heads/ma", "refs/heads/main"));
        assert!(matches("refs/heads/release-*", "refs/heads/release-1"));
        assert!(!matches("refs/heads/*", "refs/heads/a/b"));
        assert!(matches("refs/heads/?ain", "refs/heads/main"));
        assert!(!matches(
            "refs/heads/main",
            "refs/remotes/o/refs/heads/main"
        ));
    }
}
