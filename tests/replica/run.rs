//! The runner's two halves: outside, the isolation, or the prerequisite's
//! failure; inside, the manifest checked whole, then the sections in order,
//! and a report. The bound runs last and alone, so nothing else shares the
//! machine while it is measured. `--unisolated-bound` runs that alone and
//! unisolated instead (`unisolated.rs`). §FS-acceptance.7 §FS-acceptance.4
#![warn(dead_code, unused_imports)]

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::args::{self, Args};
use crate::isolate;
use crate::manifest::{self, Manifest};
use crate::pool::{self, Job, Outcome};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn main() -> i32 {
    let args = match args::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("replica: {e}");
            return 2;
        }
    };
    match &args.inside {
        _ if args.unisolated_bound => crate::unisolated::main(&args),
        Some(work) => inside(&args, work),
        None => outer(&args),
    }
}

/// Finds a wrapper, or fails the prerequisite; then runs the inner proof.
fn outer(args: &Args) -> i32 {
    let Some(w) = isolate::detect() else {
        eprintln!("{}", isolate::UNAVAILABLE);
        return 1;
    };
    let manifest = match fs::canonicalize(args.manifest.as_ref().unwrap()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("replica: the manifest: {e}");
            return 2;
        }
    };
    let work = match work_dir(args.work.as_deref()) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("replica: {e}");
            return 2;
        }
    };
    for d in ["home", "tmp", "xdg"] {
        fs::create_dir_all(work.join(d)).unwrap();
    }
    let work = fs::canonicalize(&work).unwrap();
    let exe = std::env::current_exe().unwrap();
    let histor = PathBuf::from(env!("CARGO_BIN_EXE_histor"));
    let scripts = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let binds = isolate::Binds {
        home: (std::env::var_os("HOME").map(PathBuf::from)).filter(|h| h != Path::new("/")),
        read_only: vec![
            repo(),
            exe.parent().unwrap().to_path_buf(),
            histor.parent().unwrap().to_path_buf(),
        ],
        writable: vec![work.clone(), scripts],
    };
    let inner = Args {
        manifest: Some(manifest),
        ..args.clone()
    };
    let mut argv: Vec<String> = vec!["--inside".into(), work.to_string_lossy().into()];
    argv.extend(inner.passed_on());
    eprintln!("replica: isolated with {}", w.name());
    let status = isolate::command(w, &binds, &work, &exe, &argv).status();
    let code = status.map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    if let Some(to) = &args.report {
        if let Err(e) = fs::copy(work.join("report.json"), to) {
            eprintln!("replica: the report: {e}");
        }
    }
    if code == 0 {
        let _ = fs::remove_dir_all(&work);
    } else {
        eprintln!("replica: the work directory is kept at {}", work.display());
    }
    code
}

/// Makes the work directory, mode 0700, failing where anything is already
/// there: `work`, which must not exist, or a fresh name under the
/// temporary directory. A run so removes only what it made, and nothing
/// another user placed at a name it could guess is ever reused.
pub fn work_dir(work: Option<&Path>) -> Result<PathBuf, String> {
    let make = |d: &Path| fs::DirBuilder::new().mode(0o700).create(d);
    if let Some(w) = work {
        let made = make(w).map(|_| w.to_path_buf());
        return made.map_err(|e| format!("--work {}, which must not exist: {e}", w.display()));
    }
    let clock = SystemTime::now().duration_since(UNIX_EPOCH);
    let nanos = clock.map_or(0, |d| d.subsec_nanos());
    for n in 0..64 {
        let name = format!("histor-replica-{}-{nanos:x}-{n}", std::process::id());
        let d = std::env::temp_dir().join(name);
        match make(&d) {
            Ok(()) => return Ok(d),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("the work directory {}: {e}", d.display())),
        }
    }
    Err("no fresh work directory under the temporary directory".into())
}

/// Inside the wrapper: isolation, the manifest, then every section.
fn inside(args: &Args, work: &Path) -> i32 {
    if let Err(e) = isolate::verify_inside(work) {
        eprintln!("{}", isolate::UNAVAILABLE);
        eprintln!("replica: {e}");
        return 1;
    }
    if let Some(why) = without_git(&std::env::var_os("PATH").unwrap_or_default()) {
        eprintln!("replica: {why}");
        return 1;
    }
    let repo = repo();
    let m = match manifest::read(args.manifest.as_ref().unwrap()) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("replica: {e}");
            return 1;
        }
    };
    let binary = fs::read(env!("CARGO_BIN_EXE_histor")).unwrap_or_default();
    let tests: BTreeSet<&str> = crate::table::TESTS.iter().map(|(n, _)| *n).collect();
    let errors = manifest::check(&m, &repo, &binary, &tests);
    if !errors.is_empty() {
        for e in errors {
            eprintln!("replica: manifest: {e}");
        }
        return 1;
    }
    println!(
        "manifest: {} cases, {} failpoints and {} tests, each named and held",
        m.cases.len(),
        m.failpoints.len(),
        tests.len()
    );
    let (outcomes, bound) = sections(args, &m);
    let failed: Vec<&Outcome> = outcomes.iter().filter(|o| o.failure.is_some()).collect();
    for o in &failed {
        println!(
            "FAILED {}: {}",
            o.name,
            o.failure.as_deref().unwrap_or_default()
        );
    }
    let report = json!({
        "schema": "histor.replica.report.v1",
        "isolated": true,
        "passed": outcomes.len() - failed.len(),
        "failed": failed.iter().map(|o| o.name.clone()).collect::<Vec<_>>(),
        "bound": bound,
    });
    let _ = fs::write(work.join("report.json"), format!("{report:#}\n"));
    if failed.is_empty() {
        println!("replica: every part of the proof passed");
        0
    } else {
        println!("replica: {} part(s) failed", failed.len());
        1
    }
}

/// Why a run cannot start where `path` is its `PATH`: no `git` answers
/// there. A replica integration test returns early without one, as it may
/// anywhere, so the run would count it passed. §FS-acceptance.7 items 6 and 7
pub fn without_git(path: &OsStr) -> Option<&'static str> {
    let answer = (Command::new("git").arg("--version").env("PATH", path)).output();
    match answer.is_ok_and(|o| o.status.success()) {
        true => None,
        false => Some("harness prerequisite failed: git is not on PATH"),
    }
}

/// The proof of [`without_git`] itself: a `PATH` of one empty directory
/// refuses the run, and the run's own, which passed it, does not.
fn a_path_without_git_refuses_the_run() {
    let empty = work_dir(None).unwrap();
    let refused = without_git(empty.as_os_str());
    fs::remove_dir(&empty).unwrap();
    let why = Some("harness prerequisite failed: git is not on PATH");
    assert_eq!(refused, why, "a PATH of one empty directory");
    let own = std::env::var_os("PATH").unwrap_or_default();
    assert_eq!(without_git(&own), None, "the run's own PATH");
}

/// Runs the sections the arguments select: their outcomes, and the bound.
fn sections(args: &Args, m: &Manifest) -> (Vec<Outcome>, Value) {
    let threads = args
        .jobs
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()));
    let mut out = Vec::new();
    if args.runs("tests") {
        let mut jobs: Vec<Job> = (crate::table::TESTS.iter())
            .map(|&(n, f)| (n.to_string(), Box::new(f) as Box<dyn FnOnce() + Send>))
            .collect();
        let name = "a PATH where no git answers refuses the run".to_string();
        jobs.push((name, Box::new(a_path_without_git_refuses_the_run)));
        out.extend(pool::run("test", jobs, threads));
    }
    if args.runs("crash") {
        out.extend(pool::run("crash", crate::crash::jobs(), threads));
    }
    let seed = args.seed.unwrap_or(m.seed);
    if args.runs("kills") {
        let span = args.span.map(std::time::Duration::from_millis);
        let calibrate = move || span.unwrap_or_else(|| crate::kills::calibrate(seed));
        let name = format!("calibrate, seed {seed}");
        if let Some(span) = alone("kill", name, calibrate, &mut out) {
            let count = args.kills.unwrap_or(m.kills);
            let jobs = crate::kills::jobs(count, seed, span);
            out.extend(pool::run("kill", jobs, threads));
        }
    }
    let mut bound = Value::Null;
    if args.runs("bound") {
        let r = args.max_record_bytes.unwrap_or(m.max_record_bytes);
        let o = args.max_object_bytes.unwrap_or(m.max_object_bytes);
        let s = args.session_bytes.unwrap_or(m.session_bytes);
        let name = crate::bound::name(r, o, s);
        let measure = move || crate::bound::measure(r, o, s, seed);
        bound = alone("bound", name, measure, &mut out).unwrap_or_default();
    }
    (out, bound)
}

/// Runs `f` as its section's one job, with nothing beside it: what it
/// returned, or nothing when it failed.
fn alone<T: Send + 'static>(
    section: &str,
    name: String,
    f: impl FnOnce() -> T + Send + 'static,
    out: &mut Vec<Outcome>,
) -> Option<T> {
    let found = Arc::new(Mutex::new(None));
    let into = found.clone();
    let job: Job = (
        name,
        Box::new(move || {
            let value = f();
            *into.lock().unwrap() = Some(value);
        }),
    );
    out.extend(pool::run(section, vec![job], 1));
    let value = found.lock().unwrap().take();
    value
}
