//! The durable append (§FS-append): a failure after `HEAD` moved is still a
//! changed store, and says so (§FS-cli.5).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use serde_json::{json, Value};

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
