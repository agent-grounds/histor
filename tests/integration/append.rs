//! The durable append (§FS-append): a failure after `HEAD` moved is still a
//! changed store, and says so (§FS-cli.5).

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::common::{head, Env};
use crate::fixture::{has_git, repo};

/// §FS-append.2 item 4 §FS-cli.5 item 1: `HEAD` was renamed into place but
/// fsyncing the vault directory failed. The call changed the store, so stdout
/// carries the result naming the new record, with a null receipt because
/// custody is not yet durable; stderr says `io_failed` and the exit is 1. A
/// retry that cannot fsync `HEAD` claims nothing; one that can returns the
/// receipt.
#[test]
fn a_failed_head_fsync_reports_the_moved_head_without_a_receipt() {
    if !has_git() {
        return;
    }
    let env = Env::new("ap-unsynced");
    let src = repo(&env.dir.join("src"), "sha1");
    env.scope("demo", &[], &[&src], &[]);
    let vault = env.vault("demo");
    let mode = fs::metadata(&vault).unwrap().permissions();
    let before = head(&vault);
    // Write and search, no read: renaming `HEAD` into the vault directory
    // succeeds, opening that directory to fsync it does not.
    fs::set_permissions(&vault, fs::Permissions::from_mode(0o300)).unwrap();
    if fs::read_dir(&vault).is_ok() {
        // A privileged user ignores the mode; nothing to inject.
        fs::set_permissions(&vault, mode).unwrap();
        return;
    }
    let keep = ["--json", "keep", "--repo", src.to_str().unwrap(), "HEAD"];
    let first = env.histor(&keep);
    let blocked = env.histor(&keep);
    fs::set_permissions(&vault, mode).unwrap();
    let moved = head(&vault);
    assert_ne!(moved, before, "HEAD names the new record");

    assert_eq!(first.code, 1, "{}", first.out());
    assert_eq!(first.error()["code"], "io_failed");
    let v = first.json();
    assert_eq!(v["schema"], "histor.result.v1");
    assert_eq!(v["record"], json!(moved));
    assert_eq!(v["status"], "held");
    assert_eq!(v["receipt"], Value::Null, "no unsafe durability claim");

    assert_eq!(blocked.code, 1, "{}", blocked.out());
    assert!(
        blocked.stdout.is_empty(),
        "nothing changed: {}",
        blocked.out()
    );
    assert_eq!(blocked.error()["code"], "io_failed");

    let retry = env.histor(&keep);
    assert_eq!(retry.code, 0, "{}", String::from_utf8_lossy(&retry.stderr));
    let v = retry.json();
    assert_eq!(v["status"], "noop");
    assert_eq!(v["record"], json!(moved));
    assert_eq!(v["receipt"], json!(moved));
}

/// Runs histor once, waiting with `wait4` so the peak resident set of that one
/// child is read, and returns its exit code and peak RSS in KiB.
fn peak_rss(env: &Env, args: &[&str]) -> (i32, i64) {
    peak_rss_to(env, args, std::process::Stdio::null())
}

/// [`peak_rss`] with stdout sent to `out`.
#[allow(clippy::zombie_processes)] // wait4 reaps the child
fn peak_rss_to(env: &Env, args: &[&str], out: std::process::Stdio) -> (i32, i64) {
    use std::process::{Command, Stdio};
    let child = Command::new(env!("CARGO_BIN_EXE_histor"))
        .args(args)
        .current_dir(&env.dir)
        .env("HOME", env.dir.join("home"))
        .env("XDG_DATA_HOME", env.dir.join("data"))
        .env("XDG_CONFIG_HOME", env.dir.join("config"))
        .env_remove("HISTOR_SCOPES")
        .stdout(out)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut status = 0;
    // SAFETY: an all-zero rusage is valid, and wait4 only writes through the
    // two pointers, which outlive the call.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    let pid = unsafe { libc::wait4(child.id() as libc::pid_t, &mut status, 0, &mut usage) };
    assert_eq!(pid, child.id() as libc::pid_t);
    assert!(libc::WIFEXITED(status));
    (libc::WEXITSTATUS(status), usage.ru_maxrss)
}

/// §FS-append.1 step 4: a file is read once, under the lock, hashed as it is
/// staged through one fixed buffer, so keeping a 64 MiB file needs memory
/// nowhere near its size. The object is held exactly, a repeat answers noop
/// and discards what it staged, and nothing is left in `tmp/`.
#[test]
fn keeping_a_large_file_streams_it_in_bounded_memory() {
    let env = Env::new("append-large");
    let plans = env.dir.join("plans");
    let root = plans.join("p1");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.rhei.md"), "# Plan\n").unwrap();
    let want = write_large(&root.join("big.bin"));
    env.scope("demo", &[&plans], &[], &[]);

    let r = root.to_str().unwrap();
    let (code, kib) = peak_rss(&env, &["--offline", "keep", "--scope", "demo", r]);
    assert_eq!(code, 0);
    assert!(
        kib < (SIZE as i64 / 1024) / 2,
        "peak RSS {kib} KiB for a {} KiB file",
        SIZE / 1024
    );
    let rec = head(&env.vault("demo"));
    let t = crate::fixture::tree(&env, "demo", &rec);
    let held = t.iter().find(|e| e.0.ends_with("/big.bin")).unwrap();
    assert_eq!(held.2.as_deref(), Some(format!("object:{want}").as_str()));

    let (code, kib) = peak_rss(&env, &["--offline", "keep", "--scope", "demo", r]);
    assert_eq!(code, 0);
    assert!(
        kib < (SIZE as i64 / 1024) / 2,
        "a repeat peaked at {kib} KiB"
    );
    assert_eq!(head(&env.vault("demo")), rec, "a repeat appends nothing");
    let tmp: Vec<_> = fs::read_dir(env.vault("demo").join("tmp"))
        .unwrap()
        .collect();
    assert!(tmp.is_empty(), "{tmp:?}");
    let v = env.histor(&["--json", "verify", "--scope", "demo"]);
    assert_eq!(v.json()["status"], "ok", "{}", v.out());
}

/// The size of the large files the streaming tests keep.
const SIZE: usize = 64 << 20;

/// Writes [`SIZE`] incompressible bytes to `path`, so a whole-file buffer or
/// frame would show in the RSS, and returns their SHA-256 in hex. Written in
/// chunks: the test's own peak is inherited by the child's `ru_maxrss`
/// through exec.
fn write_large(path: &std::path::Path) -> String {
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut out = fs::File::create(path).unwrap();
    let mut hasher = Sha256::new();
    let mut chunk = Vec::with_capacity(1 << 20);
    for _ in 0..SIZE >> 20 {
        chunk.clear();
        while chunk.len() < 1 << 20 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            chunk.extend_from_slice(&x.to_le_bytes());
        }
        hasher.update(&chunk);
        out.write_all(&chunk).unwrap();
    }
    hex(&hasher.finalize())
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of a file, read in chunks.
fn file_sha256(path: &std::path::Path) -> String {
    let mut hasher = Sha256::new();
    std::io::copy(&mut fs::File::open(path).unwrap(), &mut hasher).unwrap();
    hex(&hasher.finalize())
}

/// §FS-append.1 step 4: reading and exporting stream as keeping does. `show
/// --raw`, a record's restore and a scope image check a 64 MiB object and
/// copy it through one fixed buffer, so none needs memory near its size, and
/// each writes exactly the bytes held.
#[test]
fn reading_a_large_object_streams_it_in_bounded_memory() {
    let env = Env::new("read-large");
    let plans = env.dir.join("plans");
    let root = plans.join("p1");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.rhei.md"), "# Plan\n").unwrap();
    let want = write_large(&root.join("big.bin"));
    env.scope("demo", &[&plans], &[], &[]);
    let kept = env.histor(&[
        "--offline",
        "keep",
        "--scope",
        "demo",
        root.to_str().unwrap(),
    ]);
    assert_eq!(kept.code, 0, "{}", kept.out());
    fs::remove_file(root.join("big.bin")).unwrap();
    let rec = head(&env.vault("demo"));
    let bounded = |what: &str, kib: i64| {
        assert!(
            kib < (SIZE as i64 / 1024) / 2,
            "{what} peaked at {kib} KiB for a {} KiB object",
            SIZE / 1024
        );
    };

    let raw = env.dir.join("raw.bin");
    let obj = format!("object:{want}");
    let args = ["--offline", "show", "--scope", "demo", "--raw", &obj];
    let (code, kib) = peak_rss_to(&env, &args, fs::File::create(&raw).unwrap().into());
    assert_eq!(code, 0);
    bounded("show --raw", kib);
    assert_eq!(file_sha256(&raw), want);
    fs::remove_file(&raw).unwrap();

    let args = [
        "--offline",
        "restore",
        "--scope",
        "demo",
        &rec,
        "--to",
        "rr",
    ];
    let (code, kib) = peak_rss(&env, &args);
    assert_eq!(code, 0);
    bounded("restore", kib);
    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("rr/manifest.json")).unwrap()).unwrap();
    let rows: Vec<&str> = manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["object"] == json!(obj))
        .map(|r| r["path"].as_str().unwrap())
        .collect();
    assert!(!rows.is_empty(), "{manifest}");
    for p in rows {
        assert_eq!(file_sha256(&env.dir.join("rr").join(p)), want, "{p}");
    }
    fs::remove_dir_all(env.dir.join("rr")).unwrap();

    let args = [
        "--offline",
        "restore",
        "--scope",
        "demo",
        "--scope-image",
        "--to",
        "img",
    ];
    let (code, kib) = peak_rss(&env, &args);
    assert_eq!(code, 0);
    bounded("a scope image", kib);
    let img = env.dir.join("img");
    let v = env.histor(&["--json", "verify", "--store", img.to_str().unwrap()]);
    assert_eq!(v.json()["status"], "ok", "{}", v.out());
}

/// What a killed writer left in `tmp/`: a staged file and a bundle scratch
/// repository.
fn leave_staging(vault: &std::path::Path) {
    let tmp = vault.join("tmp");
    fs::write(tmp.join("4242-0-1"), vec![7u8; 4096]).unwrap();
    fs::create_dir_all(tmp.join("bundle-0011223344556677").join("objects")).unwrap();
    fs::write(tmp.join("bundle-0011223344556677").join("HEAD"), "x\n").unwrap();
}

fn tmp_entries(vault: &std::path::Path) -> Vec<String> {
    fs::read_dir(vault.join("tmp"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

fn orphan_staging(env: &Env) -> usize {
    let v = env.histor(&["--json", "verify", "--scope", "demo"]);
    v.json()["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["code"] == "orphan_staging")
        .count()
}

/// §FS-append.2 item 1 §FS-reindex: every writer stages in `tmp/` only under
/// the lock, so what a crashed writer left there is reclaimed by the next
/// append once it holds the lock, and by reindex; until then verify reports
/// it as `orphan_staging`.
#[test]
fn the_next_append_and_reindex_reclaim_a_crashed_writers_staging() {
    let env = Env::new("append-reclaim");
    let plans = env.dir.join("plans");
    let root = plans.join("p1");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.rhei.md"), "# Plan\n").unwrap();
    env.scope("demo", &[&plans], &[], &[]);
    let vault = env.vault("demo");
    let r = root.to_str().unwrap();

    leave_staging(&vault);
    assert_eq!(orphan_staging(&env), 2);
    let k = env.histor(&["--offline", "--json", "keep", "--scope", "demo", r]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    assert_eq!(k.json()["status"], "held");
    assert!(tmp_entries(&vault).is_empty(), "{:?}", tmp_entries(&vault));
    assert_eq!(orphan_staging(&env), 0);

    leave_staging(&vault);
    let x = env.histor(&["--json", "reindex", "--scope", "demo"]);
    assert_eq!(x.code, 0, "{}", String::from_utf8_lossy(&x.stderr));
    assert!(tmp_entries(&vault).is_empty(), "{:?}", tmp_entries(&vault));
    let v = env.histor(&["--json", "verify", "--scope", "demo"]);
    assert_eq!(v.json()["status"], "ok", "{}", v.out());
}

/// §FS-append.1 §FS-verify.3: a writer killed after it renamed `HEAD` but
/// before it moved the index leaves `index/head` naming an older record, and
/// one killed while moving it leaves `index/head` absent. Either way the next
/// append leaves the derived files built for the new `HEAD`, so verify
/// reports no index finding without a reindex.
#[test]
fn the_next_append_rebuilds_an_index_a_crash_left_behind() {
    let env = Env::new("append-index");
    let plans = env.dir.join("plans");
    let root = plans.join("p1");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.rhei.md"), "# Plan\n").unwrap();
    env.scope("demo", &[&plans], &[], &[]);
    let vault = env.vault("demo");
    let r = root.to_str().unwrap();
    let index_codes = |env: &Env| -> Vec<String> {
        let v = env.histor(&["--json", "verify", "--scope", "demo"]);
        v.json()["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["code"].as_str())
            .filter(|c| c.starts_with("index_"))
            .map(str::to_string)
            .collect()
    };

    // `HEAD` moved past the index, as an interrupted writer leaves it.
    crate::common::append(&vault, &[crate::common::WORK_A], None);
    assert_eq!(index_codes(&env), vec!["index_stale"]);
    for (i, name) in ["a", "b"].iter().enumerate() {
        fs::write(root.join(name), *name).unwrap();
        let k = env.histor(&["--offline", "--json", "keep", "--scope", "demo", r]);
        assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
        assert_eq!(
            fs::read_to_string(vault.join("index/head")).unwrap(),
            format!("{}\n", head(&vault)),
            "keep {i} leaves index/head at HEAD"
        );
        assert!(index_codes(&env).is_empty(), "keep {i}");
    }

    // `index/head` withdrawn, as a writer killed mid-update leaves it.
    fs::remove_file(vault.join("index/head")).unwrap();
    assert_eq!(index_codes(&env), vec!["index_missing"]);
    fs::write(root.join("c"), "c").unwrap();
    let k = env.histor(&["--offline", "--json", "keep", "--scope", "demo", r]);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    assert!(index_codes(&env).is_empty());
}
