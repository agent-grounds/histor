//! One runner for every git call: system and global config ignored, replace
//! objects and grafts off, `LC_ALL=C`, an argument vector and never a shell.
//! §AR-git §FS-trace.8

use std::path::Path;
use std::process::{Command, Stdio};

/// Runs `git -C dir args...` in the controlled environment and returns its
/// stdout, or a detail naming the failure.
pub fn run(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_GRAFT_FILE", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

/// The object format of a readable checkout, `sha1` or `sha256`.
pub fn object_format(dir: &Path) -> Result<String, String> {
    let out = run(dir, &["rev-parse", "--show-object-format"])?;
    let format = String::from_utf8_lossy(&out).trim().to_string();
    match format.as_str() {
        "sha1" | "sha256" => Ok(format),
        _ => Err(format!("unknown object format {format:?}")),
    }
}
