//! Custodian base choice, the scratch bare repository with read-only
//! alternates, bundle creation, and verification in a clean repository given
//! only the bundle's prerequisites. The source repository is only read: no
//! ref of it moves and nothing is fetched into it.
//! §FS-revisions.5 §FS-revisions.6 §AR-git

use std::fs;
use std::path::{Path, PathBuf};

use super::cli;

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

/// Resolves each custodian's declared ref patterns to full tips, each
/// pattern's refs in byte order. `custodians` is `(name, patterns)` in
/// declaration order. §FS-revisions.5 items 1-2
pub fn tips(dir: &Path, custodians: &[(String, Vec<String>)]) -> Result<Vec<Tip>, String> {
    let mut out: Vec<Tip> = Vec::new();
    for (decl, (name, patterns)) in custodians.iter().enumerate() {
        for pattern in patterns {
            let raw = cli::run(
                dir,
                &[
                    "for-each-ref",
                    "--format=%(refname)%00%(objectname)%00%(*objectname)",
                    pattern,
                ],
            )?;
            let mut refs: Vec<(String, String)> = String::from_utf8_lossy(&raw)
                .lines()
                .filter_map(|l| {
                    let f: Vec<&str> = l.split('\0').collect();
                    let oid = if f.get(2).is_some_and(|p| !p.is_empty()) {
                        f[2]
                    } else {
                        f.get(1)?
                    };
                    Some((f[0].to_string(), oid.to_string()))
                })
                .collect();
            refs.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            for (refname, oid) in refs {
                if !out.iter().any(|t| t.decl == decl && t.refname == refname) {
                    out.push(Tip {
                        decl,
                        custodian: name.clone(),
                        refname,
                        oid,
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
/// header states them. §FS-revisions.6 item 2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    pub bytes: Vec<u8>,
    pub heads: Vec<(String, String)>,
    pub prerequisites: Vec<String>,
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

/// A bundle header: its `(oid, ref)` heads and its prerequisite oids.
pub type Header = (Vec<(String, String)>, Vec<String>);

/// Reads a bundle's header.
pub fn header(bytes: &[u8]) -> Result<Header, String> {
    let end = bytes
        .windows(2)
        .position(|w| w == b"\n\n")
        .ok_or("bundle has no header end")?;
    let text = std::str::from_utf8(&bytes[..end]).map_err(|_| "bundle header is not UTF-8")?;
    let mut lines = text.lines();
    match lines.next() {
        Some("# v2 git bundle" | "# v3 git bundle") => {}
        other => return Err(format!("not a git bundle: {other:?}")),
    }
    let (mut heads, mut prereqs) = (Vec::new(), Vec::new());
    for l in lines {
        if l.starts_with('@') {
            continue;
        }
        if let Some(p) = l.strip_prefix('-') {
            prereqs.push(p.split(' ').next().unwrap_or_default().to_string());
        } else if let Some((oid, name)) = l.split_once(' ') {
            heads.push((oid.to_string(), name.to_string()));
        }
    }
    Ok((heads, prereqs))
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
    let (heads, prerequisites) = header(&bytes)?;
    if heads != [(oid.to_string(), HEAD_REF.to_string())] {
        return Err(format!("unexpected bundle heads {heads:?}"));
    }
    verify(s, &file, oid, &prerequisites, format, tmp, tag)?;
    Ok(Built {
        bytes,
        heads,
        prerequisites,
    })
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

    #[test]
    fn headers_name_heads_and_prerequisites() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let bytes = format!("# v2 git bundle\n-{b} parent\n{a} {HEAD_REF}\n\nPACK");
        let (heads, pre) = header(bytes.as_bytes()).unwrap();
        assert_eq!(heads, vec![(a, HEAD_REF.to_string())]);
        assert_eq!(pre, vec![b]);
        assert!(header(b"# v9 git bundle\n\n").is_err());
    }
}
