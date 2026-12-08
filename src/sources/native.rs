//! The native verifier, `rhei verify`: looked up in `PATH` before anything
//! is staged, then run on a private copy of the bytes histor holds, copied
//! through one fixed buffer. §FS-keep.6 §FS-verify.2 item 3

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

use crate::store::Error;

/// What the native verifier said about an archive. §FS-keep.6
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Native {
    Verified,
    Unsupported(String),
    Failed(String),
    /// A verifier was found but none of its paths started, so nothing read
    /// the archive: never a rejection. §FS-verify.2 item 3
    NotStarted(String),
}

/// Why an archive went unverified when no verifier is installed.
pub const NOT_INSTALLED: &str = "no native verifier is installed";

/// Why an archive went unverified when no verifier found could be started.
pub const NOT_STARTED: &str = "no native verifier could be started";

/// The search path `execvp` uses when `PATH` is unset.
const DEFAULT_PATH: &str = "/bin:/usr/bin";

/// The installed native verifier: every regular file named `rhei` in `PATH`
/// with an execute bit, in search order. Each is tried in turn until one
/// starts, so one this user cannot run, or one the kernel cannot execute, is
/// passed over for the next, and only these paths are ever run.
/// §FS-verify.2 item 3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verifier(Vec<PathBuf>);

/// The installed native verifier, found before any copy is staged, so with
/// none installed nothing is. §FS-verify.2 item 3
pub fn installed() -> Option<Verifier> {
    find(&std::env::var_os("PATH").unwrap_or_else(|| OsString::from(DEFAULT_PATH)))
}

/// [`installed`] over a given search path; an empty entry is the current
/// directory, as `execvp` reads it.
fn find(path: &OsStr) -> Option<Verifier> {
    let found: Vec<PathBuf> = std::env::split_paths(path)
        .map(|d| {
            if d.as_os_str().is_empty() {
                Path::new(".").join("rhei")
            } else {
                d.join("rhei")
            }
        })
        .filter(|p| {
            fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .collect();
    (!found.is_empty()).then_some(Verifier(found))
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

/// Runs `PROGRAM verify TAR --digest DIGEST --json` with the first of the
/// verifier's paths that starts, passing over every one that does not: gone
/// since it was found, not this user's to run, or not a program the kernel
/// executes, since a file with no `#!` line is never handed to `/bin/sh`.
/// With all of them gone it is `unsupported` as no verifier at all; with
/// none started otherwise it is `NotStarted`, naming the first other reason.
/// A verifier that refuses the invocation or cannot read the archive is
/// `unsupported`, never verified; any other rejection is a failure.
/// §FS-keep.6 items 2-3 §FS-verify.2 item 3
pub fn verify_archive(verifier: &Verifier, tar: &Path, digest: &str) -> Native {
    let mut why = None;
    for program in &verifier.0 {
        let out = Command::new(program)
            .arg("verify")
            .arg(tar)
            .args(["--digest", digest, "--json"])
            .stdin(Stdio::null())
            .output();
        match out {
            Ok(o) => return judge(o),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                why.get_or_insert(e);
            }
        }
    }
    match why {
        Some(e) => Native::NotStarted(format!("{NOT_STARTED}: {e}")),
        None => Native::Unsupported(NOT_INSTALLED.into()),
    }
}

/// The verdict of a verifier that ran. §FS-keep.6 items 2-3
fn judge(out: Output) -> Native {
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

/// Runs the verifier on a private copy of what `src` yields, copied through
/// one fixed buffer as `name` into a fresh directory under `parent` and
/// removed afterwards. The directory is new and only its owner's (0700), and
/// so is the copy (0600), so no other user reads the bytes, nor one left
/// behind by a killed run. The verdict is about exactly those bytes, never a
/// file swapped in on a live path, and an archive of any size is staged
/// without being held. §FS-keep.6 item 2 §FS-verify.2 item 3
/// §FS-append.1 step 4
pub fn verify_copy(
    verifier: &Verifier,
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
    fs::create_dir_all(parent).map_err(failed)?;
    let dir = parent.join(format!("histor-verify-{tag}"));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(failed)?;
    let dir = Staged(dir);
    let copy = dir.0.join(name);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&copy)
        .map_err(failed)?;
    io::copy(src, &mut f).map_err(failed)?;
    drop(f);
    Ok(verify_archive(verifier, &copy, digest))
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
        Some(v) => verify_copy(&v, parent, name, &mut &bytes[..], digest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::testing::TempDir;

    /// Writes `text` as `path` with `mode` through a child shell, so this
    /// process never holds it open for writing: a child another test thread
    /// forks meanwhile cannot inherit that descriptor and fail the file's
    /// exec `ETXTBSY` until it execs itself (#60).
    fn write(path: &Path, text: &str, mode: u32) {
        use std::io::Write;
        let mut sh = Command::new("/bin/sh")
            .args(["-c", "cat > \"$1\" && chmod \"$2\" \"$1\"", "sh"])
            .arg(path)
            .arg(format!("{mode:o}"))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        sh.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        assert!(sh.wait().unwrap().success(), "writing {path:?}");
    }

    fn script(dir: &Path, name: &str, body: &str, mode: u32) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        write(&p, &format!("#!/bin/sh\n{body}\n"), mode);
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
        let other = second.join("rhei");
        assert_eq!(find(&path), Some(Verifier(vec![want, other])));
        let none = std::env::join_paths([&plain, &dir]).unwrap();
        assert_eq!(find(&none), None);
    }

    /// A `rhei` this user may not run, one the kernel cannot execute, or one
    /// that is gone by the time it is started is passed over for the next;
    /// with none started, all gone is no verifier at all, and otherwise it is
    /// not started, naming why, never a rejection. §FS-verify.2 item 3
    #[test]
    fn a_verifier_that_does_not_start_is_passed_over() {
        let t = TempDir::new("native-start");
        // Its owner may not run it, though others may.
        let denied = script(&t.0.join("denied"), "rhei", "exit 1", 0o655);
        let gone = script(&t.0.join("gone"), "rhei", "exit 1", 0o755);
        write(&gone, "#!/nonexistent/interpreter\n", 0o755);
        // No `#!` line: `execvp` would run it through `/bin/sh`.
        let bare = script(&t.0.join("bare"), "rhei", "", 0o755);
        write(&bare, "exit 0\n", 0o755);
        let works = script(&t.0.join("works"), "rhei", "exit 0", 0o755);
        let tar = t.0.join("a.tar");
        let run = |paths: &[&PathBuf]| {
            let v = Verifier(paths.iter().map(|p| p.to_path_buf()).collect());
            verify_archive(&v, &tar, "d")
        };
        let not_started = |n: &Native, why: &str| {
            let want = format!("{NOT_STARTED}: {why}");
            assert!(
                matches!(n, Native::NotStarted(d) if d.starts_with(&want)),
                "{n:?}"
            );
        };
        assert_eq!(run(&[&gone, &works]), Native::Verified);
        assert_eq!(run(&[&gone]), Native::Unsupported(NOT_INSTALLED.into()));
        assert_eq!(run(&[&bare, &gone, &works]), Native::Verified);
        not_started(&run(&[&gone, &bare]), "Exec format error");
        // A superuser may run any file with an execute bit.
        if Command::new(&denied).status().is_err() {
            assert_eq!(run(&[&denied, &gone, &works]), Native::Verified);
            not_started(&run(&[&denied, &gone]), "Permission denied");
            not_started(&run(&[&denied, &bare]), "Permission denied");
        }
    }

    /// The copy the verifier reads is every byte of the stream, in a new
    /// directory and a file only their owner may read, and nothing of it
    /// stays. §FS-keep.6 item 2
    #[test]
    fn the_verifier_reads_a_streamed_copy_that_is_then_removed() {
        let t = TempDir::new("native-copy");
        let seen = t.0.join("seen");
        let program = script(
            &t.0.join("bin"),
            "rhei",
            &format!(
                "{{ wc -c < \"$2\"; stat -c %a \"$(dirname \"$2\")\" \"$2\"; }} > '{}'",
                seen.display()
            ),
            0o755,
        );
        let v = Verifier(vec![program]);
        let bytes = vec![7u8; 300 * 1024];
        let parent = t.0.join("stage");
        let r = verify_copy(&v, &parent, OsStr::new("a.tar"), &mut &bytes[..], "d");
        assert_eq!(r.unwrap(), Native::Verified);
        let seen = fs::read_to_string(&seen).unwrap();
        let want = format!("{}\n700\n600\n", bytes.len());
        assert_eq!(seen, want);
        assert_eq!(
            fs::read_dir(&parent).unwrap().count(),
            0,
            "the copy is removed"
        );
        let gone = verify_archive(&Verifier(vec![t.0.join("absent")]), &parent, "d");
        assert_eq!(gone, Native::Unsupported(NOT_INSTALLED.into()));
    }
}
