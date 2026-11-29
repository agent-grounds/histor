//! `git-blame-v1`: the line resolver trace pins. It runs
//! `git blame --line-porcelain --root -L S,E REV -- PATH` through the
//! hermetic runner, so external configuration, replace refs and grafts never
//! enter the answer, and holds at git's default each setting of the
//! checkout's own that moves a line's attribution: ignored revisions,
//! textconv and the indent heuristic. §FS-trace.8 item 3 §FS-trace.10 item 3
//! §DF-blame-defaults

use std::path::Path;

use super::cli::{object_format, run};

/// The resolver version the answer depends on. §FS-trace.8 item 1
pub const RESOLVER: &str = "git-blame-v1";

/// Why a line query could not be resolved.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The revision does not resolve to a commit: exit 2.
    Revision(String),
    /// The path is missing at the revision: `path_missing`, exit 2.
    Path(String),
    /// The range is beyond the file: `selector_invalid`, exit 2.
    Range(String),
    /// Git could not run or answered unexpectedly: `unsupported`.
    Unsupported(String),
}

/// A revision named by a checkout: its full oid and object format.
pub fn resolve(dir: &Path, rev: &str) -> Result<(String, String), Refused> {
    let format = object_format(dir).map_err(Refused::Unsupported)?;
    let spec = format!("{rev}^{{commit}}");
    let out = run(dir, &["rev-parse", "--verify", "--quiet", &spec])
        .map_err(|_| Refused::Revision(format!("{rev} names no commit")))?;
    let oid = String::from_utf8_lossy(&out).trim().to_string();
    Ok((oid, format))
}

/// A run of consecutive lines one commit last changed. §FS-trace.5
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub commit: String,
    pub start: u32,
    pub end: u32,
}

/// The runs of lines `start..=end` of `path` at `oid`, in line order, each
/// naming the commit that last changed it. §DF-line-blame-runs
pub fn blame(dir: &Path, oid: &str, path: &str, start: u32, end: u32) -> Result<Vec<Run>, Refused> {
    let object = format!("{oid}:{path}");
    if run(dir, &["cat-file", "-e", &object]).is_err() {
        return Err(Refused::Path(format!("{path} is missing at {oid}")));
    }
    let range = format!("{start},{end}");
    let args = [
        "blame",
        "--line-porcelain",
        "--root",
        // Override `blame.ignoreRevsFile`, textconv drivers and
        // `diff.indentHeuristic` in the checkout's config. §DF-blame-defaults
        "--no-ignore-revs-file",
        "--no-textconv",
        "--indent-heuristic",
        "-L",
        &range,
        oid,
        "--",
        path,
    ];
    let short = || Refused::Range(format!("{path} has fewer than {end} lines at {oid}"));
    let out = run(dir, &args).map_err(|d| {
        if d.contains("has only") {
            short()
        } else {
            Refused::Unsupported(d)
        }
    })?;
    let porcelain = String::from_utf8_lossy(&out);
    // Git clamps an end past the last line; the range is still beyond the
    // file, so every requested line must come back. §FS-trace.10 item 3
    if lines(&porcelain) < u64::from(end) - u64::from(start) + 1 {
        return Err(short());
    }
    Ok(runs(&porcelain))
}

/// Whether the checkout's file at `path` differs from it at `oid`, staged or
/// not, as `git diff` compares them; it writes nothing, and a failed diff
/// says no. §FS-trace.10 item 3 §DF-dirty-line-note
pub fn differs(dir: &Path, oid: &str, path: &str) -> bool {
    let args = [
        "--literal-pathspecs",
        "--no-optional-locks",
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        oid,
        "--",
        path,
    ];
    run(dir, &args).is_ok_and(|out| !out.is_empty())
}

/// The number of blamed lines: each carries one tab-prefixed content line.
fn lines(porcelain: &str) -> u64 {
    porcelain.lines().filter(|l| l.starts_with('\t')).count() as u64
}

/// Every porcelain header line `<commit> <orig> <final>[ <count>]` as its
/// final line and commit, merged into runs of consecutive lines.
fn runs(porcelain: &str) -> Vec<Run> {
    let mut lines: Vec<(u32, &str)> = Vec::new();
    for line in porcelain.lines() {
        let mut parts = line.split(' ');
        let Some(first) = parts.next() else { continue };
        let hex = matches!(first.len(), 40 | 64) && first.bytes().all(|b| b.is_ascii_hexdigit());
        let orig = parts.next().and_then(|n| n.parse::<u32>().ok());
        let fin = parts.next().and_then(|n| n.parse::<u32>().ok());
        if let (true, Some(_), Some(n)) = (hex, orig, fin) {
            lines.push((n, first));
        }
    }
    lines.sort_unstable();
    let mut out: Vec<Run> = Vec::new();
    for (n, c) in lines {
        match out.last_mut() {
            Some(r) if r.commit == c && r.end + 1 == n => r.end = n,
            Some(r) if r.end == n => {}
            _ => out.push(Run {
                commit: c.to_string(),
                start: n,
                end: n,
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_headers_merge_into_runs_of_lines() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let text = format!(
            "{a} 1 1 2\nauthor x\n\tline one\n{a} 2 2\nauthor x\n\tline two\n\
             {b} 7 3 1\n\t{a} 9 9\n{a} 4 4 1\n\tline four\n"
        );
        let run = |c: &str, start, end| Run {
            commit: c.to_string(),
            start,
            end,
        };
        assert_eq!(
            runs(&text),
            vec![run(&a, 1, 2), run(&b, 3, 3), run(&a, 4, 4)]
        );
        assert_eq!(lines(&text), 4);
    }
}
