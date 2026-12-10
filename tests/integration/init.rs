//! `histor init`: the vault, its genesis and the scope file
//! (§FS-init, §FS-vault.1, §FS-records.3), repeats and conflicts
//! (§FS-init.2), and the global option rules (§FS-cli.2, §FS-cli.7).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use crate::common::{head, read_record, record_path, sha256, Env};

/// §FS-init.1 §FS-vault.1 §FS-records.3 §FS-output.3
#[test]
fn init_creates_the_vault_its_genesis_and_the_scope_file() {
    let env = Env::new("init");
    let r = env.histor(&["init", "demo", "--json"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert!(r.stderr.is_empty());
    let result = r.json();
    let vault = env.vault("demo");
    let g = head(&vault);
    assert_eq!(result["schema"], "histor.result.v1");
    assert_eq!(result["operation"], "init");
    assert_eq!(result["status"], "unheld", "genesis holds no target bytes");
    assert_eq!(result["record"], g.as_str());
    assert_eq!(result["receipt"], serde_json::Value::Null);

    assert_eq!(
        fs::read(vault.join("VAULT_FORMAT")).unwrap(),
        b"histor.vault.v1\n"
    );
    assert_eq!(
        fs::metadata(&vault).unwrap().permissions().mode() & 0o777,
        0o700
    );
    for dir in [
        "objects/sha256",
        "records/sha256",
        "refs/work",
        "index",
        "tmp",
    ] {
        assert!(vault.join(dir).is_dir(), "{dir}");
    }
    assert!(vault.join("lock").is_file());
    let raw_head = fs::read_to_string(vault.join("HEAD")).unwrap();
    assert!(raw_head.starts_with("record:") && raw_head.ends_with('\n') && raw_head.len() == 72);

    // §FS-vault.2: to check a record, hash the file.
    let bytes = fs::read(record_path(&vault, &g)).unwrap();
    assert_eq!(format!("record:{}", sha256(&bytes)), g);
    let genesis = read_record(&vault, &g);
    assert_eq!(genesis["kind"], "genesis");
    assert_eq!(genesis["seq"], "0");
    assert_eq!(genesis["parent"], serde_json::Value::Null);

    let scope_file = fs::read_to_string(env.scope_file("demo")).unwrap();
    assert!(scope_file.contains("schema             = \"histor.scope.v1\""));
    assert!(scope_file.contains(&format!(
        "scope_id           = \"{}\"",
        genesis["scope"].as_str().unwrap()
    )));
    assert!(scope_file.contains("mode = \"off\""));
    assert!(!env.dir.join("home").join(".git").exists());
}

/// §FS-init.2
#[test]
fn an_identical_init_is_a_noop_and_a_conflicting_one_is_exit_2() {
    let env = Env::new("reinit");
    let vault = env.init("demo");
    let g = head(&vault);
    let before = fs::read(env.scope_file("demo")).unwrap();

    let again = env.histor(&["init", "demo", "--json"]);
    assert_eq!(again.code, 0);
    assert_eq!(again.json()["status"], "noop");
    assert_eq!(again.json()["record"], g.as_str());
    assert_eq!(
        fs::read(env.scope_file("demo")).unwrap(),
        before,
        "scope_id is not minted again"
    );

    let conflict = env.histor(&["init", "demo", "--sources", "rhei"]);
    assert_eq!(conflict.code, 2);
    assert!(
        conflict.stdout.is_empty(),
        "nothing changed, so stdout is empty"
    );
    let e = conflict.error();
    assert_eq!(e["code"], "identity_conflict");
    assert_eq!(e["exit_code"], 2);
    assert_eq!(e["operation"], "init");
    assert_eq!(fs::read(env.scope_file("demo")).unwrap(), before);
    assert_eq!(head(&vault), g);
}

/// §FS-init.2: two inits of one scope at once end as one scope. Each waits
/// on the vault's lock for its genesis, the second having found the scope
/// file the first wrote; whichever writes the genesis, the other matches it,
/// so both exit 0 with that genesis, and the scope file and the vault name
/// the same scope.
#[test]
fn concurrent_inits_of_one_scope_agree_on_its_identity() {
    let env = Env::new("init-race");
    let vault = env.vault("demo");
    fs::create_dir_all(&vault).unwrap();
    fs::write(vault.join("lock"), "").unwrap();
    let init = || env.command(&["init", "demo", "--json"]);
    let Some(runs) = crate::common::racing(&vault.join("lock"), vec![init(), init()]) else {
        return;
    };
    let genesis = head(&vault);
    for r in &runs {
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(r.json()["record"], genesis.as_str(), "{}", r.out());
    }
    let statuses: Vec<String> = runs
        .iter()
        .map(|r| r.json()["status"].to_string())
        .collect();
    assert!(statuses.contains(&"\"unheld\"".to_string()), "{statuses:?}");
    let text = fs::read_to_string(env.scope_file("demo")).unwrap();
    let id = read_record(&vault, &genesis)["scope"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        text.contains(&format!("scope_id           = \"{id}\"")),
        "{text}"
    );
    let log = env.histor(&["log", "--scope", "demo"]);
    assert_eq!(log.code, 0, "{}", String::from_utf8_lossy(&log.stderr));
}

/// A repeat reports the receipt the first call reported: a genesis confers
/// no custody, so the receipt is null on creation and on the identical
/// repeat, and a reindex, which matches `HEAD`, names no receipt either.
/// §FS-init.2 §FS-output.3 §DF-noop-receipt
#[test]
fn a_repeated_init_reports_the_same_null_receipt() {
    let env = Env::new("reinit-receipt");
    let first = env.histor(&["init", "demo", "--json"]);
    assert_eq!(first.code, 0, "{}", String::from_utf8_lossy(&first.stderr));
    let again = env.histor(&["init", "demo", "--json"]);
    assert_eq!(again.code, 0, "{}", String::from_utf8_lossy(&again.stderr));
    let (first, again) = (first.json(), again.json());
    assert_eq!(
        (&first["status"], &again["status"]),
        (&serde_json::json!("unheld"), &serde_json::json!("noop"))
    );
    assert_eq!(again["record"], first["record"]);
    assert_eq!(first["receipt"], serde_json::Value::Null);
    assert_eq!(
        again["receipt"], first["receipt"],
        "same genesis, same receipt"
    );

    let reindex = env.histor(&["reindex", "--scope", "demo", "--json"]);
    assert_eq!(
        reindex.code,
        0,
        "{}",
        String::from_utf8_lossy(&reindex.stderr)
    );
    let reindex = reindex.json();
    assert_eq!(reindex["status"], "noop");
    assert_eq!(reindex["record"], first["record"]);
    assert_eq!(reindex["receipt"], serde_json::Value::Null);
}

/// §FS-init.1
#[test]
fn init_refuses_invalid_names_and_a_vault_without_its_scope_file() {
    let env = Env::new("badname");
    for name in ["Demo", "1demo", "de_mo", "-x"] {
        let r = env.histor(&["init", name]);
        assert_eq!(r.code, 2, "{name}");
        assert_eq!(r.error()["code"], "usage");
    }
    let store = env.dir.join("elsewhere");
    env.init("one");
    fs::rename(env.vault("one"), &store).unwrap();
    let r = env.histor(&["init", "two", "--store", store.to_str().unwrap()]);
    assert_eq!(r.code, 2);
    assert_eq!(r.error()["code"], "identity_conflict");
}

/// §FS-init.1 items 3-4 §FS-scope-file.2
#[test]
fn init_enrolls_plan_roots_repositories_and_sources() {
    let env = Env::new("enroll");
    let repo = env.dir.join("app");
    fs::create_dir_all(&repo).unwrap();
    let git = std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(&repo)
        .status();
    if !git.is_ok_and(|s| s.success()) {
        eprintln!("git is unavailable; skipping");
        return;
    }
    let r = env.histor(&[
        "init",
        "demo",
        "--plan-root",
        "plans",
        "--repo",
        repo.to_str().unwrap(),
        "--sources",
        "both",
    ]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let text = fs::read_to_string(env.scope_file("demo")).unwrap();
    let plans = env.dir.join("plans");
    assert!(text.contains("[origins.local]"));
    assert!(text.contains(&format!("plan_roots = [\"{}\"]", plans.display())));
    assert!(text.contains("[repositories.app]"));
    assert!(text.contains("id            = \"local:"));
    assert!(text.contains("profile = \"combined-v1\""));
    assert!(
        text.contains("agents                   = [\"claude-code\", \"codex\", \"antigravity\"]")
    );
    assert!(
        !repo.join(".git/hooks/commit-msg").exists(),
        "init installs no hooks"
    );
    let again = env.histor(&[
        "init",
        "demo",
        "--plan-root",
        "plans",
        "--repo",
        repo.to_str().unwrap(),
        "--sources",
        "both",
    ]);
    assert_eq!(again.code, 0);
    assert_eq!(again.json_text_status(), "noop");
}

/// §FS-cli.2 item 4 §FS-cli.7 §FS-identifiers.6 §FS-cli.6
#[test]
fn global_rules_and_dropped_options() {
    let env = Env::new("globals");
    env.init("demo");
    for args in [
        &["--json", "--format", "json", "log"][..],
        &["log", "--format", "pr"],
        &["log", "--kind", "capture"],
        &["init", "demo", "--root", "x"],
        &["verify", "--strict-index"],
        &["trace", "--line", "a.rs:1", "--work", "w"],
        &["trace", "pr:#1", "--projection", "1.0"],
        &["link", "a", "b", "--as", "for-matter"],
    ] {
        let r = env.histor(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stdout.is_empty());
        assert_eq!(r.error()["code"], "usage", "{args:?}");
    }
}

/// §FS-output.5: a usage refusal says what it needs in `detail`, so a
/// missing required argument is named, not cut off after the colon.
#[test]
fn a_missing_required_argument_is_named_in_the_detail() {
    let env = Env::new("missingarg");
    env.init("demo");
    let to = env.dir.join("never");
    for (args, needed) in [
        (&["show"][..], "<SELECTOR>"),
        (
            &["restore", "--to", to.to_str().unwrap()],
            "<SELECTOR|--scope-image>",
        ),
    ] {
        let r = env.histor(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stdout.is_empty());
        let e = r.error();
        assert_eq!(e["code"], "usage", "{args:?}");
        let want = format!("the following required arguments were not provided: {needed}");
        assert_eq!(e["detail"], want, "{args:?}");
    }
}

/// §FS-cli.3 item 2
#[test]
fn an_explicit_scope_outside_the_authorized_ones_is_exit_2() {
    let env = Env::new("authz");
    env.init("demo");
    let r = env.histor_with(&["log", "--scope", "demo"], &[("HISTOR_SCOPES", "other")]);
    assert_eq!(r.code, 2);
    assert_eq!(r.error()["code"], "scope_forbidden");
}

/// §FS-cli.3 item 4: a name with no scope file and no vault is unknown, exit
/// 2, whether `--scope` or `HISTOR_SCOPES` names it; a known scope whose vault
/// is missing or moved is unknown too, but operational, exit 1.
#[test]
fn an_unknown_scope_name_is_exit_2_and_a_missing_vault_exit_1() {
    let env = Env::new("unknown-scope");
    let sel = "rhei:local/00000000000000000000000000000000";
    for (args, vars) in [
        (vec!["trace", "--scope", "nosuch", sel], vec![]),
        (vec!["log", "--json"], vec![("HISTOR_SCOPES", "nosuch")]),
    ] {
        let r = env.histor_with(&args, &vars);
        assert_eq!(r.code, 2, "{args:?}: {}", r.out());
        let e = r.error();
        assert_eq!(e["code"], "scope_unknown", "{args:?}: {e}");
        assert_eq!(e["exit_code"], 2);
        assert!(e["detail"].as_str().unwrap().contains("nosuch"), "{e}");
    }

    let vault = env.init("mv");
    std::fs::rename(&vault, env.dir.join("moved")).unwrap();
    for args in [
        vec!["verify", "--scope", "mv", "--json"],
        vec!["log", "--json"],
    ] {
        let r = env.histor(&args);
        assert_eq!(r.code, 1, "{args:?}: {}", r.out());
        let e = r.error();
        assert_eq!(e["code"], "scope_unknown", "{args:?}: {e}");
        assert_eq!(e["exit_code"], 1);
        assert!(r.stdout.is_empty());
    }
}

trait TextStatus {
    fn json_text_status(&self) -> String;
}

impl TextStatus for crate::common::Run {
    /// The `status` line of a text result.
    fn json_text_status(&self) -> String {
        self.out()
            .lines()
            .find_map(|l| l.strip_prefix("status "))
            .unwrap_or_default()
            .to_string()
    }
}

/// An origin is a rhei source: `init --plan-root` with a `--sources` that
/// does not enroll rhei writes nothing, and a scope file that declares an
/// origin under `rhei = false` refuses, so `keep --all` holds no root there.
/// §FS-init.1 item 3 §FS-scope-file.3 item 5 §DF-origin-needs-rhei
#[test]
fn a_plan_root_needs_rhei_enrolled() {
    let env = Env::new("origin-needs-rhei");
    let plans = env.dir.join("plans");
    crate::fixture::rhei_root(
        &plans.join("a"),
        "s-1",
        &env.dir
            .join("h/.codex/sessions/2026/11/28/rollout-x-s-1.jsonl"),
    );
    let p = plans.to_str().unwrap();
    for sources in [&["--sources", "agents"][..], &[]] {
        let mut args = vec!["init", "demo", "--plan-root", p];
        args.extend(sources);
        let r = env.histor(&args);
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(r.error()["code"], "usage");
        assert!(r.error()["detail"].as_str().unwrap().contains("rhei"));
        assert!(!env.scope_file("demo").exists(), "nothing is written");
        assert!(!env.vault("demo").exists(), "nothing is written");
    }

    env.scope(
        "edited",
        &[&plans],
        &[],
        &[(
            "rhei                     = true",
            "rhei                     = false",
        )],
    );
    let r = env.histor(&["keep", "--scope", "edited", "--all", "--json"]);
    assert_eq!(r.code, 2, "{}", r.out());
    assert!(r.error()["detail"].as_str().unwrap().contains("rhei"));
    let r = env.histor(&["--scope", "edited", "log"]);
    assert_eq!(r.code, 2, "every command reads the scope file the same way");
}
