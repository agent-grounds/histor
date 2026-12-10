//! One runner for every git call: system, global and environment config
//! ignored, replace objects, grafts and lazy fetches off, `LC_ALL=C`, an
//! argument vector and never a shell. One read alone takes the calling git's
//! configuration: the comment string a hook must read as that git does.
//! §AR-git §FS-trace.8 §DF-blame-defaults §DF-hook-comment-string

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// The controlled `git -C dir` command, with the variables a calling hook
/// may have set cleared, so `dir` alone selects the repository.
fn command(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_GRAFT_FILE", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        // A partial clone would fetch a missing object from its promisor
        // remote; histor never fetches. §FS-cli.2 item 3
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("LC_ALL", "C");
    // Configuration a caller injects, as `git -c` does. §FS-trace.8 item 3
    for v in REPOSITORY
        .iter()
        .chain(&["GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT"])
    {
        cmd.env_remove(v);
    }
    // A pathspec means what histor wrote: no caller's switch turns its
    // magic off or its matching glob or caseless. §FS-workspace.2 item 1
    for v in [
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        cmd.env_remove(v);
    }
    cmd
}

/// The variables a calling hook may have set that select another
/// repository, index or object store than `dir`'s.
const REPOSITORY: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

fn finish<S: AsRef<OsStr>>(args: &[S], out: std::process::Output) -> Result<Vec<u8>, String> {
    if !out.status.success() {
        let args: Vec<_> = args.iter().map(|a| a.as_ref().to_string_lossy()).collect();
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

/// Runs `git -C dir args...` in the controlled environment and returns its
/// stdout, or a detail naming the failure.
pub fn run(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    run_os(dir, args)
}

/// [`run`] with arguments that need not be UTF-8, such as a path.
pub fn run_os<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<Vec<u8>, String> {
    let out = command(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    finish(args, out)
}

/// `git -C dir args...` with the configuration the calling git reads, its
/// system, global and `git -c` values kept, and only the variables that
/// select another repository cleared. Only the comment string a commit-msg
/// hook reads goes through it. §FS-hook.1 item 2 §DF-hook-comment-string
pub fn run_as_caller(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    for v in REPOSITORY {
        cmd.env_remove(v);
    }
    let out = cmd
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    finish(args, out)
}

/// [`run`], with `input` on the command's stdin.
pub fn run_input(dir: &Path, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = command(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git: {e}"))?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let input = input.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let out = child.wait_with_output().map_err(|e| format!("git: {e}"))?;
    let _ = writer.join();
    finish(args, out)
}

/// The trimmed text of [`run`]'s stdout.
pub fn text(dir: &Path, args: &[&str]) -> Result<String, String> {
    run(dir, args).map(|o| String::from_utf8_lossy(&o).trim().to_string())
}

/// The object format of a readable checkout, `sha1` or `sha256`.
pub fn object_format(dir: &Path) -> Result<String, String> {
    let format = text(dir, &["rev-parse", "--show-object-format"])?;
    match format.as_str() {
        "sha1" | "sha256" => Ok(format),
        _ => Err(format!("unknown object format {format:?}")),
    }
}
