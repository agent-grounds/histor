//! The scope image of a replica epoch is an epoch package (§FS-restore.6):
//! the v1 vault and `epoch/` beside it, staged together and published by
//! one no-replace rename, or refused as unauthorized before anything is
//! staged. A restored origin names `epoch/` in its `[replica] control`, so
//! the owner erases the carried targets its chain references, `keep` and
//! `reindex` never bring back the rest, and a home re-enrolled from it
//! carries its carried set forward (§FS-replica.11 items 1 and 5). No
//! `store`, `sources` or `restore` file knows the replica (§AR-crate.3).

use std::fs;
use std::path::{Path, PathBuf};

use crate::common::{head, object_path, Env, Run};
use crate::replica_epoch_readers::{oid, reader_verifier, Epoch, X, Y};
#[cfg(feature = "failpoints")]
use crate::replica_peer::{tree_hash, Home};

/// `restore --scope-image` of `e` into `to`.
fn image(e: &Epoch, to: &Path, env: &[(&str, &str)]) -> Run {
    let to = to.to_str().unwrap();
    let args = [
        "--json",
        "restore",
        "--scope",
        "demo",
        "--scope-image",
        "--to",
        to,
    ];
    e.env.histor_with(&args, env)
}

/// The sorted names under `dir`.
fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    out.sort();
    out
}

/// Every record file under a vault, by relative path.
fn records(vault: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for shard in fs::read_dir(vault.join("records/sha256")).unwrap() {
        for f in fs::read_dir(shard.unwrap().path()).unwrap() {
            out.push(f.unwrap().path().strip_prefix(vault).unwrap().to_path_buf());
        }
    }
    out.sort();
    out
}

/// §FS-restore.6: the image of an epoch is `<scope_id>.e2/`, its chain and
/// head the vault's, and `epoch/` holding the four files byte for byte;
/// X's bytes are in neither. Without any one of the four, or with a control
/// that does not verify, restore refuses `epoch_control_invalid` and
/// publishes nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_image_of_an_epoch_is_a_package_beside_its_unchanged_vault() {
    let e = Epoch::new("epoch-package");
    let to = e.env.dir.join("package");
    let r = image(&e, &to, &[]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let vault = to.join(format!("{}.e2", e.scope));
    let mut want = vec![format!("{}.e2", e.scope), "epoch".into()];
    want.sort();
    assert_eq!(names(&to), want);
    assert_eq!(head(&vault), head(&e.vault));
    assert_eq!(records(&vault), records(&e.vault));
    assert!(!object_path(&vault, &oid(X)).exists());
    let files = [
        "epoch.json",
        "epoch.json.sig",
        "manifest.json",
        "witness.jsonl",
    ];
    assert_eq!(names(&to.join("epoch")), files.map(String::from).to_vec());
    for f in files {
        let (got, want) = (fs::read(to.join("epoch").join(f)), fs::read(e.dir.join(f)));
        assert_eq!(got.unwrap(), want.unwrap(), "{f}");
    }
    for f in files {
        let held = fs::read(e.dir.join(f)).unwrap();
        fs::remove_file(e.dir.join(f)).unwrap();
        let to = e.env.dir.join(format!("without-{f}"));
        let r = image(&e, &to, &[]);
        assert_eq!(r.code, 1, "{f}: {}", r.out());
        assert_eq!(r.error()["code"], "epoch_control_invalid", "{f}");
        assert!(!to.exists(), "{f}: nothing is published");
        fs::write(e.dir.join(f), held).unwrap();
    }
    assert!(names(&e.env.dir)
        .iter()
        .all(|n| !n.contains("histor-staging")));
}

/// §FS-restore.6 §FS-restore.3 §FS-acceptance.7 item 6: a restore stopped
/// between staging both parts and the rename publishes neither and leaves
/// nothing but its staging directory, which the next restore reclaims as it
/// publishes; the epoch's vault is read, never written.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_crash_before_the_rename_publishes_neither_part() {
    let e = Epoch::new("epoch-package-crash");
    let to = e.env.dir.join("package");
    let (before, vault) = (names(&e.env.dir), tree_hash(&e.vault));
    let r = image(&e, &to, &[("HISTOR_FAILPOINT", "restore.before_publish")]);
    assert_eq!(
        r.code,
        -1,
        "it aborted: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    assert!(!to.exists());
    let new: Vec<String> = (names(&e.env.dir).into_iter())
        .filter(|n| !before.contains(n))
        .collect();
    let staging = |n: &String| n.starts_with(".package.histor-staging-");
    assert!(new.len() == 1 && new.iter().all(staging), "left {new:?}");
    let r = image(&e, &to, &[]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert!(!names(&e.env.dir).iter().any(staging), "reclaimed");
    assert_eq!(tree_hash(&e.vault), vault);
}

/// A restored origin of `e`'s package: its own home whose scope file `demo`
/// is `e`'s, naming the package's `epoch/`; and the package's vault.
fn restored(e: &Epoch, tag: &str) -> (Env, PathBuf) {
    let to = e.env.dir.join("package");
    assert_eq!(image(e, &to, &[]).code, 0);
    let env = Env::new(tag);
    let file = env.scope_file("demo");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = fs::read_to_string(e.env.scope_file("demo")).unwrap();
    let ours = format!("control = \"{}\"", to.join("epoch").display());
    let theirs = format!("control = \"{}\"", e.dir.display());
    fs::write(&file, text.replace(&theirs, &ours)).unwrap();
    assert!(fs::read_to_string(&file)
        .unwrap()
        .contains(&reader_verifier()));
    (env, to.join(format!("{}.e2", e.scope)))
}

/// §FS-replica.11 item 5 §FS-restore.6 §FS-erase.1 item 1: after a restore
/// the owner erases X, which its chain references, natively; Y, carried
/// and referenced by nothing, is refused `erased` by `keep`, and `reindex`
/// does not bring it back.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn after_a_restore_the_owner_erases_what_the_chain_references() {
    let e = Epoch::new("epoch-restored");
    let (env, vault) = restored(&e, "epoch-restored-origin");
    let store = vault.to_str().unwrap();
    let g = ["--json", "--scope", "demo", "--store", store];
    let run = |args: &[&str]| env.histor(&[&g[..], args].concat());
    let erase = run(&["erase", &oid(X), "--reason", "carried"]);
    assert_eq!(erase.code, 0, "{}", String::from_utf8_lossy(&erase.stderr));
    let again = run(&["erase", &oid(Y), "--reason", "carried"]);
    assert_eq!(
        again.code,
        2,
        "Y is neither held nor named: {}",
        again.out()
    );
    let root = e.env.dir.join("plans/p1");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.rhei.md"), "# Plan\n").unwrap();
    fs::write(root.join("y.txt"), Y).unwrap();
    for _ in 0..2 {
        let keep = run(&["--offline", "keep", root.to_str().unwrap()]);
        assert_eq!(keep.code, 1, "{}", keep.out());
        assert_eq!(keep.error()["code"], "erased");
        assert_eq!(run(&["reindex"]).code, 0);
        assert!(!object_path(&vault, &oid(Y)).exists());
    }
    let verify = run(&["verify"]);
    assert_eq!(verify.code, 0, "{}", verify.out());
}

/// §AR-crate.3: `store`, `sources` and `restore` never depend on `replica`;
/// the carried set reaches them as a value.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn no_store_sources_or_restore_file_imports_the_replica() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut todo: Vec<PathBuf> = ["store", "sources", "restore"]
        .iter()
        .map(|d| src.join(d))
        .collect();
    while let Some(dir) = todo.pop() {
        for f in fs::read_dir(&dir).unwrap() {
            let p = f.unwrap().path();
            if p.is_dir() {
                todo.push(p);
                continue;
            }
            let text = fs::read_to_string(&p).unwrap();
            for needle in ["crate::replica", "super::replica", "super::super::replica"] {
                assert!(!text.contains(needle), "{} names {needle}", p.display());
            }
        }
    }
}

/// A fresh home that enrolls `e`'s scope, pinning its records' policy, with
/// an epoch 1 control carrying `carried`: the home and the policy's bytes.
#[cfg(feature = "failpoints")]
fn re_enrolled(e: &Epoch, tag: &str, carried: &serde_json::Value) -> (Home, Vec<u8>) {
    use crate::common::{canonical, sha256};
    use crate::replica_peer::{read_only, verifier};
    use serde_json::json;

    let h = Home::new(tag);
    let policy = canonical(&json!({"schema": "histor.policy.v1",
                                   "scope": {"name": "synthetic", "sources": {"rhei": true}}}));
    let pinned = format!("policies = [\"{}\"]", sha256(&policy));
    let text = h
        .enrollment_text(&[&e.scope], &verifier())
        .replace("policies = []", &pinned);
    read_only(&h.enrollment, text.as_bytes());
    h.control(
        &e.scope,
        &canonical(&json!({
            "schema": "histor.epoch.v1", "scope": e.scope, "old_epoch": null,
            "old_head": null, "receipted": null, "corrected": null, "epoch": "1",
            "endpoint": "demo-m2.e1", "rejected": [], "carried": carried,
        })),
    );
    (h, policy)
}

/// The carried set of the package beside `vault`.
#[cfg(feature = "failpoints")]
fn carried(vault: &Path) -> serde_json::Value {
    let bytes = fs::read(vault.with_file_name("epoch/epoch.json")).unwrap();
    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["carried"].clone()
}

/// §FS-replica.11 item 1 §FS-restore.6: a home re-enrolled from the
/// package carries its carried set forward in its first epoch's control:
/// a sender offering the restored chain, whose first record names X, is
/// never asked for X.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_home_re_enrolled_from_a_package_keeps_its_carried_set() {
    use crate::common::{read_record, record_path};
    use crate::replica_chain::objects;
    use crate::replica_epoch_readers::KEPT;
    use crate::replica_peer::offered;
    use crate::replica_wire::{bye, receipt, Peer};

    let e = Epoch::new("epoch-re-enrolled");
    let (_, vault) = restored(&e, "epoch-re-enrolled-origin");
    let (h, policy) = re_enrolled(&e, "epoch-re-enrolled-home", &carried(&vault));
    let tip = head(&vault);
    let first = read_record(&vault, &tip)["parent"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(first, e.rx);
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&e.scope, Some((2, &tip)), &["capture"])]);
    let have = objects(&[&policy, KEPT]);
    let mut asked = Vec::new();
    for r in [&first, &tip] {
        let bytes = fs::read(record_path(&vault, r)).unwrap();
        asked.extend(p.record(&bytes, &have).unwrap().concat());
    }
    assert!(!asked.contains(&oid(X)), "{asked:?}");
    assert_eq!(receipt(&p.commit()).0, 2);
    p.next();
    bye(p);
}

/// §FS-restore.6 §FS-replica.5 item 2: the restored origin's own sender,
/// which learns no carried set at a re-enrolled home's first epoch, meets
/// X's missing bytes, `bytes_missing`, and sends nothing until the owner
/// erases X; then the restored chain goes to the home, which never holds X.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_restored_origin_sends_once_its_owner_erases_the_carried_targets() {
    use crate::replica_sender::Origin;
    use crate::replica_wire::object_file;

    let e = Epoch::new("epoch-restored-send");
    let (env, vault) = restored(&e, "epoch-restored-send-origin");
    let (h, _) = re_enrolled(&e, "epoch-restored-send-home", &carried(&vault));
    let store = vault.to_str().unwrap().to_string();
    let o = Origin::with(env, vault.clone());
    let enrollment = h.enrollment.to_str().unwrap();
    let via = [
        "--via",
        env!("CARGO_BIN_EXE_histor"),
        "replica",
        "receive",
        "--enrollment",
    ];
    let send = || {
        let out = o
            .command(&[&via[..], &[enrollment]].concat())
            .output()
            .unwrap();
        (out.status.code(), o.logged().remove(0))
    };
    let (code, result) = send();
    assert_eq!(
        (code, &result["code"]),
        (Some(1), &serde_json::json!("bytes_missing"))
    );
    let e1 = h.tree.join(format!("{}.e1", e.scope));
    assert!(!e1.join("HEAD").exists(), "nothing was sent");
    let g = ["--json", "--scope", "demo", "--store", &store];
    let erase = o
        .env
        .histor(&[&g[..], &["erase", &oid(X), "--reason", "carried"]].concat());
    assert_eq!(erase.code, 0, "{}", erase.out());
    let (code, result) = send();
    assert_eq!(
        (code, &result["status"]),
        (Some(0), &serde_json::json!("sent")),
        "{result}"
    );
    assert_eq!(head(&e1), head(&vault));
    assert!(!object_file(&e1, &oid(X)).exists());
}
