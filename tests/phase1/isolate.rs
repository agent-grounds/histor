//! The isolation prerequisite. The runner tries `unshare`, then `bwrap`, and
//! otherwise fails with `harness prerequisite failed: isolation unavailable`;
//! there is no non-strict mode. §FS-acceptance.4 §DF-isolated-proof
//!
//! Inside, the runner checks for itself that it has no network and the fixed
//! environment, so calling the inner mode directly cannot pass unisolated.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const UNAVAILABLE: &str = "harness prerequisite failed: isolation unavailable";

/// The fixed environment every check runs under, besides the paths.
pub const FIXED_ENV: [(&str, &str); 6] = [
    ("TZ", "UTC"),
    ("LC_ALL", "C"),
    ("LANG", "C"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("PATH", "/usr/local/bin:/usr/bin:/bin"),
];

#[derive(Clone, Copy, Debug)]
pub enum Wrapper {
    Unshare,
    Bwrap,
}

impl Wrapper {
    pub fn name(self) -> &'static str {
        match self {
            Wrapper::Unshare => "unshare",
            Wrapper::Bwrap => "bwrap",
        }
    }
}

fn works(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

const UNSHARE: [&str; 4] = ["--user", "--map-current-user", "--net", "--"];

/// The first wrapper that can start a process without a network.
pub fn detect() -> Option<Wrapper> {
    let mut probe: Vec<&str> = UNSHARE.to_vec();
    probe.push("true");
    if works("unshare", &probe) {
        return Some(Wrapper::Unshare);
    }
    if works(
        "bwrap",
        &["--unshare-net", "--dev-bind", "/", "/", "--", "true"],
    ) {
        return Some(Wrapper::Bwrap);
    }
    None
}

/// The paths a wrapped run sees besides the root: `bwrap` also hides the
/// real home behind an empty tmpfs and lays these back over it.
pub struct Binds {
    pub home: Option<PathBuf>,
    pub read_only: Vec<PathBuf>,
    pub writable: Vec<PathBuf>,
}

/// The command that runs `exe args` under the wrapper, with a cleared
/// environment: the fixed variables, and homes inside `work`.
pub fn command(w: Wrapper, binds: &Binds, work: &Path, exe: &Path, args: &[String]) -> Command {
    let mut cmd = match w {
        Wrapper::Unshare => {
            let mut c = Command::new("unshare");
            c.args(UNSHARE);
            c
        }
        Wrapper::Bwrap => {
            let mut c = Command::new("bwrap");
            c.args(["--die-with-parent", "--unshare-net", "--dev-bind", "/", "/"]);
            if let Some(h) = &binds.home {
                c.arg("--tmpfs").arg(h);
            }
            for p in &binds.read_only {
                c.arg("--ro-bind").arg(p).arg(p);
            }
            for p in &binds.writable {
                c.arg("--bind").arg(p).arg(p);
            }
            c.arg("--");
            c
        }
    };
    cmd.arg(exe).args(args).env_clear();
    for (k, v) in FIXED_ENV {
        cmd.env(k, v);
    }
    let x = work.join("xdg");
    cmd.env("HOME", work.join("home"))
        .env("XDG_CONFIG_HOME", x.join("config"))
        .env("XDG_DATA_HOME", x.join("data"))
        .env("XDG_CACHE_HOME", x.join("cache"))
        .env("XDG_STATE_HOME", x.join("state"))
        .env("TMPDIR", work.join("tmp"))
        .env("HISTOR_PHASE1_WRAPPER", w.name());
    cmd
}

/// Inside the wrapper: no interface but loopback, and the fixed environment.
pub fn verify_inside(work: &Path) -> Result<(), String> {
    let dev =
        std::fs::read_to_string("/proc/net/dev").map_err(|e| format!("/proc/net/dev: {e}"))?;
    let other: Vec<&str> = dev
        .lines()
        .skip(2)
        .filter_map(|l| l.split(':').next())
        .map(str::trim)
        .filter(|n| *n != "lo")
        .collect();
    if !other.is_empty() {
        return Err(format!("network interfaces are visible: {other:?}"));
    }
    for (k, v) in FIXED_ENV {
        if std::env::var(k).as_deref() != Ok(v) {
            return Err(format!("{k} is not {v}"));
        }
    }
    if std::env::var_os("HOME").map(PathBuf::from) != Some(work.join("home")) {
        return Err("HOME is not the isolated home".into());
    }
    if std::env::var_os("HISTOR_PHASE1_WRAPPER").is_none() {
        return Err("not started by the runner's wrapper".into());
    }
    Ok(())
}
