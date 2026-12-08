//! `histor replica erase-confirm` against the enrollment and the vault it
//! finds (§FS-replica.10 item 2): a frozen epoch and a retired entry are
//! the owner's to erase in, a vault of another scope, a held lock and a
//! target it cannot delete stop it, and each refusal before the store
//! deletes nothing. Only a `failpoints` build reads the self-owned
//! enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use serde_json::{json, Value};

use crate::common::object_path;
use crate::replica_erasure::{code, confirm, epoch, error, kept, B};
use crate::replica_peer::{read_only, tree_hash, verifier, Home};
use crate::replica_wire::ledger;

/// Enrolls `scope` with its row's text changed by `edit`.
fn enroll_as(h: &Home, scope: &str, edit: impl Fn(String) -> String) {
    read_only(
        &h.enrollment,
        edit(h.enrollment_text(&[scope], &verifier())).as_bytes(),
    );
}

/// The `erase_confirmed` lines of the tree's ledger.
fn confirmed(h: &Home) -> Vec<Value> {
    let lines = ledger(h).into_iter();
    lines.filter(|l| l["event"] == "erase_confirmed").collect()
}

fn ended(out: &std::process::Output) -> (Option<i32>, Value) {
    (code(out), error(out)["code"].clone())
}

/// A frozen epoch's targets are deleted as a live one's (D-6); an enrolled
/// epoch with no vault is `scope_unknown`. A retired entry still erases:
/// retiring a machine ends its sessions, not the owner's erasures.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn erase_confirm_erases_in_a_frozen_epoch_and_for_a_retired_entry() {
    let h = Home::new("rx-confirm-frozen");
    let (scope, vault, objects, intent) = epoch(&h, 1);
    let hex = intent.trim_start_matches("record:");
    let frozen = |t: String| t.replace("epoch = 1\nfrozen = []", "epoch = 2\nfrozen = [1]");
    enroll_as(&h, &scope, frozen);
    let out = confirm(&h, &[&scope, "2", hex], &[]);
    assert_eq!(ended(&out), (Some(1), json!("scope_unknown")));
    assert!(out.stdout.is_empty());
    let before = kept(&vault);
    let out = confirm(&h, &[&scope, "1", hex], &[]);
    assert_eq!(
        code(&out),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !object_path(&vault, &objects[0]).exists(),
        "a frozen epoch's"
    );
    assert!(object_path(&vault, &objects[1]).exists());
    assert_eq!(kept(&vault), before);

    assert_eq!(confirmed(&h).len(), 1);

    let h = Home::new("rx-confirm-retired");
    let (scope, vault, objects, intent) = epoch(&h, 1);
    enroll_as(&h, &scope, |t| {
        t.replace("retired = false", "retired = true")
    });
    let hex = intent.trim_start_matches("record:");
    let out = confirm(&h, &[&scope, "1", hex], &[]);
    assert_eq!(
        code(&out),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !object_path(&vault, &objects[0]).exists(),
        "a retired entry's"
    );
    assert_eq!(confirmed(&h).len(), 1);
}

/// Each refusal before the store: the global `--scope`, a umask that masks
/// a bit of 0750, an enrollment the guard refuses, and a uid no entry names.
/// None prints a result, deletes a byte or writes a ledger line.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn erase_confirm_refuses_before_the_store() {
    let h = Home::new("rx-confirm-guard");
    let (scope, vault, _, intent) = epoch(&h, 2);
    let hex = intent.trim_start_matches("record:");
    let before = tree_hash(&vault);
    let run = |cmd: &mut Command| cmd.args([&scope, "1", hex]).output().unwrap();
    let e = h.enrollment.to_str().unwrap();
    let args = [
        "--json",
        "--scope",
        "work",
        "replica",
        "erase-confirm",
        "--enrollment",
        e,
    ];
    let out = run(&mut h.env.command(&args));
    assert_eq!(ended(&out), (Some(2), json!("usage")), "--scope");

    // The histor binary under a umask that masks the group's read or the
    // owner's write, in the test's own scratch home.
    for mask in ["077", "200"] {
        let mut umask = Command::new("sh");
        umask
            .arg("-c")
            .arg(format!("umask {mask}; exec \"$0\" \"$@\""))
            .arg(env!("CARGO_BIN_EXE_histor"))
            .args(["--json", "replica", "erase-confirm", "--enrollment", e])
            .current_dir(&h.env.dir)
            .env("HOME", h.env.dir.join("home"))
            .env("XDG_DATA_HOME", h.env.dir.join("data"))
            .env("XDG_CONFIG_HOME", h.env.dir.join("config"));
        assert_eq!(ended(&run(&mut umask)), (Some(2), json!("usage")), "{mask}");
    }

    let text = h.enrollment_text(&[&scope], &verifier());
    fs::remove_file(&h.enrollment).unwrap();
    fs::write(&h.enrollment, &text).unwrap();
    fs::set_permissions(&h.enrollment, fs::Permissions::from_mode(0o644)).unwrap();
    let out = confirm(&h, &[&scope, "1", hex], &[]);
    assert_eq!(
        ended(&out),
        (Some(2), json!("usage")),
        "a writable enrollment"
    );

    let uid = format!("uid = {}\n", h.uid());
    enroll_as(&h, &scope, |t| {
        t.replace(&uid, &format!("uid = {}\n", h.uid() + 1))
    });
    let out = confirm(&h, &[&scope, "1", hex], &[]);
    assert_eq!(
        ended(&out),
        (Some(1), json!("scope_forbidden")),
        "another uid"
    );
    assert!(out.stdout.is_empty());
    assert_eq!(tree_hash(&vault), before);
    assert!(confirmed(&h).is_empty());
}

/// A vault at an enrolled epoch's path whose genesis is another scope's is
/// `identity_conflict`, exit 1, and nothing is deleted.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn erase_confirm_refuses_a_vault_of_another_scope() {
    let h = Home::new("rx-confirm-identity");
    let (_, vault, objects, intent) = epoch(&h, 2);
    let moved = h.tree.join(format!("{B}.e1"));
    fs::rename(&vault, &moved).unwrap();
    h.enroll(&[B]);
    let before = tree_hash(&moved);
    let out = confirm(&h, &[B, "1", intent.trim_start_matches("record:")], &[]);
    assert_eq!(ended(&out), (Some(1), json!("identity_conflict")));
    assert!(out.stdout.is_empty());
    assert_eq!(tree_hash(&moved), before);
    assert!(objects.iter().all(|o| object_path(&moved, o).exists()));
}

/// The vault lock is waited for as admission waits it, within the bound a
/// `failpoints` build scales: one still held at its end, 60 s scaled to
/// 600 ms, is `lock_failed`, exit 1, no sooner, with nothing deleted; one
/// freed half a second into a wait scaled to 3 s lets the run delete.
/// §FS-replica.10 item 2 §FS-replica.13 item 1
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn erase_confirm_waits_for_the_vault_lock_within_its_bound() {
    use std::time::{Duration, Instant};

    let h = Home::new("rx-confirm-lock");
    let (scope, vault, objects, intent) = epoch(&h, 2);
    let hex = intent.trim_start_matches("record:");
    let lock = || {
        let f = fs::File::open(vault.join("lock")).unwrap();
        f.lock().unwrap();
        f
    };
    let held = lock();
    let start = Instant::now();
    let out = confirm(
        &h,
        &[&scope, "1", hex],
        &[("HISTOR_FAILPOINT", "timers=100")],
    );
    let waited = start.elapsed();
    assert_eq!(ended(&out), (Some(1), json!("lock_failed")));
    assert!(
        waited >= Duration::from_millis(540) && waited < Duration::from_secs(30),
        "lock_failed after {waited:?}, not after the scaled 60 s wait"
    );
    assert!(objects.iter().all(|o| object_path(&vault, o).exists()));
    drop(held);
    let held = lock();
    let freed = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        drop(held);
    });
    let start = Instant::now();
    let out = confirm(
        &h,
        &[&scope, "1", hex],
        &[("HISTOR_FAILPOINT", "timers=20")],
    );
    let waited = start.elapsed();
    freed.join().unwrap();
    assert_eq!(
        code(&out),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        waited >= Duration::from_millis(450),
        "deleted after {waited:?}, under a held lock"
    );
    assert!(objects.iter().all(|o| !object_path(&vault, o).exists()));
}

/// A target it cannot delete is `io_failed`, exit 1, after the result of
/// the deletion before it (§FS-cli.5 item 1), and writes no ledger line;
/// the rerun, once it can, completes it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_target_it_cannot_delete_is_io_failed_after_the_result_of_one_it_did() {
    let h = Home::new("rx-confirm-eacces");
    let (scope, vault, mut objects, intent) = epoch(&h, 2);
    let hex = intent.trim_start_matches("record:");
    objects.sort();
    let shard = object_path(&vault, &objects[1])
        .parent()
        .unwrap()
        .to_path_buf();
    let mode = fs::metadata(&shard).unwrap().permissions();
    assert_ne!(object_path(&vault, &objects[0]).parent(), Some(&*shard));
    fs::set_permissions(&shard, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(shard.join("probe"), b"").is_ok() {
        // Permissions do not bind this user (root): nothing to provoke.
        let _ = fs::remove_file(shard.join("probe"));
        fs::set_permissions(&shard, mode).unwrap();
        return;
    }
    let out = confirm(&h, &[&scope, "1", hex], &[]);
    fs::set_permissions(&shard, mode).unwrap();
    assert_eq!(ended(&out), (Some(1), json!("io_failed")));
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (&r["status"], &r["record"]),
        (&json!("noop"), &json!(intent))
    );
    assert!(
        !object_path(&vault, &objects[0]).exists(),
        "the first is gone"
    );
    assert!(object_path(&vault, &objects[1]).exists());
    assert!(confirmed(&h).is_empty());
    assert_eq!(code(&confirm(&h, &[&scope, "1", hex], &[])), Some(0));
    assert!(objects.iter().all(|o| !object_path(&vault, o).exists()));
    assert_eq!(confirmed(&h).len(), 1);
}
