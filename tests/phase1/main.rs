//! The phase-1 acceptance proof: an isolated runner over synthetic fixture
//! packs, with every expected response frozen and pinned. §FS-acceptance.3
//! §FS-acceptance.4 §FS-acceptance.5 §FS-acceptance.6
//!
//! ```text
//! cargo test --test phase1 -- --manifest fixtures/phase1/manifest.json [--only NAME]... [--bless]
//! ```
//!
//! The outer process finds a wrapper and re-runs itself inside it with
//! `--inside`; the inner process checks its isolation and the manifest, then
//! runs the checks and compares each transcript with its golden under
//! `fixtures/phase1/expected/`. `--bless` rewrites the goldens and the
//! manifest from an isolated run; the diff is the reviewable change.

mod checks;
mod custody;
mod harness;
mod isolate;
mod manifest;
mod packs;
mod store;

use std::fs;
use std::path::{Path, PathBuf};

use harness::Ctx;

/// The work directory; one proof runs at a time on a machine.
const WORK: &str = "/tmp/histor-phase1";

struct Args {
    manifest: Option<PathBuf>,
    inside: Option<PathBuf>,
    bless: bool,
    only: Vec<String>,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        manifest: None,
        inside: None,
        bless: false,
        only: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--manifest" => a.manifest = it.next().map(PathBuf::from),
            "--inside" => a.inside = it.next().map(PathBuf::from),
            "--only" => a.only.push(it.next().ok_or("--only needs a check name")?),
            "--bless" => a.bless = true,
            _ => return Err(format!("unknown argument {x:?}")),
        }
    }
    if a.manifest.is_none() {
        return Err("--manifest fixtures/phase1/manifest.json is required".into());
    }
    for o in &a.only {
        if !checks::CHECKS.iter().any(|(n, _)| n == o) {
            return Err(format!("no check is named {o:?}"));
        }
    }
    Ok(a)
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn main() {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("phase1: {e}");
            std::process::exit(2);
        }
    };
    let code = match &args.inside {
        Some(work) => inside(&args, work),
        None => outer(&args),
    };
    std::process::exit(code);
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
            eprintln!("phase1: the manifest: {e}");
            return 2;
        }
    };
    // One fixed path: pack files that name their own location hash the same
    // on every run, so the goldens' order does not depend on where it ran.
    let work = PathBuf::from(WORK);
    let _ = fs::remove_dir_all(&work);
    for d in ["home", "tmp", "xdg"] {
        fs::create_dir_all(work.join(d)).unwrap();
    }
    let exe = std::env::current_exe().unwrap();
    let histor = PathBuf::from(env!("CARGO_BIN_EXE_histor"));
    let repo = repo();
    let mut ro = vec![
        exe.parent().unwrap().to_path_buf(),
        histor.parent().unwrap().to_path_buf(),
    ];
    let mut rw = vec![work.clone()];
    if args.bless {
        rw.push(repo.join("fixtures/phase1"))
    }
    ro.insert(0, repo.clone());
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h != Path::new("/"));
    let binds = isolate::Binds {
        home,
        read_only: ro,
        writable: rw,
    };
    let mut inner: Vec<String> = vec![
        "--inside".into(),
        work.to_string_lossy().into(),
        "--manifest".into(),
        manifest.to_string_lossy().into(),
    ];
    if args.bless {
        inner.push("--bless".into());
    }
    for o in &args.only {
        inner.extend(["--only".into(), o.clone()]);
    }
    eprintln!("phase1: isolated with {}", w.name());
    let status = isolate::command(w, &binds, &work, &exe, &inner).status();
    let code = status.map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    if code == 0 {
        let _ = fs::remove_dir_all(&work);
    } else {
        eprintln!("phase1: the work directory is kept at {}", work.display());
    }
    code
}

/// Inside the wrapper: isolation, the manifest, then every check.
fn inside(args: &Args, work: &Path) -> i32 {
    if let Err(e) = isolate::verify_inside(work) {
        eprintln!("{}", isolate::UNAVAILABLE);
        eprintln!("phase1: {e}");
        return 1;
    }
    let repo = repo();
    let fixtures = repo.join("fixtures/phase1");
    let manifest_path = args.manifest.clone().unwrap();
    let probe = work.join("git-probe");
    if !args.bless {
        let m: serde_json::Value = match fs::read(&manifest_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
        {
            Some(m) => m,
            None => {
                eprintln!("phase1: the manifest is not readable JSON");
                return 1;
            }
        };
        let errs = manifest::verify(&m, &repo, &fixtures, &probe);
        if !errs.is_empty() {
            for e in errs {
                eprintln!("phase1: manifest: {e}");
            }
            return 1;
        }
        println!("manifest: every pin matches");
    }
    let histor = PathBuf::from(env!("CARGO_BIN_EXE_histor"));
    let expected = fixtures.join("expected");
    let actual = work.join("actual");
    fs::create_dir_all(&actual).unwrap();
    let mut failed = 0;
    for (name, f) in checks::CHECKS {
        if !args.only.is_empty() && !args.only.iter().any(|o| o == name) {
            continue;
        }
        let mut ctx = Ctx::new(&work.join("checks"), name, &histor, &fixtures);
        f(&mut ctx);
        let (text, fails) = ctx.finish();
        fs::write(actual.join(format!("{name}.txt")), &text).unwrap();
        let golden = expected.join(format!("{name}.txt"));
        let mut problems = fails;
        if args.bless {
            fs::create_dir_all(&expected).unwrap();
            fs::write(&golden, &text).unwrap();
        } else {
            match fs::read_to_string(&golden) {
                Ok(g) if g == text => {}
                Ok(g) => problems.push(first_difference(&g, &text)),
                Err(_) => problems.push("no golden".into()),
            }
        }
        if problems.is_empty() {
            println!("check {name} ... ok");
        } else {
            failed += 1;
            println!("check {name} ... FAILED");
            for p in problems {
                println!("    {p}");
            }
        }
    }
    if args.bless {
        manifest::write(&manifest_path, &repo, &fixtures, &probe);
        println!("blessed: the goldens and the manifest were rewritten");
    }
    if failed > 0 {
        println!(
            "phase1: {failed} check(s) failed; transcripts in {}",
            actual.display()
        );
        1
    } else {
        println!("phase1: every check passed");
        0
    }
}

fn first_difference(golden: &str, actual: &str) -> String {
    let (g, a): (Vec<&str>, Vec<&str>) = (golden.lines().collect(), actual.lines().collect());
    let n = g.iter().zip(&a).take_while(|(x, y)| x == y).count();
    format!(
        "differs from its golden at line {}: expected {:?}, got {:?}",
        n + 1,
        g.get(n).copied().unwrap_or("<end>"),
        a.get(n).copied().unwrap_or("<end>")
    )
}
