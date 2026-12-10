//! Publishing a witness checkpoint to its endpoint: what an endpoint already
//! holds decides whether a checkpoint is written. §FS-witness.2 §FS-witness.3

use std::fs;
use std::path::Path;

use crate::common::Env;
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
