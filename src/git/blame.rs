//! `git-blame-v1`: the line resolver trace pins. It runs
//! `git blame --line-porcelain --root -L S,E REV -- PATH` through the
//! hermetic runner, so external configuration, replace refs and grafts never
//! enter the answer. §FS-trace.8 item 3 §FS-trace.10 item 3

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

/// The distinct commits that last changed lines `start..=end` of `path` at
/// `oid`, in the order blame first reports them.
pub fn blame(
    dir: &Path,
    oid: &str,
    path: &str,
    start: u32,
    end: u32,
) -> Result<Vec<String>, Refused> {
    let object = format!("{oid}:{path}");
    if run(dir, &["cat-file", "-e", &object]).is_err() {
        return Err(Refused::Path(format!("{path} is missing at {oid}")));
    }
    let range = format!("{start},{end}");
    let args = [
        "blame",
        "--line-porcelain",
        "--root",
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
    Ok(commits(&porcelain))
}

/// The number of blamed lines: each carries one tab-prefixed content line.
fn lines(porcelain: &str) -> u64 {
    porcelain.lines().filter(|l| l.starts_with('\t')).count() as u64
}

/// The commit of every porcelain header line, first appearance first.
fn commits(porcelain: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in porcelain.lines() {
        let mut parts = line.split(' ');
        let Some(first) = parts.next() else { continue };
        let header = matches!(first.len(), 40 | 64)
            && first.bytes().all(|b| b.is_ascii_hexdigit())
            && parts.next().is_some_and(|n| n.parse::<u32>().is_ok());
        if header && !out.iter().any(|c| c == first) {
            out.push(first.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_headers_name_each_commit_once() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let text = format!(
            "{a} 1 1 2\nauthor x\n\tline one\n{a} 2 2\nauthor x\n\tline two\n{b} 7 3 1\n\t{a} 9 9\n"
        );
        assert_eq!(commits(&text), vec![a, b]);
        assert_eq!(lines(&text), 3);
    }
}
