//! The pinned verifier runner every signed statement shares: a witness
//! checkpoint, an epoch control record, an acknowledgement and a resume
//! record. §AR-witness item 3
//!
//! A verifier is pinned as `<program>@sha256:<64hex>`. It runs with the
//! statement's path as its one argument, no shell and no input, and finds
//! the signature beside it at that path plus `.sig`. §FS-witness.4
//! §FS-replica.2 item 4

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::model::ids::{hex, is_lower_hex};

/// The environment a verifier runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Env {
    /// The caller's: on the origin, where it is the owner's.
    Inherited,
    /// None but `PATH=/usr/bin:/bin`: at home, where a session's
    /// environment is partly the peer's. §FS-replica.2 item 4
    Fixed,
}

/// The one variable a verifier home runs gets.
const FIXED_PATH: &str = "/usr/bin:/bin";

/// What came of a pinned verifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
    /// Not pinned, not an absolute path, bytes other than its pin, or a
    /// program that could not be started: it never ran, so the statement is
    /// not authenticated and its signature has not failed.
    /// §DF-verifier-not-run
    NotRun,
    /// It ran and ended other than with exit 0: the signature failed.
    Rejected,
    /// It ran and exited 0: the statement is authenticated.
    Accepted,
}

/// Whether `pin` has the form `<program>@sha256:<64 lowercase hex>`, with a
/// program named at all. Whether that program runs is [`run`]'s judgement.
/// §FS-replica.2 item 4
pub fn well_formed(pin: &str) -> bool {
    pin.rsplit_once("@sha256:")
        .is_some_and(|(program, digest)| {
            !program.is_empty() && digest.len() == 64 && is_lower_hex(digest)
        })
}

/// Runs the pinned verifier `<program>@sha256:<64hex>` with `file` as its
/// one argument, no shell and no input, its output discarded, in `env`.
/// `<program>` must be an absolute path, so the file hashed is the file
/// run: a bare name is never searched in `PATH`. A pin mismatch, or a
/// program that cannot be started, never ran; exit 0 authenticates, and
/// any other end of a program that ran rejects. §FS-witness.4
/// §DF-verifier-path §DF-verifier-not-run §FS-replica.2 item 4
pub fn run(verifier: &str, file: &Path, env: Env) -> Auth {
    let Some((program, pin)) = verifier.rsplit_once("@sha256:") else {
        return Auth::NotRun;
    };
    let program = Path::new(program);
    if !program.is_absolute() {
        return Auth::NotRun;
    }
    let Ok(bytes) = std::fs::read(program) else {
        return Auth::NotRun;
    };
    if hex(&Sha256::digest(&bytes)) != pin {
        return Auth::NotRun;
    }
    let mut cmd = std::process::Command::new(program);
    if env == Env::Fixed {
        cmd.env_clear().env("PATH", FIXED_PATH);
    }
    let status = cmd
        .arg(file)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match status {
        Ok(s) if s.success() => Auth::Accepted,
        Ok(_) => Auth::Rejected,
        Err(_) => Auth::NotRun,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin_of(program: &str) -> String {
        let bytes = std::fs::read(program).unwrap();
        format!("{program}@sha256:{}", hex(&Sha256::digest(&bytes)))
    }

    /// §FS-witness.4: a program that ran decides by its exit; one that is
    /// not absolute, not its pin or absent never ran. No script is written,
    /// so no test races an exec against its own write.
    #[test]
    fn a_verifier_decides_by_its_exit_only_when_it_ran() {
        let file = Path::new("/dev/null");
        let run = |v: &str, f: &Path| run(v, f, Env::Inherited);
        assert_eq!(run(&pin_of("/bin/true"), file), Auth::Accepted);
        assert_eq!(run(&pin_of("/bin/false"), file), Auth::Rejected);
        let other = format!("/bin/true@sha256:{}", "0".repeat(64));
        assert_eq!(run(&other, file), Auth::NotRun, "bytes other than the pin");
        let bare = format!("true@sha256:{}", "0".repeat(64));
        assert_eq!(
            run(&bare, file),
            Auth::NotRun,
            "a bare name is not searched"
        );
        assert_eq!(run("/bin/true", file), Auth::NotRun, "no pin");
        let absent = format!("/nonexistent/verifier@sha256:{}", "0".repeat(64));
        assert_eq!(run(&absent, file), Auth::NotRun);
    }

    /// §FS-replica.2 item 4: a verifier home runs sees `PATH` and nothing
    /// else of the environment. `printenv NAME` exits 0 only when `NAME` is
    /// set, so no script is written.
    #[test]
    fn a_fixed_environment_is_path_alone() {
        let printenv = pin_of("/usr/bin/printenv");
        let set = |name: &str, env: Env| run(&printenv, Path::new(name), env) == Auth::Accepted;
        assert!(set("PATH", Env::Fixed));
        assert!(!set("HOME", Env::Fixed) && !set("CARGO_MANIFEST_DIR", Env::Fixed));
        assert!(std::env::var_os("CARGO_MANIFEST_DIR")
            .is_none_or(|_| set("CARGO_MANIFEST_DIR", Env::Inherited)));
    }

    /// §FS-replica.2 item 4: the form, not the program's presence.
    #[test]
    fn a_pin_is_a_program_and_sixty_four_lowercase_hex() {
        let h = "a".repeat(64);
        assert!(well_formed(&format!("/usr/libexec/v@sha256:{h}")));
        assert!(well_formed(&format!("relative@sha256:{h}")));
        assert!(!well_formed(&format!("@sha256:{h}")));
        assert!(!well_formed(&format!("/v@sha256:{}", "A".repeat(64))));
        assert!(!well_formed(&format!("/v@sha256:{}", "a".repeat(63))));
        assert!(!well_formed("/v"));
    }
}
