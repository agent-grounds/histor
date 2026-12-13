//! A disposal whose encoded top-level directory is too long for a file name:
//! restore lays its observation out under the start of that name and a hash
//! of its target, and records the target whole in the manifest, so a
//! worktree at any depth restores. §FS-restore.2 item 7 §FS-restore.3

use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{sha256, Env, Run};
use crate::fixture::{commit, has_git, repo};

/// The longest file name, `NAME_MAX` on Linux and macOS.
const NAME_MAX: usize = 255;

/// The bytes `path` takes in a disposal's encoded top-level directory:
/// `workspace:`, a reserved byte as `%25XX`, any other byte as itself.
fn encoded_len(path: &Path) -> usize {
    let reserved = |b: u8| matches!(b, b'/' | b'#' | b':' | b'%') || b < 0x20 || b == 0x7f;
    let bytes = path.as_os_str().as_bytes().iter();
    10 + bytes
        .map(|b| if reserved(*b) { 5 } else { 1 })
        .sum::<usize>()
}

/// The encoded top-level directory of a target, as the record's tree names
/// it. §FS-keep.4
fn top(target: &str) -> String {
    target.replace('%', "%25").replace('/', "%2F")
}

/// A directory under the test's home whose encoded name is `len` bytes: one
/// component of `a`s after the home.
fn sized(env: &Env, len: usize) -> PathBuf {
    let base = fs::canonicalize(&env.dir).unwrap();
    let fill = len - encoded_len(&base) - 5;
    assert!(
        (1..=NAME_MAX).contains(&fill),
        "a home this long fits no test"
    );
    let dir = base.join("a".repeat(fill));
    assert_eq!(encoded_len(&dir), len);
    dir
}

/// A repository at `dir` whose disposal holds an uncommitted `n.txt`, a
/// deleted `a.txt` and an omitted rebuildable cache.
fn worktree(dir: &Path) -> PathBuf {
    let r = repo(dir, "sha1");
    commit(&r, ".gitignore", "target/\n", "ignore");
    fs::create_dir_all(r.join("target")).unwrap();
    fs::write(r.join("target/out"), "built\n").unwrap();
    fs::write(r.join("n.txt"), "uncommitted\n").unwrap();
    fs::remove_file(r.join("a.txt")).unwrap();
    r
}

/// Disposes `dir` in scope `demo`: its record and its workspace target.
fn dispose(env: &Env, dir: &Path, work: &[&str]) -> (String, String) {
    let mut args = vec!["--json", "keep", "--scope", "demo", "--require-held"];
    args.extend(["--dispose", dir.to_str().unwrap()]);
    args.extend(work);
    let k = env.histor(&args);
    assert_eq!(k.code, 0, "{}", String::from_utf8_lossy(&k.stderr));
    let v = k.json();
    let items = v["items"].as_array().unwrap();
    let ws = items
        .iter()
        .find(|i| i["target"].as_str().unwrap().starts_with("workspace:"));
    let target = ws.unwrap()["target"].as_str().unwrap().to_string();
    (v["record"].as_str().unwrap().to_string(), target)
}

fn restore(env: &Env, selector: &str, to: &str, partial: bool) -> Run {
    let mut args = vec!["restore", "--scope", "demo", selector, "--to", to];
    if partial {
        args.push("--allow-partial");
    }
    env.histor(&args)
}

fn manifest(env: &Env, to: &str) -> Value {
    serde_json::from_slice(&fs::read(env.dir.join(to).join("manifest.json")).unwrap()).unwrap()
}

/// The name of the directory a restore laid one disposal's observation out
/// under, from its `workspaces` row, which names the target whole.
fn observed(m: &Value, record: &str, target: &str) -> String {
    let prefix = format!(
        "workspace/observations/{}/",
        record.trim_start_matches("record:")
    );
    let rows = m["workspaces"].as_array().unwrap();
    let row = rows
        .iter()
        .find(|r| r["target"] == target && r["path"].as_str().unwrap().starts_with(&prefix))
        .unwrap_or_else(|| panic!("no observation row for {target}: {rows:?}"));
    row["path"].as_str().unwrap()[prefix.len()..].to_string()
}

/// The name §FS-restore.2 item 7 gives a long target: its encoded name's
/// first 221 bytes, cut back out of an escape (these paths are ASCII), then
/// `%~` and the first 32 hex digits of the target's SHA-256.
fn fallback(target: &str) -> String {
    let encoded = top(target);
    let mut cut = NAME_MAX - 2 - 32;
    let b = encoded.as_bytes();
    if b[cut - 1] == b'%' {
        cut -= 1;
    } else if b[cut - 2] == b'%' {
        cut -= 2;
    }
    format!("{}%~{}", &encoded[..cut], &sha256(target.as_bytes())[..32])
}

/// What one restored disposal must hold under its directory `name`, and the
/// manifest rows that place it there.
fn assert_laid_out(env: &Env, to: &str, record: &str, target: &str, name: &str) {
    let obs = format!(
        "workspace/observations/{}/{name}",
        record.trim_start_matches("record:")
    );
    let out = env.dir.join(to);
    assert_eq!(
        fs::read_to_string(out.join(&obs).join("n.txt")).unwrap(),
        "uncommitted\n"
    );
    assert_eq!(
        fs::read_to_string(out.join("workspace/latest/n.txt")).unwrap(),
        "uncommitted\n"
    );
    let m = manifest(env, to);
    let file = m["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == format!("{obs}/n.txt"))
        .unwrap_or_else(|| panic!("no file row under {obs}: {m}"));
    // The tree path, encoded name first, keeps the target whole.
    assert_eq!(
        file["original_path"]["path"],
        format!("{}/n.txt", top(target))
    );
    let omitted = m["omitted"].as_array().unwrap();
    for (path, reason) in [
        (format!("{obs}/target"), "rebuildable-cache"),
        (format!("{obs}/a.txt"), "deleted"),
        ("workspace/latest/target".to_string(), "rebuildable-cache"),
        ("workspace/latest/a.txt".to_string(), "deleted"),
    ] {
        assert!(
            omitted
                .iter()
                .any(|r| r["path"] == path && r["reason"] == reason),
            "{path} {reason}: {omitted:?}"
        );
    }
    let rows = m["workspaces"].as_array().unwrap();
    let paths: Vec<&str> = rows.iter().map(|r| r["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["workspace/latest", obs.as_str()]);
    assert!(rows.iter().all(|r| r["target"] == target), "{rows:?}");
}

/// §FS-restore.2 item 7 §FS-restore.3: an encoded name of up to 255 bytes,
/// just under the limit and at it, keeps today's name byte for byte.
#[test]
fn a_name_that_fits_keeps_the_encoded_name() {
    if !has_git() {
        return;
    }
    for len in [NAME_MAX - 1, NAME_MAX] {
        let env = Env::new("long-name-fits");
        let wt = worktree(&sized(&env, len));
        env.scope("demo", &[], &[&wt], &[]);
        let (record, target) = dispose(&env, &wt, &[]);
        assert_eq!(top(&target).len(), len);

        let r = restore(&env, &record, "out", false);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let name = observed(&manifest(&env, "out"), &record, &target);
        assert_eq!(name, top(&target));
        assert_laid_out(&env, "out", &record, &target, &name);
    }
}

/// §FS-restore.2 item 7 §FS-restore.3 §DF-restore-long-names: one byte past
/// the limit, the observation is laid out under the fallback name, at most
/// 255 bytes, with every row under it, and the manifest names the target
/// whole. Restoring the same disposal again gives the same name and the same
/// manifest.
#[test]
fn a_name_past_the_limit_falls_back_to_a_cut_and_a_hash() {
    if !has_git() {
        return;
    }
    let env = Env::new("long-name-over");
    let wt = worktree(&sized(&env, NAME_MAX + 1));
    env.scope("demo", &[], &[&wt], &[]);
    let (record, target) = dispose(&env, &wt, &[]);
    assert_eq!(top(&target).len(), NAME_MAX + 1);

    let r = restore(&env, &record, "out", false);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let name = observed(&manifest(&env, "out"), &record, &target);
    assert_eq!(name, fallback(&target));
    assert!(name.len() <= NAME_MAX, "{}", name.len());
    assert!(top(&target).starts_with(name.split("%~").next().unwrap()));
    assert_laid_out(&env, "out", &record, &target, &name);

    let again = restore(&env, &record, "again", false);
    assert_eq!(again.code, 0, "{}", String::from_utf8_lossy(&again.stderr));
    assert_eq!(observed(&manifest(&env, "again"), &record, &target), name);
    assert_eq!(
        fs::read(env.dir.join("again/manifest.json")).unwrap(),
        fs::read(env.dir.join("out/manifest.json")).unwrap()
    );
}

/// §FS-restore.3 §FS-restore.2 item 7: the bug hunt's disposal, a worktree
/// whose path has 189 bytes and 15 slashes, is no longer refused as an
/// unrepresentable name: it restores, with and without `--allow-partial`.
#[test]
fn the_hunts_deep_worktree_restores_with_or_without_allow_partial() {
    if !has_git() {
        return;
    }
    let env = Env::new("long-name-hunt");
    let base = fs::canonicalize(&env.dir).unwrap();
    let mut dir = base.clone();
    let have = base.as_os_str().len();
    let slashes = base
        .as_os_str()
        .as_bytes()
        .iter()
        .filter(|b| **b == b'/')
        .count();
    if slashes < 14 && have + "/repo".len() + 2 * (14 - slashes) <= 189 {
        // The hunt's shape: padding components, then `/repo`.
        let segs = 15 - slashes - 1;
        let room = 189 - have - "/repo".len() - segs;
        for i in 0..segs {
            let n = room / segs + usize::from(i < room % segs);
            dir.push("a".repeat(n));
        }
    } else {
        // A deeper home already passes it.
        for n in [20, 20, 20, 20, 20, 20, 10] {
            dir.push("a".repeat(n));
        }
    }
    dir.push("repo");
    let wt = worktree(&dir);
    env.scope("demo", &[], &[&wt], &[]);
    let (record, target) = dispose(&env, &wt, &[]);
    assert!(top(&target).len() > NAME_MAX, "{}", top(&target).len());

    for (to, partial) in [("out", false), ("partial", true)] {
        let r = restore(&env, &record, to, partial);
        assert_eq!(r.code, 0, "{to}: {}", String::from_utf8_lossy(&r.stderr));
        let name = observed(&manifest(&env, to), &record, &target);
        assert_eq!(name, fallback(&target));
        assert_laid_out(&env, to, &record, &target, &name);
    }
}

/// §FS-restore.2 item 7.2: two deep worktrees whose paths share a start
/// longer than the kept part restore into one recovery tree under two names
/// that differ by their hash alone.
#[test]
fn two_deep_paths_with_one_long_start_get_two_names() {
    if !has_git() {
        return;
    }
    let env = Env::new("long-name-pair");
    let mut common = fs::canonicalize(&env.dir).unwrap();
    while encoded_len(&common) <= NAME_MAX {
        common.push("a".repeat(20));
    }
    let one = worktree(&common.join("one"));
    let two = worktree(&common.join("two"));
    env.scope("demo", &[], &[&one, &two], &[]);
    let b = env.histor(&["begin", "--scope", "demo", "--repo", one.to_str().unwrap()]);
    assert_eq!(b.code, 0, "{}", String::from_utf8_lossy(&b.stderr));
    let work = b.out().trim().to_string();
    let (r1, t1) = dispose(&env, &one, &["--work", &work]);
    let (r2, t2) = dispose(&env, &two, &["--work", &work]);

    let r = restore(&env, &work, "out", false);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let m = manifest(&env, "out");
    let (n1, n2) = (observed(&m, &r1, &t1), observed(&m, &r2, &t2));
    assert_eq!((n1.clone(), n2.clone()), (fallback(&t1), fallback(&t2)));
    let kept = |n: &str| n.split("%~").next().unwrap().to_string();
    assert_eq!(kept(&n1), kept(&n2));
    assert_ne!(n1, n2);
    for (rec, name) in [(&r1, &n1), (&r2, &n2)] {
        let dir = format!(
            "out/workspace/observations/{}",
            rec.trim_start_matches("record:")
        );
        let n = fs::read_to_string(env.dir.join(dir).join(name).join("n.txt")).unwrap();
        assert_eq!(n, "uncommitted\n");
    }
}
