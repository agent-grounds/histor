//! The measured bound alone and unisolated, for a home whose container
//! allows no namespace: refused as root, with an effective capability,
//! under a umask the receive refuses, without `git` or the verifiers'
//! tools, or with a histor that carries no pause; then a scratch directory,
//! mode 0700, that holds every path the run and its children use, the
//! bound measured in it, the report printed alone on stdout, and the
//! directory removed, pass or fail. §FS-acceptance.7 item 7
#![warn(dead_code, unused_imports)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::args::Args;
use crate::common::HISTOR;
use crate::fixture::has_git;
use crate::isolate::FIXED_ENV;
use crate::manifest::carried;
use crate::pool;
use crate::replica_peer::SCRIPTS;

/// The noise's seed, unless `--seed` names one.
const SEED: u64 = 20261208;

/// The failpoint the bound pauses at, which the histor run must carry.
const PAUSE: &str = "admit.after_head";

/// What the synthetic verifiers run, by these paths.
const TOOLS: [&str; 4] = ["/bin/sh", "/bin/cat", "/usr/bin/sha256sum", "/usr/bin/cut"];

/// Variables a caller's environment could set that would steer a histor
/// or a test helper elsewhere.
const UNSET: [&str; 5] = [
    "HISTOR_SCOPES",
    "HISTOR_WORK",
    "HISTOR_WORKTREE",
    "HISTOR_FAILPOINT",
    "HISTOR_FAILPOINT_PAUSE",
];

pub fn main(args: &Args) -> i32 {
    for (k, v) in FIXED_ENV {
        std::env::set_var(k, v);
    }
    for k in UNSET {
        std::env::remove_var(k);
    }
    let histor = match refused(args) {
        Ok(h) => h,
        Err(why) => {
            eprintln!("replica: {why}");
            return 1;
        }
    };
    let work = match crate::run::work_dir(args.work.as_deref()) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("replica: {e}");
            return 2;
        }
    };
    let report = measured(args, histor, &work);
    if let Err(e) = fs::remove_dir_all(&work) {
        eprintln!("replica: the scratch directory {}: {e}", work.display());
    }
    println!("{report:#}");
    match report["failed"].as_array().is_some_and(Vec::is_empty) {
        true => 0,
        false => 1,
    }
}

/// Why the run refuses to start, or the absolute histor it runs.
fn refused(args: &Args) -> Result<PathBuf, String> {
    let status = fs::read_to_string("/proc/self/status")
        .map_err(|e| format!("/proc/self/status cannot be read: {e}"))?;
    let field = |name: &str| {
        let line = status.lines().find(|l| l.starts_with(name));
        line.map(|l| l[name.len()..].split_whitespace().collect::<Vec<_>>())
    };
    let uids = field("Uid:").unwrap_or_default();
    if uids.is_empty() || uids.contains(&"0") {
        return Err("it refuses to run as root: run it as an unprivileged user".into());
    }
    let caps = field("CapEff:").and_then(|f| u64::from_str_radix(f.first()?, 16).ok());
    if caps != Some(0) {
        return Err("it refuses to run with an effective capability".into());
    }
    let umask = field("Umask:").and_then(|f| u32::from_str_radix(f.first()?, 8).ok());
    match umask {
        Some(m) if m & 0o050 == 0 => {}
        _ => {
            let why = "the umask masks group read or search, which the receive refuses";
            return Err(format!("{why}: run it under umask 022 or 027"));
        }
    }
    if !has_git() {
        return Err("harness prerequisite failed: git is not on PATH".into());
    }
    if let Some(t) = TOOLS.iter().find(|t| !Path::new(t).exists()) {
        return Err(format!(
            "harness prerequisite failed: {t}, which the verifiers run, is missing"
        ));
    }
    let named =
        (args.histor.clone()).unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_histor")));
    let histor = fs::canonicalize(&named)
        .map_err(|e| format!("the histor {}: {e}; name it with --histor", named.display()))?;
    let bytes = fs::read(&histor).map_err(|e| format!("the histor {}: {e}", histor.display()))?;
    if carried(&bytes, &BTreeSet::from([PAUSE.to_string()])).is_empty() {
        let why = format!(
            "the histor {} carries no {PAUSE} failpoint",
            histor.display()
        );
        return Err(format!(
            "{why}: name the failpoints histor built beside this runner"
        ));
    }
    Ok(histor)
}

/// Measures the bound with every path inside `work`: the report.
fn measured(args: &Args, histor: PathBuf, work: &Path) -> Value {
    let dirs = [
        ("TMPDIR", "tmp"),
        ("HOME", "home"),
        ("XDG_CONFIG_HOME", "xdg/config"),
        ("XDG_DATA_HOME", "xdg/data"),
        ("XDG_STATE_HOME", "xdg/state"),
        ("XDG_CACHE_HOME", "xdg/cache"),
    ];
    for (var, dir) in dirs {
        fs::create_dir_all(work.join(dir)).unwrap();
        std::env::set_var(var, work.join(dir));
    }
    fs::create_dir(work.join("scripts")).unwrap();
    SCRIPTS.set(work.join("scripts")).unwrap();
    HISTOR.set(histor).unwrap();
    let (r, o, s) = (
        args.max_record_bytes.unwrap(),
        args.max_object_bytes.unwrap(),
        args.session_bytes.unwrap(),
    );
    let seed = args.seed.unwrap_or(SEED);
    eprintln!("replica: the bound, unisolated, in {}", work.display());
    pool::hook();
    let (bound, failed) = match pool::caught(|| crate::bound::measure(r, o, s, seed)) {
        Ok(bound) => (bound, vec![]),
        Err(why) => {
            eprintln!("FAILED {}: {why}", crate::bound::name(r, o, s));
            (Value::Null, vec![crate::bound::name(r, o, s)])
        }
    };
    let _ = std::panic::take_hook();
    json!({
        "schema": "histor.replica.report.v1",
        "isolated": false,
        "passed": 1 - failed.len(),
        "failed": failed,
        "bound": bound,
    })
}
