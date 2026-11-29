//! One runner for every git call: system, global and environment config
//! ignored, replace objects, grafts and lazy fetches off, `LC_ALL=C`, an
//! argument vector and never a shell.
//! §AR-git §FS-trace.8 §DF-blame-defaults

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
    for v in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_NAMESPACE",
        "GIT_PREFIX",
        // Configuration a caller injects, as `git -c` does. §FS-trace.8 item 3
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
    ] {
        cmd.env_remove(v);
    }
    cmd
}

fn finish(args: &[&str], out: std::process::Output) -> Result<Vec<u8>, String> {
    if !out.status.success() {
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
    let out = command(dir)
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
