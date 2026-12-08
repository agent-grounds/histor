//! The native verifier, `rhei verify`, run on a private copy of the bytes
//! histor holds. §FS-keep.6 §FS-verify.2 item 3

use std::fs;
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

/// Runs `rhei verify TAR --digest DIGEST --json`. No verifier installed, a
/// verifier that refuses the invocation, or one that cannot read the archive
/// is `unsupported`, never verified; any other rejection is a failure.
/// §FS-keep.6 items 2-3
pub fn verify_archive(tar: &Path, digest: &str) -> Native {
    let out = Command::new("rhei")
        .arg("verify")
        .arg(tar)
        .args(["--digest", digest, "--json"])
        .stdin(Stdio::null())
        .output();
    let out = match out {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Native::Unsupported("no native verifier is installed".into())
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

/// Runs the native verifier on a private copy of `bytes`, staged as `name` in
/// a fresh directory under `parent` and removed afterwards, so the verdict is
/// about exactly those bytes and never a file swapped in on a live path.
/// §FS-keep.6 item 2 §FS-verify.2 item 3
pub fn verify_staged(
    parent: &Path,
    name: &std::ffi::OsStr,
    bytes: &[u8],
    digest: &str,
) -> Result<Native, Error> {
    struct Staged(PathBuf);
    impl Drop for Staged {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let io = |e| Error::io("stage archive", e);
    let tag = crate::store::random_hex(8)?;
    let dir = Staged(parent.join(format!("histor-verify-{tag}")));
    fs::create_dir_all(&dir.0).map_err(io)?;
    let copy = dir.0.join(name);
    fs::write(&copy, bytes).map_err(io)?;
    Ok(verify_archive(&copy, digest))
}
