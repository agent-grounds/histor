//! The native verifier, `rhei verify`: looked up in `PATH` before anything
//! is staged, then run on a private copy of the bytes histor holds, copied
//! through one fixed buffer. §FS-keep.6 §FS-verify.2 item 3

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::store::Error;

/// What the native verifier said about an archive. §FS-keep.6
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Native {
    Verified,
    Unsupported(String),
    Failed(String),
}

/// Why an archive went unverified when no verifier is installed.
pub const NOT_INSTALLED: &str = "no native verifier is installed";

/// The search path `execvp` uses when `PATH` is unset.
const DEFAULT_PATH: &str = "/bin:/usr/bin";

/// The installed native verifier: the first executable regular file named
/// `rhei` in `PATH`, searched as `execvp` searches it. Found before any copy
/// is staged, so with none installed nothing is. §FS-verify.2 item 3
pub fn installed() -> Option<PathBuf> {
    find(&std::env::var_os("PATH").unwrap_or_else(|| OsString::from(DEFAULT_PATH)))
}

/// [`installed`] over a given search path; an empty entry is the current
/// directory, as `execvp` reads it.
fn find(path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|d| {
            if d.as_os_str().is_empty() {
                Path::new(".").join("rhei")
            } else {
                d.join("rhei")
            }
        })
        .find(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

fn reason_codes(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                match (k.as_str(), x) {
                    ("reason_code", Value::String(s)) => out.push(s.clone()),
                    _ => reason_codes(x, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| reason_codes(x, out)),
        _ => {}
    }
}

/// Runs `PROGRAM verify TAR --digest DIGEST --json`. A verifier that is gone,
/// refuses the invocation or cannot read the archive is `unsupported`, never
/// verified; any other rejection is a failure. §FS-keep.6 items 2-3
pub fn verify_archive(program: &Path, tar: &Path, digest: &str) -> Native {
    let out = Command::new(program)
        .arg("verify")
        .arg(tar)
        .args(["--digest", digest, "--json"])
        .stdin(Stdio::null())
        .output();
    let out = match out {
        Ok(o) => o,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Native::Unsupported(NOT_INSTALLED.into())
        }
        Err(e) => return Native::Failed(format!("rhei verify: {e}")),
    };
    match out.status.code() {
        Some(0) => Native::Verified,
        Some(2) => Native::Unsupported("the native verifier refused the invocation".into()),
        Some(1) => {
            let mut codes = Vec::new();
            if let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) {
                reason_codes(&v, &mut codes);
            }
            if !codes.is_empty() && codes.iter().all(|c| c == "archive_unreadable") {
                Native::Unsupported("the native verifier cannot read this archive".into())
            } else {
                codes.sort();
                codes.dedup();
                let mut d = "rhei verify rejected the archive".to_string();
                if !codes.is_empty() {
                    d = format!("{d}: {}", codes.join(" "));
                }
                Native::Failed(d)
            }
        }
        _ => Native::Failed("rhei verify ended abnormally".into()),
    }
}

/// Runs `program` on a private copy of what `src` yields, copied through one
/// fixed buffer as `name` into a fresh directory under `parent` and removed
/// afterwards. The verdict is about exactly those bytes, never a file swapped
/// in on a live path, and an archive of any size is staged without being
/// held. §FS-keep.6 item 2 §FS-verify.2 item 3 §FS-append.1 step 4
pub fn verify_copy(
    program: &Path,
    parent: &Path,
    name: &OsStr,
    src: &mut impl Read,
    digest: &str,
) -> Result<Native, Error> {
    struct Staged(PathBuf);
    impl Drop for Staged {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let failed = |e| Error::io("stage archive", e);
    let tag = crate::store::random_hex(8)?;
    let dir = Staged(parent.join(format!("histor-verify-{tag}")));
    fs::create_dir_all(&dir.0).map_err(failed)?;
    let copy = dir.0.join(name);
    let mut f = fs::File::create(&copy).map_err(failed)?;
    io::copy(src, &mut f).map_err(failed)?;
    drop(f);
    Ok(verify_archive(program, &copy, digest))
}

/// [`verify_copy`] of `bytes` by the installed verifier. With none installed
/// it is `unsupported` and nothing is staged. §FS-keep.6 items 2-3
pub fn verify_staged(
    parent: &Path,
    name: &OsStr,
    bytes: &[u8],
    digest: &str,
) -> Result<Native, Error> {
    match installed() {
        None => Ok(Native::Unsupported(NOT_INSTALLED.into())),
        Some(program) => verify_copy(&program, parent, name, &mut &bytes[..], digest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::testing::TempDir;

    fn script(dir: &Path, name: &str, body: &str, mode: u32) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
        p
    }

    /// The first executable regular file wins; a plain file or a directory
    /// named `rhei` is passed over. §FS-verify.2 item 3
    #[test]
    fn the_lookup_finds_the_first_executable_rhei() {
        let t = TempDir::new("native-find");
        let (plain, dir, first, second) = (
            t.0.join("plain"),
            t.0.join("dir"),
            t.0.join("first"),
            t.0.join("second"),
        );
        script(&plain, "rhei", "exit 0", 0o644);
        fs::create_dir_all(dir.join("rhei")).unwrap();
        let want = script(&first, "rhei", "exit 0", 0o755);
        script(&second, "rhei", "exit 0", 0o755);
        let path =
            std::env::join_paths([&plain, &dir, &t.0.join("absent"), &first, &second]).unwrap();
        assert_eq!(find(&path), Some(want));
        let none = std::env::join_paths([&plain, &dir]).unwrap();
        assert_eq!(find(&none), None);
    }

    /// The copy the verifier reads is every byte of the stream, and nothing
    /// of it stays. §FS-keep.6 item 2
    #[test]
    fn the_verifier_reads_a_streamed_copy_that_is_then_removed() {
        let t = TempDir::new("native-copy");
        let seen = t.0.join("seen");
        let program = script(
            &t.0.join("bin"),
            "rhei",
            &format!("wc -c < \"$2\" > '{}'", seen.display()),
            0o755,
        );
        let bytes = vec![7u8; 300 * 1024];
        let parent = t.0.join("stage");
        let r = verify_copy(&program, &parent, OsStr::new("a.tar"), &mut &bytes[..], "d");
        assert_eq!(r.unwrap(), Native::Verified);
        let n: usize = fs::read_to_string(&seen).unwrap().trim().parse().unwrap();
        assert_eq!(n, bytes.len());
        assert_eq!(
            fs::read_dir(&parent).unwrap().count(),
            0,
            "the copy is removed"
        );
        let gone = verify_archive(&t.0.join("absent"), &parent, "d");
        assert_eq!(gone, Native::Unsupported(NOT_INSTALLED.into()));
    }
}
