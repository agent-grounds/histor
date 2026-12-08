//! What verify does with the objects it reads on (§FS-verify.2 item 3),
//! which at a home a sender chose: a native verifier looked up before any
//! copy is staged, and an archive no verifier was shown reported unchecked;
//! objects read in bounded memory, a bundle header that never ends included;
//! and an object too large to hold refusing verify rather than passing it.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::common::*;

/// Larger than verify's whole data segment under [`LIMIT_KIB`].
const BIG: usize = 48 << 20;
const LIMIT_KIB: usize = 32 << 10;

fn codes(v: &Value) -> Vec<String> {
    v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap().to_string())
        .collect()
}

/// A capture holding `entries` of `(object, kind, name, bytes)`, its body
/// recording `digest` for every archive.
fn capture_of(vault: &Path, entries: &[(&str, &str, &str, usize)], digest: &str) -> String {
    let rows: Vec<Value> = entries
        .iter()
        .map(|(o, kind, name, n)| {
            json!({"bytes": n.to_string(), "kind": kind, "mode": "100644", "object": o,
                   "path": name})
        })
        .collect();
    let tree = json!({"schema": "histor.tree.v1", "entries": rows});
    let tree = put_object(vault, &canonical(&tree));
    let items: Vec<Value> = entries
        .iter()
        .filter(|(_, kind, _, _)| *kind == "archive")
        .map(|(o, ..)| json!({"kind": "archive", "target": o, "digest": digest}))
        .collect();
    let body = event(json!([]), json!({"items": items}));
    let body = put_object(vault, &canonical(&body));
    let objects: Vec<&str> = entries.iter().map(|(o, ..)| *o).collect();
    append_record(
        vault,
        "capture",
        &[WORK_A],
        Some(&tree),
        Some(&body),
        &objects,
        Value::Null,
    )
}

/// A `rhei` in `dir/<name>` running `body`, with `mode`.
fn rhei(dir: &Path, name: &str, body: &str, mode: u32) -> PathBuf {
    let bin = dir.join(name);
    fs::create_dir_all(&bin).unwrap();
    let p = bin.join("rhei");
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    bin
}

/// A `rhei` that records the size of the copy it was given and accepts it.
fn counting_rhei(dir: &Path, seen: &Path) -> PathBuf {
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

/// §FS-verify.2 item 3: an archive no verifier was shown is reported
/// unchecked, whether its copy could not be staged or no `rhei` found
/// started; a `rhei` this user may not run is passed over for the next, and
/// the name a tree entry gives an archive never keeps it from its verifier.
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
    fs::write(gone.join("rhei"), "#!/nonexistent/interpreter\n").unwrap();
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

    // Its owner may not run it, though others may; a superuser runs it.
    let denied = rhei(&env.dir, "denied", "exit 0", 0o655);
    if Command::new(denied.join("rhei")).status().is_err() {
        assert_eq!(verify(&[&denied, &gone, &rejecting], &stage), rejected);
    }
}

/// `len` bytes of `chunk` repeated, after `head`, stored as one zstd frame,
/// streamed at the level whose window is smallest: this process never holds
/// them, nor much at all, since a sibling test's child counts this process's
/// peak resident set as its own (`append.rs`). Returns the object id.
fn put_streamed(vault: &Path, head: &[u8], len: usize, chunk: &[u8]) -> String {
    let tmp = vault.join("tmp/streamed");
    let mut enc = zstd::stream::write::Encoder::new(fs::File::create(&tmp).unwrap(), 1).unwrap();
    let mut hasher = Sha256::new();
    let mut put = |b: &[u8]| {
        hasher.update(b);
        enc.write_all(b).unwrap();
    };
    put(head);
    let mut left = len;
    while left > 0 {
        let n = left.min(chunk.len());
        put(&chunk[..n]);
        left -= n;
    }
    enc.finish().unwrap();
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let id = format!("object:{digest}");
    let p = object_path(vault, &id);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::rename(&tmp, &p).unwrap();
    id
}

/// A repeating pattern holding newlines, but never two in a row.
fn pattern() -> Vec<u8> {
    (0..251 * 256).map(|i| (i % 251) as u8).collect()
}

/// `histor verify --json` under a data limit set in the shell that then
/// becomes histor, with `path` as its `PATH`.
fn verify_limited(env: &Env, path: &str) -> Output {
    let inner = env.command(&["verify", "--json"]);
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(format!("ulimit -d {LIMIT_KIB} && exec \"$0\" \"$@\""))
        .arg(inner.get_program())
        .args(inner.get_args())
        .current_dir(&env.dir);
    for (k, v) in inner.get_envs() {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    cmd.env("PATH", path);
    cmd.output().unwrap()
}

fn report(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

/// §FS-verify.2 item 3 §FS-append.1 step 4: verify copies a held archive
/// into its staged copy through one buffer and reads a bundle's header
/// without its pack, so a vault holding objects larger than verify's whole
/// data segment verifies, and the verifier still reads every byte.
#[test]
fn objects_larger_than_verifys_memory_verify() {
    let env = Env::new("bounded");
    let vault = env.init("demo");
    let header = format!(
        "# v2 git bundle\n-{} base\n{} refs/heads/main\n\n",
        "b".repeat(40),
        "a".repeat(40)
    );
    let a = put_streamed(&vault, b"", BIG, &pattern());
    let b = put_streamed(&vault, header.as_bytes(), BIG, &pattern());
    let entries = [
        (a.as_str(), "archive", "run-1.tar", BIG),
        (b.as_str(), "bundle", "work.bundle", header.len() + BIG),
    ];
    capture_of(&vault, &entries, &"c".repeat(64));
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let seen = env.dir.join("seen");
    let bin = counting_rhei(&env.dir, &seen);
    let out = verify_limited(&env, &format!("{}:/usr/bin:/bin", bin.display()));
    let doc = report(&out);
    assert_eq!(out.status.code(), Some(0), "{doc}");
    // The bundle's header was read: its base is named, unchecked.
    assert_eq!(codes(&doc), vec!["external_dependency_unchecked"], "{doc}");
    assert_eq!(doc["findings"][0]["object"], b.as_str());
    assert!(doc["findings"][0]["detail"]
        .as_str()
        .unwrap()
        .contains("no --code-base"));
    assert_eq!(fs::read_to_string(&seen).unwrap().trim(), BIG.to_string());
}

/// §FS-verify.2 item 3 §FS-append.1 step 4: an object that opens like a
/// bundle but never ends its header, in one line or in lines that never
/// stop, is read only up to the header's bound, so verify finishes within
/// its memory and reports the bundle's prerequisites unchecked.
#[test]
fn a_bundle_header_that_never_ends_is_unchecked_in_bounded_memory() {
    let env = Env::new("endless");
    let vault = env.init("demo");
    let sig = b"# v2 git bundle\n";
    let line = put_streamed(&vault, sig, BIG, &[b'x'; 4096]);
    let lines = put_streamed(&vault, sig, BIG, &pattern());
    let n = sig.len() + BIG;
    let entries = [
        (line.as_str(), "bundle", "line.bundle", n),
        (lines.as_str(), "bundle", "lines.bundle", n),
    ];
    let rec = capture_of(&vault, &entries, "c");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let out = verify_limited(&env, "/usr/bin:/bin");
    let doc = report(&out);
    assert_eq!(out.status.code(), Some(0), "{doc}");
    let mut got: Vec<(String, String)> = doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            assert_eq!(f["record"], rec.as_str());
            assert!(f["detail"]
                .as_str()
                .unwrap()
                .contains("no git bundle header"));
            (
                f["code"].as_str().unwrap().into(),
                f["object"].as_str().unwrap().into(),
            )
        })
        .collect();
    got.sort();
    let mut want = vec![
        ("external_dependency_unchecked".to_string(), line),
        ("external_dependency_unchecked".to_string(), lines),
    ];
    want.sort();
    assert_eq!(got, want, "{doc}");
}

/// §FS-verify.2 item 3 §FS-verify.4: a tree or a body, which verify holds
/// to parse, that is too large for its memory refuses verify `io_failed`,
/// naming the object, rather than leave the checks that read it unrun and
/// answer `ok`.
#[test]
fn an_object_too_large_to_hold_refuses_verify() {
    for what in ["tree", "body"] {
        let env = Env::new(&format!("unheld-{what}"));
        let vault = env.init("demo");
        let big = put_streamed(&vault, b"", BIG, &pattern());
        let (tree, body) = match what {
            "tree" => (Some(big.as_str()), None),
            _ => (None, Some(big.as_str())),
        };
        append_record(&vault, "capture", &[WORK_A], tree, body, &[], Value::Null);
        assert_eq!(env.histor(&["reindex"]).code, 0);
        let out = verify_limited(&env, "/usr/bin:/bin");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{what}: {stdout}");
        assert!(out.stdout.is_empty(), "{what}: no report");
        let err: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(err["code"], "io_failed", "{what}: {err}");
        assert!(
            err["detail"].as_str().unwrap().starts_with(&big),
            "{what}: {err}"
        );
    }
}
