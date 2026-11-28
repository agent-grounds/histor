//! The manifest pins full digests of every fixture file and expected
//! response, of the driver and the histor build, of rhei, of the Git
//! semantics the proof relies on and of the zstd reader. A placeholder digest
//! fails. §FS-acceptance.3

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{json, Map, Value};

use crate::harness::{files_under, sha256_hex, FIXED_TIME};

pub const SCHEMA: &str = "histor.phase1.manifest.v1";
/// The rhei commit the design pins (v0.7.0).
pub const RHEI: &str = "a4f5f872a410c407bbfb2afff2f54e60098e5e3f";
pub const GIT_VERSION: &str = "2.43.0";
const ZSTD: [&str; 3] = ["zstd", "zstd-safe", "zstd-sys"];

/// A full digest of `len` lowercase hex digits that is not a placeholder:
/// one digit repeated is a placeholder.
pub fn pinned(v: &Value, len: usize) -> Result<&str, String> {
    let s = v.as_str().ok_or("not a string")?;
    if s.len() != len
        || !s
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return Err(format!("{s:?} is not {len} lowercase hex digits"));
    }
    if s.chars().all(|c| s.starts_with(c)) {
        return Err(format!("{s:?} is a placeholder"));
    }
    Ok(s)
}

/// The digest of a set of files: SHA-256 of their `sha256sum` lines.
fn tree_digest(base: &Path, roots: &[&str]) -> String {
    let mut lines = String::new();
    for r in roots {
        let p = base.join(r);
        let mut rels: Vec<String> = if p.is_dir() {
            files_under(&p)
                .into_iter()
                .map(|f| format!("{r}/{f}"))
                .collect()
        } else {
            vec![r.to_string()]
        };
        rels.sort();
        for rel in rels {
            let bytes = fs::read(base.join(&rel)).unwrap_or_default();
            lines.push_str(&format!("{}  {rel}\n", sha256_hex(&bytes)));
        }
    }
    sha256_hex(lines.as_bytes())
}

/// The histor build: the sources cargo builds it from.
pub fn build_digest(repo: &Path) -> String {
    tree_digest(repo, &["Cargo.toml", "Cargo.lock", "src"])
}

/// The driver: this runner's own sources.
pub fn driver_digest(repo: &Path) -> String {
    tree_digest(repo, &["tests/phase1"])
}

/// The zstd reader: the registry checksums `Cargo.lock` pins for it.
pub fn zstd_digests(repo: &Path) -> Map<String, Value> {
    let lock = fs::read_to_string(repo.join("Cargo.lock")).unwrap_or_default();
    let mut out = Map::new();
    for pkg in lock.split("[[package]]") {
        let field = |k: &str| {
            pkg.lines()
                .find_map(|l| l.strip_prefix(&format!("{k} = \"")))
                .map(|v| v.trim_end_matches('"').to_string())
        };
        if let (Some(name), Some(sum)) = (field("name"), field("checksum")) {
            if ZSTD.contains(&name.as_str()) {
                out.insert(name, json!(sum));
            }
        }
    }
    out
}

/// The Git semantics the proof relies on, probed: object ids in both
/// formats, patch ids, blame porcelain and merge bases on fixed commits.
pub fn git_semantics(dir: &Path) -> String {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let git = |cwd: &Path, args: &[&str], stdin: Option<&str>| -> String {
        let mut c = Command::new("git");
        c.args(args).current_dir(cwd);
        for k in ["GIT_AUTHOR", "GIT_COMMITTER"] {
            c.env(format!("{k}_NAME"), "Probe")
                .env(format!("{k}_EMAIL"), "probe@example.invalid")
                .env(format!("{k}_DATE"), FIXED_TIME);
        }
        let out = if let Some(s) = stdin {
            use std::io::Write;
            let mut ch = c
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            ch.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
            ch.wait_with_output().unwrap()
        } else {
            c.output().unwrap()
        };
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let mut trace = String::new();
    for format in ["sha1", "sha256"] {
        let r = dir.join(format);
        fs::create_dir_all(&r).unwrap();
        git(
            &r,
            &[
                "init",
                "-q",
                "-b",
                "main",
                &format!("--object-format={format}"),
            ],
            None,
        );
        fs::write(r.join("f"), "one\ntwo\n").unwrap();
        git(&r, &["add", "f"], None);
        git(&r, &["commit", "-q", "-m", "one"], None);
        git(&r, &["checkout", "-q", "-b", "side"], None);
        fs::write(r.join("f"), "one\nTWO\n").unwrap();
        git(&r, &["commit", "-q", "-am", "side"], None);
        git(&r, &["checkout", "-q", "main"], None);
        fs::write(r.join("g"), "g\n").unwrap();
        git(&r, &["add", "g"], None);
        git(&r, &["commit", "-q", "-m", "main"], None);
        trace.push_str(&git(
            &r,
            &["rev-parse", "main", "side", "main^{tree}"],
            None,
        ));
        trace.push_str(&git(&r, &["merge-base", "--all", "main", "side"], None));
        let show = git(&r, &["show", "side"], None);
        trace.push_str(&git(&r, &["patch-id", "--stable"], Some(&show)));
        trace.push_str(&git(
            &r,
            &[
                "blame",
                "--line-porcelain",
                "--root",
                "-L",
                "1,2",
                "side",
                "--",
                "f",
            ],
            None,
        ));
    }
    sha256_hex(trace.as_bytes())
}

fn need(errs: &mut Vec<String>, what: &str, v: &Value, len: usize, actual: Option<&str>) {
    match pinned(v, len) {
        Err(e) => errs.push(format!("{what}: {e}")),
        Ok(s) => {
            if let Some(a) = actual.filter(|a| *a != s) {
                errs.push(format!("{what}: pinned {s}, found {a}"));
            }
        }
    }
}

/// Every check the manifest's pins must pass before any check runs.
pub fn verify(m: &Value, repo: &Path, fixtures: &Path, probe: &Path) -> Vec<String> {
    let mut errs: Vec<String> = Vec::new();
    if m["schema"] != SCHEMA {
        return vec![format!("the manifest's schema is not {SCHEMA}")];
    }
    need(
        &mut errs,
        "build.histor",
        &m["build"]["histor"],
        64,
        Some(&build_digest(repo)),
    );
    need(
        &mut errs,
        "build.driver",
        &m["build"]["driver"],
        64,
        Some(&driver_digest(repo)),
    );
    need(
        &mut errs,
        "pins.rhei.commit",
        &m["pins"]["rhei"]["commit"],
        40,
        Some(RHEI),
    );
    if m["pins"]["git"]["version"] != GIT_VERSION {
        errs.push(format!("pins.git.version: not {GIT_VERSION}"));
    }
    let found = Command::new("git")
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if found != format!("git version {GIT_VERSION}") {
        errs.push(format!(
            "pins.git.version: pinned {GIT_VERSION}, found {found:?}"
        ));
    }
    let git = git_semantics(probe);
    need(
        &mut errs,
        "pins.git.semantics",
        &m["pins"]["git"]["semantics"],
        64,
        Some(&git),
    );
    let z = zstd_digests(repo);
    for name in ZSTD {
        let actual = z.get(name).and_then(Value::as_str);
        need(
            &mut errs,
            &format!("pins.zstd.{name}"),
            &m["pins"]["zstd"][name],
            64,
            actual,
        );
    }
    let pinned_files = m["files"].as_object().cloned().unwrap_or_default();
    let present: Vec<String> = files_under(fixtures)
        .into_iter()
        .filter(|f| f != "manifest.json")
        .collect();
    for f in &present {
        let bytes = fs::read(fixtures.join(f)).unwrap();
        match pinned_files.get(f) {
            None => errs.push(format!("files.{f}: present but not pinned")),
            Some(v) => need(
                &mut errs,
                &format!("files.{f}"),
                v,
                64,
                Some(&sha256_hex(&bytes)),
            ),
        }
    }
    for f in pinned_files.keys() {
        if !present.contains(f) {
            errs.push(format!("files.{f}: pinned but missing"));
        }
    }
    errs
}

/// Writes the manifest from what is on disk now: `--bless` only.
pub fn write(path: &Path, repo: &Path, fixtures: &Path, probe: &Path) {
    let mut files = Map::new();
    for f in files_under(fixtures) {
        if f != "manifest.json" {
            let bytes = fs::read(fixtures.join(&f)).unwrap();
            files.insert(f, json!(sha256_hex(&bytes)));
        }
    }
    let m = json!({
        "schema": SCHEMA,
        "build": {"histor": build_digest(repo), "driver": driver_digest(repo)},
        "pins": {
            "rhei": {"commit": RHEI, "producer": "deferred: the packs are hand-written; no rhei was built or run"},
            "git": {"version": GIT_VERSION, "semantics": git_semantics(probe)},
            "zstd": zstd_digests(repo),
        },
        "files": files,
    });
    let mut text = serde_json::to_string_pretty(&m).unwrap();
    text.push('\n');
    fs::write(path, text).unwrap();
}
