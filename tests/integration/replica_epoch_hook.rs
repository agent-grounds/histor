//! The commit-msg hook beside a replica epoch whose control fails
//! (§FS-hook.1 item 4, §FS-replica.11 item 5): the epoch that enrolls the
//! worktree, or one the lookup of the scope that recorded the work reads,
//! leaves the commit without a trailer, is not blocked and says
//! `epoch_control_invalid` rather than pass it over or answer from another
//! scope; once the control verifies, the trailer is added.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::common::{append, canonical, head, read_record, sha256, Env, Run, WORK_B};
use crate::fixture::{has_git, repo};
use crate::replica_epoch_readers::reader_verifier;

/// Makes `name` epoch 1 of a replica: its control, signed, in a directory
/// its scope file's `[replica]` table names. The control's signature.
fn epoch(env: &Env, name: &str) -> PathBuf {
    let vault = env.vault(name);
    let scope = read_record(&vault, &head(&vault))["scope"].clone();
    let control = canonical(&json!({
        "schema": "histor.epoch.v1", "scope": scope, "old_epoch": null, "old_head": null,
        "receipted": null, "corrected": null, "epoch": "1", "endpoint": "demo-m1.e1",
        "rejected": [], "carried": [],
    }));
    let dir = env.dir.join(format!("{name}-epoch"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("epoch.json"), &control).unwrap();
    fs::write(dir.join("epoch.json.sig"), sha256(&control)).unwrap();
    let file = env.scope_file(name);
    let text = fs::read_to_string(&file).unwrap();
    let table = format!(
        "\n[replica]\ncontrol = \"{}\"\ncontrol_verifier = \"{}\"\nepoch = 1\n",
        dir.display(),
        reader_verifier()
    );
    fs::write(&file, text + &table).unwrap();
    dir.join("epoch.json.sig")
}

/// `hook commit-msg` on "Subject\n" in `tree`, bound to `WORK_B` there.
fn hook(env: &Env, tree: &Path) -> Run {
    let msg = env.dir.join("MSG");
    fs::write(&msg, "Subject\n").unwrap();
    let bound = [
        ("HISTOR_WORK", WORK_B),
        ("HISTOR_WORKTREE", tree.to_str().unwrap()),
    ];
    let args = ["hook", "commit-msg", msg.to_str().unwrap()];
    env.histor_in(tree, &args, &bound, b"")
}

/// The message unchanged, exit 0, and `epoch_control_invalid` said with
/// `exit_code` 0.
fn said(r: &Run) {
    assert_eq!((r.code, r.out().as_str()), (0, "Subject\n"), "not blocked");
    let e = r.error();
    let got = (&e["code"], &e["exit_code"], &e["operation"]);
    assert_eq!(
        got,
        (&json!("epoch_control_invalid"), &json!(0), &json!("hook"))
    );
}

fn trailed(r: &Run) {
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.out(), format!("Subject\n\nHistor-Work: {WORK_B}\n"));
    assert!(
        r.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
}

/// The scope that enrolls the worktree is a replica epoch: its trailer is
/// added while the control verifies, and once the signature fails the
/// failure is said.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_enrolling_epoch_whose_control_fails_is_said() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-epoch-enrolled");
    let app = repo(&env.dir.join("app"), "sha1");
    env.scope("demo", &[], &[&app], &[]);
    let sig = epoch(&env, "demo");
    trailed(&hook(&env, &app));
    fs::write(&sig, "0".repeat(64)).unwrap();
    said(&hook(&env, &app));
}

/// In a worktree no scope enrolls, the lookup reads both authorized scopes:
/// while `demo` is an epoch whose control fails, it never answers from
/// `work`, whose vault records the work, and says the failure; once the
/// control verifies, `work` adds the trailer.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_lookup_never_answers_from_another_scope_beside_a_failing_control() {
    if !has_git() {
        return;
    }
    let env = Env::new("hook-epoch-lookup");
    let scratch = repo(&env.dir.join("scratch"), "sha1");
    env.scope("demo", &[&env.dir.join("plans")], &[], &[]);
    env.scope("work", &[&env.dir.join("plans2")], &[], &[]);
    append(&env.vault("work"), &[WORK_B], Some(b"work's\n"));
    let sig = epoch(&env, "demo");
    let good = fs::read(&sig).unwrap();
    fs::write(&sig, "0".repeat(64)).unwrap();
    said(&hook(&env, &scratch));
    fs::write(&sig, good).unwrap();
    trailed(&hook(&env, &scratch));
}
