//! A live rhei root's file gone between the walk and its staging, as a
//! running plan's temporary file is renamed away. Synthetic data only.
//! §FS-workspace.3 §FS-append.1

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::common::*;
use crate::fixture::{body, commit, git, has_git, repo, rhei_root, tree};

/// Runs histor with `args` and calls `between` once it waits on the vault's
/// lock: after its inventory, before anything is staged.
pub fn around(env: &Env, vault: &Path, args: &[&str], between: impl FnOnce()) -> Run {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(vault.join("lock"))
        .unwrap();
    lock.lock().unwrap();
    let mut child = env
        .command(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let waiting = format!(" {} ", child.id());
    let deadline = Instant::now() + Duration::from_secs(60);
    while !fs::read_to_string("/proc/locks")
        .unwrap()
        .lines()
        .any(|l| l.contains("->") && l.contains(&waiting))
    {
        assert!(
            child.try_wait().unwrap().is_none(),
            "exited before the append"
        );
        assert!(Instant::now() < deadline, "never reached the append");
        std::thread::sleep(Duration::from_millis(5));
    }
    between();
    drop(lock);
    let out = child.wait_with_output().unwrap();
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: out.stderr,
    }
}

/// The `(path, reason)` omissions of a record's body.
fn omitted(b: &Value) -> Vec<(String, String)> {
    let rows = b["omitted"].as_array().unwrap().iter();
    let row = |o: &Value| {
        (
            o["path"].as_str().unwrap().into(),
            o["reason"].as_str().unwrap().into(),
        )
    };
    rows.map(row).collect()
}

/// §FS-workspace.3 §FS-append.1 step 4 §DF-vanished-root-file-is-omitted: a
/// root's temporary file the walk listed, removed before the call stages it,
/// is omitted as `vanished` and the rest is held with its receipt, for a
/// keep of the root and for `keep --all` alike. A file that is there but
/// unreadable still refuses.
#[test]
fn a_root_file_gone_before_it_is_staged_is_omitted_as_vanished() {
    if !Path::new("/proc/locks").is_file() {
        return;
    }
    let env = Env::new("vanished");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[], &[]);
    let vault = env.vault("demo");
    let tmp = root.join("runtime/state.json.tmp");
    fs::write(&tmp, "{\"partial\":true}\n").unwrap();

    let dir = root.to_str().unwrap();
    let args = ["--json", "keep", "--scope", "demo", dir];
    let r = around(&env, &vault, &args, || fs::remove_file(&tmp).unwrap());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held", "{v}");
    assert!(v["receipt"].is_string(), "{v}");
    let target = v["items"][0]["target"].as_str().unwrap();
    let top = target.replace('%', "%25").replace('/', "%2F");
    let rec = v["record"].as_str().unwrap();
    let gone = format!("{top}/runtime/state.json.tmp");
    assert!(omitted(&body(&env, "demo", rec)).contains(&(gone.clone(), "vanished".into())));
    let held: Vec<String> = tree(&env, "demo", rec).into_iter().map(|e| e.0).collect();
    assert!(!held.contains(&gone), "{held:?}");
    assert!(held.contains(&format!("{top}/tasks/demo.1.md")), "{held:?}");

    let tmp = root.join("runtime/accounting/invocations/i2.json.tmp");
    fs::write(&tmp, "{}").unwrap();
    let args = ["--json", "keep", "--scope", "demo", "--all"];
    let r = around(&env, &vault, &args, || fs::remove_file(&tmp).unwrap());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let rec = v["record"].as_str().unwrap();
    let gone = format!("{top}/runtime/accounting/invocations/i2.json.tmp");
    assert!(
        omitted(&body(&env, "demo", rec)).contains(&(gone, "vanished".into())),
        "{v}"
    );

    let sealed = root.join("tasks/sealed.md");
    fs::write(&sealed, "x\n").unwrap();
    fs::set_permissions(&sealed, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&sealed).is_err() {
        let before = head(&vault);
        let r = env.histor(&["--json", "keep", "--scope", "demo", dir]);
        assert_eq!(r.code, 1, "an unreadable file is still a loss: {}", r.out());
        assert_eq!(head(&vault), before);
    }
    fs::set_permissions(&sealed, fs::Permissions::from_mode(0o644)).unwrap();
}

/// The `code` of a refusal's JSON on stderr.
fn code(r: &Run) -> String {
    let v: Value = serde_json::from_slice(&r.stderr).unwrap_or_default();
    v["code"].as_str().unwrap_or_default().to_string()
}

/// §FS-workspace.3 §FS-append.1 step 4 §DF-vanished-root-file-is-omitted: a
/// file the record's rows are read from refuses when it is gone at staging,
/// so no record says `rhei-prompts` is `present` for an evidence object it
/// does not hold and a root removed under the keep is never a receipt.
#[test]
fn a_file_the_rows_are_read_from_refuses_when_it_vanishes() {
    if !Path::new("/proc/locks").is_file() {
        return;
    }
    let env = Env::new("vanished-rows");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[], &[]);
    let vault = env.vault("demo");
    let objects = root.join("runtime/evidence/objects/sha256");
    let object = fs::read_dir(&objects)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let bytes = fs::read(&object).unwrap();
    let dir = root.to_str().unwrap();
    let before = head(&vault);
    let args = ["--json", "keep", "--scope", "demo", dir];
    let r = around(&env, &vault, &args, || fs::remove_file(&object).unwrap());
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(code(&r), "inventory_changed", "{}", r.out());
    assert_eq!(head(&vault), before);
    fs::write(&object, &bytes).unwrap();

    let args = ["--json", "keep", "--scope", "demo", dir];
    let r = around(&env, &vault, &args, || fs::remove_dir_all(&root).unwrap());
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(code(&r), "inventory_changed", "{}", r.out());
    assert_eq!(head(&vault), before);
}

/// §FS-workspace.3 §FS-append.1 step 4 §DF-vanished-root-file-is-omitted:
/// what a running rhei moves away under a keep is no file the rows are read
/// from. An evidence object's temporary, renamed to its hash, and the start
/// record of a spawn that never started, which rhei deletes and no
/// invocation record names, are omitted as `vanished`; a start record an
/// invocation record names still refuses.
#[test]
fn what_rhei_moves_away_under_a_keep_is_omitted() {
    if !Path::new("/proc/locks").is_file() {
        return;
    }
    let env = Env::new("vanished-rhei");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[], &[]);
    let vault = env.vault("demo");
    let dir = root.to_str().unwrap();
    let bytes = b"the next prompt\n";
    let h = crate::common::sha256(bytes);
    let objects = root.join("runtime/evidence/objects/sha256");
    let tmp = objects.join(format!(".{h}.0f8c2b1e-9d3a-4c5e-8f7b-1a2b3c4d5e6f.tmp"));
    fs::write(&tmp, bytes).unwrap();
    let args = ["--json", "keep", "--scope", "demo", dir];
    let r = around(&env, &vault, &args, || {
        fs::rename(&tmp, objects.join(&h)).unwrap()
    });
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    assert_eq!(v["status"], "held", "{v}");
    let top = v["items"][0]["target"].as_str().unwrap();
    let top = top.replace('%', "%25").replace('/', "%2F");
    let name = tmp.file_name().unwrap().to_str().unwrap();
    let gone = format!("{top}/runtime/evidence/objects/sha256/{name}");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert!(omitted(&b).contains(&(gone, "vanished".into())), "{b}");

    let runs = root.join("runtime/evidence/runs/r2");
    fs::create_dir_all(&runs).unwrap();
    let start = |id: &str| format!(r#"{{"kind":"agent","invocation_id":"{id}"}}"#);
    let abandoned = runs.join("a.start.json");
    fs::write(&abandoned, start("t::s::move-1::attempt-1")).unwrap();
    let args = ["--json", "keep", "--scope", "demo", "--all"];
    let r = around(&env, &vault, &args, || fs::remove_file(&abandoned).unwrap());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let v = r.json();
    let gone = format!("{top}/runtime/evidence/runs/r2/a.start.json");
    let b = body(&env, "demo", v["record"].as_str().unwrap());
    assert!(omitted(&b).contains(&(gone, "vanished".into())), "{b}");

    let named = runs.join("n.start.json");
    fs::write(&named, start("t::s::move-2::attempt-1")).unwrap();
    let rec = r#"{"agent":"claude-code","invocation_id":"t::s::move-2::attempt-1"}"#;
    fs::write(root.join("runtime/accounting/invocations/i2.json"), rec).unwrap();
    let before = head(&vault);
    let args = ["--json", "keep", "--scope", "demo", dir];
    let r = around(&env, &vault, &args, || fs::remove_file(&named).unwrap());
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(code(&r), "inventory_changed", "{}", r.out());
    assert_eq!(head(&vault), before);
}

/// §FS-workspace.3 §FS-workspace.2 item 2 §DF-vanished-root-file-is-omitted:
/// a disposal holds its roots as strictly as its boundary. A root committed
/// in the worktree is held by its root part alone, and a file of it gone
/// before it is staged refuses the disposal, as its boundary listed again
/// shows, rather than leaving its record.
#[test]
fn a_disposal_holds_its_roots_strictly() {
    if !Path::new("/proc/locks").is_file() || !has_git() {
        return;
    }
    let env = Env::new("vanished-dispose");
    let app = repo(&env.dir.join("app"), "sha1");
    let wt = env.dir.join("wt");
    git(
        &app,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "w"],
    );
    let wt = fs::canonicalize(&wt).unwrap();
    let root = rhei_root(
        &wt.join("panta/p"),
        "s-3",
        &env.dir.join("sessions/s-3.jsonl"),
    );
    git(&wt, &["add", "-A"]);
    let tip = commit(&wt, "panta/p/tasks/demo.2.md", "two\n", "plan");
    git(&app, &["update-ref", "refs/remotes/origin/w", &tip]);
    env.scope("demo", &[&wt.join("panta")], &[&app], &[]);
    let vault = env.vault("demo");
    let before = head(&vault);
    let task = root.join("tasks/demo.2.md");
    let args = [
        "--json",
        "keep",
        "--scope",
        "demo",
        "--dispose",
        wt.to_str().unwrap(),
    ];
    let r = around(&env, &vault, &args, || fs::remove_file(&task).unwrap());
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(code(&r), "inventory_changed", "{}", r.out());
    assert_eq!(head(&vault), before);
}
