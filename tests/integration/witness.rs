//! Publishing a witness checkpoint to its endpoint: what an endpoint already
//! holds decides whether a checkpoint is written. §FS-witness.2 §FS-witness.3

use std::fs;
use std::path::Path;

use crate::common::{append, set_head, Env, WORK_A, WORK_B};
use crate::fixture::{git, has_git};

/// The scope `demo` with its witness in `mode` at `path`.
fn witnessed(env: &Env, mode: &str, path: &Path) {
    env.init("demo");
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap().replace(
        "mode = \"off\"",
        &format!("mode = \"{mode}\"\npath = \"{}\"", path.display()),
    );
    fs::write(&file, text).unwrap();
}

fn publish(env: &Env) -> crate::common::Run {
    env.histor(&["--json", "keep", "--scope", "demo", "--publish-witness"])
}

/// §FS-witness.3 item 3: a `git-backup` endpoint is what its repository has
/// committed. A publication whose commit failed left its checkpoint in the
/// working tree only, so the next one still commits it rather than finding
/// it there and committing nothing.
#[test]
fn a_git_backup_checkpoint_whose_commit_failed_is_committed_next() {
    if !has_git() {
        return;
    }
    let env = Env::new("witness-git");
    let repo = env.dir.join("witness");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    witnessed(&env, "git-backup", &repo);
    let lock = repo.join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    let failed = publish(&env);
    assert_eq!(failed.code, 1, "{}", failed.out());
    assert_eq!(failed.error()["code"], "witness_failed");
    fs::remove_file(&lock).unwrap();

    let r = publish(&env);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(r.json()["witness"]["state"], "published");
    let last = env.vault("demo").join("witness/last-published.json");
    assert_eq!(
        git(&repo, &["show", "HEAD:histor-witness.json"]),
        fs::read_to_string(last).unwrap().trim_end(),
        "the checkpoint is committed"
    );
    assert_eq!(git(&repo, &["rev-list", "--count", "HEAD"]), "1");
}

/// §FS-witness.2 item 3 §DF-witness-endpoint-last-line: an endpoint whose
/// last line is a torn append holds no checkpoint verify could place, so a
/// chain rolled back below the endpoint's last checkpoint still publishes
/// nothing past it, and nothing is glued onto the fragment.
#[test]
fn a_torn_last_line_admits_no_checkpoint() {
    let env = Env::new("witness-torn");
    let log = env.dir.join("witness.log");
    witnessed(&env, "append-only", &log);
    let vault = env.vault("demo");
    let one = append(&vault, &[WORK_A], None);
    append(&vault, &[WORK_B], None);
    let r = publish(&env);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    set_head(&vault, &one);
    append(&vault, &[WORK_A, WORK_B], None);
    let refused = publish(&env);
    assert_eq!(refused.code, 1, "{}", refused.out());
    assert_eq!(refused.error()["code"], "witness_failed");

    let mut torn = fs::read(&log).unwrap();
    torn.extend_from_slice(b"{\"head\":\"record:0000");
    fs::write(&log, &torn).unwrap();
    let r = publish(&env);
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "witness_failed");
    assert_eq!(fs::read(&log).unwrap(), torn, "nothing is appended");
}

/// §FS-witness.3 item 3 §DF-witness-endpoint-last-line: a last checkpoint
/// whose line feed was never written is whole, and the next checkpoint still
/// goes on a line of its own, which verify reads as `equal`.
#[test]
fn a_checkpoint_after_a_missing_line_feed_has_its_own_line() {
    let env = Env::new("witness-lf");
    let log = env.dir.join("witness.log");
    witnessed(&env, "append-only", &log);
    let r = publish(&env);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let text = fs::read_to_string(&log).unwrap();
    fs::write(&log, text.trim_end()).unwrap();
    append(&env.vault("demo"), &[WORK_A], None);
    let r = publish(&env);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let text = fs::read_to_string(&log).unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    let w = log.to_str().unwrap();
    let v = env.histor(&["--json", "verify", "--scope", "demo", "--witness-file", w]);
    assert_eq!(v.json()["witness"]["state"], "equal", "{}", v.out());
}
