//! What verify does with a held archive's native verifier (§FS-verify.2
//! item 3), which at a home a sender's archives meet: looked up before any
//! copy is staged, an archive no verifier was shown reported unchecked, and
//! an object whose bytes changed while it ran refusing verify.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

use crate::common::*;
use crate::verify_objects::{capture_of, codes};

/// A `rhei` in `dir/<name>` running `body`, with `mode`, written through a
/// child shell so no child of another test thread fails its exec (#60).
pub fn rhei(dir: &Path, name: &str, body: &str, mode: u32) -> PathBuf {
    let bin = dir.join(name);
    fs::create_dir_all(&bin).unwrap();
    let p = bin.join("rhei");
    executable(&p, &format!("#!/bin/sh\n{body}\n"));
    fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    bin
}

/// A `rhei` that records the size of the copy it was given and accepts it.
pub fn counting_rhei(dir: &Path, seen: &Path) -> PathBuf {
    let body = format!("wc -c < \"$2\" > '{}'", seen.display());
    rhei(dir, "bin", &body, 0o755)
}

/// A `rhei` that rejects every archive.
fn rejecting_rhei(dir: &Path) -> PathBuf {
    let body = "echo '{\"reason_code\":\"digest_mismatch\"}'; exit 1";
    rhei(dir, "rejecting", body, 0o755)
}

/// §FS-verify.2 item 3 §FS-verify.3: with no native verifier installed,
/// each held archive is `external_dependency_unchecked` and no copy is
/// staged: the staging parent is never even created. With one installed,
/// it reads the copy and adds no finding.
#[test]
fn a_missing_verifier_is_unchecked_and_stages_nothing() {
    let env = Env::new("no-rhei");
    let vault = env.init("demo");
    let tar = b"synthetic archive bytes\n";
    let a = put_object(&vault, tar);
    let rec = capture_of(&vault, &[(&a, "archive", "run-1.tar", tar.len())], "c");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let stage = env.dir.join("stage");
    let empty = env.dir.join("empty-bin");
    fs::create_dir_all(&empty).unwrap();
    let verify = |path: &str| {
        let env_vars = [("PATH", path), ("TMPDIR", stage.to_str().unwrap())];
        env.histor_with(&["verify", "--json"], &env_vars)
    };

    let r = verify(empty.to_str().unwrap());
    let doc = r.json();
    assert_eq!((r.code, doc["status"].as_str()), (0, Some("ok")), "{doc}");
    assert_eq!(codes(&doc), vec!["external_dependency_unchecked"]);
    let f = &doc["findings"][0];
    assert_eq!((&f["record"], &f["object"]), (&json!(rec), &json!(a)));
    assert!(!stage.exists(), "nothing was staged");

    let seen = env.dir.join("seen");
    let bin = counting_rhei(&env.dir, &seen);
    let r = verify(&format!("{}:/usr/bin:/bin", bin.display()));
    assert_eq!((r.code, codes(&r.json())), (0, Vec::<String>::new()));
    assert_eq!(
        fs::read_to_string(&seen).unwrap().trim(),
        tar.len().to_string()
    );
    assert_eq!(
        fs::read_dir(&stage).unwrap().count(),
        0,
        "the copy is removed"
    );
}

/// §FS-verify.2 item 3 §FS-verify.3: an archive no verifier was shown is
/// reported unchecked and verify answers `ok`, whether its copy could not be
/// staged or no `rhei` found started, never `native_verify_failed` as if one
/// had read it; a `rhei` this user may not run, or one with no `#!` line, is
/// passed over for the next, and the name a tree entry gives an archive
/// never keeps it from its verifier.
#[test]
fn an_archive_no_verifier_was_shown_is_unchecked() {
    let env = Env::new("unshown");
    let vault = env.init("demo");
    let tar = b"synthetic archive bytes\n";
    let a = put_object(&vault, tar);
    let long = format!("{}.tar", "a".repeat(300));
    capture_of(&vault, &[(&a, "archive", &long, tar.len())], "c");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let stage = env.dir.join("stage");
    let verify = |bins: &[&PathBuf], tmp: &Path| {
        let mut path: Vec<String> = bins.iter().map(|b| b.display().to_string()).collect();
        path.push("/usr/bin:/bin".into());
        let path = path.join(":");
        let vars = [("PATH", path.as_str()), ("TMPDIR", tmp.to_str().unwrap())];
        let r = env.histor_with(&["verify", "--json"], &vars);
        let doc = r.json();
        let details: Vec<String> = doc["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["detail"].as_str().unwrap().to_string())
            .collect();
        (r.code, codes(&doc), details)
    };
    let unchecked = |code, detail: &str| {
        (
            code,
            vec!["external_dependency_unchecked".to_string()],
            vec![detail.to_string()],
        )
    };

    // Its interpreter is gone, so it never starts.
    let gone = rhei(&env.dir, "gone", "exit 0", 0o755);
    executable(&gone.join("rhei"), "#!/nonexistent/interpreter\n");
    let want = "native verification: no native verifier is installed";
    assert_eq!(verify(&[&gone], &stage), unchecked(0, want));

    let rejecting = rejecting_rhei(&env.dir);
    let rejected = (
        1,
        vec!["native_verify_failed".to_string()],
        vec!["rhei verify rejected the archive: digest_mismatch".to_string()],
    );
    assert_eq!(verify(&[&rejecting], &stage), rejected);

    let file = env.dir.join("not-a-directory");
    fs::write(&file, b"").unwrap();
    let r = verify(&[&rejecting], &file);
    assert_eq!(
        (r.0, &r.1),
        (0, &vec!["external_dependency_unchecked".to_string()])
    );
    assert!(r.2[0].starts_with("native verification: its copy could not be staged: "));

    let not_started = "native verification: no native verifier could be started: ";
    let bare = rhei(&env.dir, "bare", "", 0o755);
    executable(&bare.join("rhei"), "exit 0\n");
    assert_eq!(verify(&[&bare, &rejecting], &stage), rejected);
    let want = format!("{not_started}Exec format error (os error 8)");
    assert_eq!(verify(&[&bare], &stage), unchecked(0, &want));

    // Its owner may not run it, though others may; a superuser runs it.
    let denied = rhei(&env.dir, "denied", "exit 0", 0o655);
    if Command::new(denied.join("rhei")).status().is_err() {
        assert_eq!(verify(&[&denied, &gone, &rejecting], &stage), rejected);
        let want = format!("{not_started}Permission denied (os error 13)");
        assert_eq!(verify(&[&denied], &stage), unchecked(0, &want));
        assert_eq!(
            verify(&[&denied, &gone, &bare], &stage),
            unchecked(0, &want)
        );
    }
}

/// §FS-verify.2 item 3: an object whose check passed but whose bytes then
/// change refuses verify `io_failed`, naming it, never a staging failure
/// reported unchecked nor a check left unrun: here the verifier's run on one
/// archive puts other bytes in place of an archive staged after it, or of an
/// older record's tree, which verify reads after the newer record's archive.
#[test]
fn an_object_changed_after_its_check_refuses_verify() {
    for what in ["archive", "tree"] {
        let env = Env::new(&format!("changed-{what}"));
        let vault = env.init("demo");
        let (one, two) = (b"one synthetic archive\n", b"two synthetic archive\n");
        let (a, b) = (put_object(&vault, one), put_object(&vault, two));
        let victim = match what {
            "archive" => {
                let both = [(&*a, "archive", "a.tar", 22), (&*b, "archive", "b.tar", 22)];
                capture_of(&vault, &both, "c");
                b.clone()
            }
            _ => {
                let older = capture_of(&vault, &[(&b, "archive", "b.tar", 22)], "c");
                capture_of(&vault, &[(&a, "archive", "a.tar", 22)], "c");
                read_record(&vault, &older)["tree"].as_str().unwrap().into()
            }
        };
        assert_eq!(env.histor(&["reindex"]).code, 0);
        // A valid frame of other bytes, renamed over the victim on the first run.
        let swap = env.dir.join("swap");
        fs::write(&swap, zstd::stream::encode_all(&b"other\n"[..], 3).unwrap()).unwrap();
        let victim_path = object_path(&vault, &victim);
        let body = format!(
            "[ ! -e '{}' ] || mv '{}' '{}'",
            swap.display(),
            swap.display(),
            victim_path.display()
        );
        let bin = rhei(&env.dir, "swapping", &body, 0o755);
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let r = env.histor_with(&["verify", "--json"], &[("PATH", path.as_str())]);
        assert!(!swap.exists(), "{what}: the verifier ran");
        assert_eq!((r.code, r.out()), (1, String::new()), "{what}");
        let err = r.error();
        assert_eq!(err["code"], "io_failed", "{what}: {err}");
        let want = format!("{victim}: could not be read after its check passed: ");
        assert!(
            err["detail"].as_str().unwrap().starts_with(&want),
            "{what}: {err}"
        );
    }
}
