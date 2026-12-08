//! The durable append (§FS-append): a failure after `HEAD` moved is still a
//! changed store, and says so (§FS-cli.5).

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::Stdio;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::common::{data_limited, head, object_path, Env};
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

/// The data segment each histor the streaming tests run may have, in KiB:
/// an eighth of [`SIZE`], and twice the 4 MiB a test build's keep needs, so
/// a buffer of a whole file or object, or of a large part of one, does not
/// fit.
const LIMIT_KIB: usize = 8 << 10;

/// Runs histor once with its data segment limited to [`LIMIT_KIB`] and
/// stdout sent to `out`, and asserts that it succeeded, which it can only by
/// streaming. The limit binds the child alone, from its exec on; its peak
/// RSS would also count what the busy test process held when it forked.
fn streams(env: &Env, args: &[&str], out: Stdio) {
    let o = data_limited(&env.command(args), LIMIT_KIB)
        .stdout(out)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "histor {} under a {LIMIT_KIB} KiB data limit: {}\n{}",
        args.join(" "),
        o.status,
        String::from_utf8_lossy(&o.stderr)
    );
}

/// §FS-append.1 step 4: a file is read once, under the lock, hashed as it is
/// staged through one fixed buffer, so keeping a 64 MiB file succeeds within
/// an 8 MiB data segment. The object holds exactly the file's bytes, a
/// repeat within the same limit answers noop and discards what it staged,
/// and nothing is left in `tmp/`.
#[test]
fn keeping_a_large_file_streams_it_in_bounded_memory() {
    let env = Env::new("append-large");
    let plans = env.dir.join("plans");
    let root = plans.join("p1");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.rhei.md"), "# Plan\n").unwrap();
    let want = write_large(&root.join("big.bin"));
    env.scope("demo", &[&plans], &[], &[]);

    let keep = [
        "--offline",
        "keep",
        "--scope",
        "demo",
        root.to_str().unwrap(),
    ];
    streams(&env, &keep, Stdio::null());
    let rec = head(&env.vault("demo"));
    let t = crate::fixture::tree(&env, "demo", &rec);
    let held = t.iter().find(|e| e.0.ends_with("/big.bin")).unwrap();
    let id = format!("object:{want}");
    assert_eq!(held.2.as_deref(), Some(id.as_str()));
    assert_eq!(object_sha256(&env, &id), want, "the object holds the file");

    streams(&env, &keep, Stdio::null());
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

/// Writes [`SIZE`] incompressible bytes to `path`, so neither a whole-file
/// buffer nor a whole frame fits under [`LIMIT_KIB`], and returns their
/// SHA-256 in hex. Written in chunks, so the test never holds them whole.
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

/// The SHA-256 of the bytes scope `demo` holds as `id`, decoded in chunks.
fn object_sha256(env: &Env, id: &str) -> String {
    let file = fs::File::open(object_path(&env.vault("demo"), id)).unwrap();
    let mut hasher = Sha256::new();
    std::io::copy(&mut zstd::Decoder::new(file).unwrap(), &mut hasher).unwrap();
    hex(&hasher.finalize())
}

/// §FS-append.1 step 4: reading and exporting stream as keeping does. `show
/// --raw`, a record's restore and a scope image check a 64 MiB object and
/// copy it through one fixed buffer, so each succeeds within an 8 MiB data
/// segment, and each writes exactly the bytes held.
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

    let raw = env.dir.join("raw.bin");
    let obj = format!("object:{want}");
    let args = ["--offline", "show", "--scope", "demo", "--raw", &obj];
    streams(&env, &args, fs::File::create(&raw).unwrap().into());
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
    streams(&env, &args, Stdio::null());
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
    streams(&env, &args, Stdio::null());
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
