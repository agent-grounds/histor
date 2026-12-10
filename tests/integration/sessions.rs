//! Accounting-named sessions whose accounting carries no transcript path,
//! located by harness and native id through the scope's session locators.
//! §FS-sources.3 §FS-scope-file.2 §DF-sessions-located-by-id

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::common::{sha256, Env};
use crate::fixture::{body, rhei_root, tree};

fn keep(env: &Env, args: &[&str]) -> crate::common::Run {
    let mut a = vec!["--json", "keep"];
    a.extend_from_slice(args);
    env.histor(&a)
}

/// An invocation record naming a session by id only, as rhei writes it.
fn name_session(root: &Path, file: &str, family: &str, id: &str) {
    fs::write(
        root.join("runtime/accounting/invocations").join(file),
        format!(r#"{{"agent":"slot-1","agent_family":"{family}","cli_session":{{"id":"{id}"}}}}"#),
    )
    .unwrap();
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// §FS-sources.3 §FS-scope-file.2: `init --sources rhei` writes a locator for
/// each harness whose store it knows, and `--all` finds a session its
/// accounting names by id alone in that store and holds its bytes.
#[test]
fn all_holds_sessions_located_by_native_id() {
    let env = Env::new("sessions-located");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[], &[]);
    let text = fs::read_to_string(env.scope_file("demo")).unwrap();
    assert!(text.contains("[agents.claude-code]"), "{text}");
    assert!(text.contains("[agents.codex]"), "{text}");
    name_session(&root, "i2.json", "claude-code", "s-cld");
    name_session(&root, "i3.json", "codex", "s-cdx");
    let home = env.dir.join("home");
    write(
        &home.join(".claude-2/projects/-srv-work-app/s-cld.jsonl"),
        b"{\"synthetic\":\"claude\",\"sessionId\":\"s-cld\"}\n",
    );
    write(
        &home.join(".codex/sessions/2026/01/02/rollout-2026-01-02T03-04-05-s-cdx.jsonl"),
        b"{\"synthetic\":\"codex\",\"payload\":{\"id\":\"s-cdx\"}}\n",
    );
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let a = all.json();
    assert_eq!(a["status"], "held", "{a}");
    assert_eq!(a["findings"], Value::Array(vec![]));
    let rec = a["record"].as_str().unwrap();
    let held: Vec<String> = tree(&env, "demo", rec)
        .into_iter()
        .map(|e| e.0)
        .filter(|p| p.starts_with("session:"))
        .collect();
    for want in [
        "/claude-code/s-cld.jsonl",
        "/codex/rollout-2026-01-02T03-04-05-s-cdx.jsonl",
    ] {
        assert!(held.iter().any(|p| p.ends_with(want)), "{want} in {held:?}");
    }
    let b = body(&env, "demo", rec);
    let gaps: Vec<&Value> = b["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["source"] == "accounting-transcripts" && c["state"] != "present")
        .collect();
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// §FS-scope-file.3 item 4: a declared locator replaces init's, and a
/// single-target keep of a session finds it the same way.
#[test]
fn a_declared_locator_finds_a_single_session() {
    let env = Env::new("sessions-declared");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    let store = env.dir.join("store");
    let home = env.dir.join("home");
    let old = format!(
        "locators = [\"{}/.claude*/projects/*/{{id}}.jsonl\"]",
        home.display()
    );
    let new = format!("locators = [\"{}/*/{{id}}.log\"]", store.display());
    env.scope("demo", &[&plans], &[], &[(&old, &new)]);
    name_session(&root, "i2.json", "claude-code", "s-cld");
    write(&store.join("a/s-cld.log"), b"synthetic s-cld\n");
    let sel = keep(&env, &[root.to_str().unwrap()]).json()["items"][0]["target"]
        .as_str()
        .unwrap()
        .to_string();
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let one = keep(&env, &[&format!("session:{origin}/claude-code/s-cld")]);
    assert_eq!(one.code, 0, "{}", String::from_utf8_lossy(&one.stderr));
    assert_eq!(one.json()["status"], "held");
}

/// §FS-sources.3 §FS-keep.7 items 1 and 3: a session several invocation
/// records name, in one root and across roots, is one session. It is held
/// from the record that names its transcript path, whichever record named
/// it first, and the dry run counts it once.
#[test]
fn a_session_named_twice_is_held_from_the_record_that_locates_it() {
    let env = Env::new("sessions-named-twice");
    let plans = env.dir.join("plans");
    let p1 = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    // p1 names s-9 by id only; p2 names it first by id only, then with a path.
    name_session(&p1, "i2.json", "claude-code", "s-9");
    let p2 = rhei_root(
        &plans.join("p2"),
        "s-9",
        &env.dir.join("sessions/s-9.jsonl"),
    );
    name_session(&p2, "i0.json", "claude-code", "s-9");
    env.scope("demo", &[&plans], &[], &[]);
    let dry = keep(&env, &["--all", "--dry-run"]).json();
    assert_eq!(dry["locators"][0]["sessions"], "2", "{dry}");
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let a = all.json();
    assert_eq!(a["status"], "held", "{a}");
    assert_eq!(a["findings"], Value::Array(vec![]), "{a}");
    let rec = a["record"].as_str().unwrap();
    let held: Vec<String> = tree(&env, "demo", rec)
        .into_iter()
        .map(|e| e.0)
        .filter(|p| p.starts_with("session:"))
        .collect();
    assert!(
        held.iter().any(|p| p.ends_with("/claude-code/s-9.jsonl")),
        "{held:?}"
    );
    let sel = keep(&env, &[p2.to_str().unwrap()]).json()["items"][0]["target"]
        .as_str()
        .unwrap()
        .to_string();
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let s9 = format!("session:{origin}/claude-code/s-9");
    let b = body(&env, "demo", rec);
    let roots: Vec<&Value> = b["relations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["from"] == s9.as_str() && r["type"] == "part-of")
        .collect();
    assert!(
        roots.iter().any(|r| r["to"] == sel.as_str()),
        "{s9} part-of {sel}: {roots:?}"
    );
    // Kept alone, the session is the item `--all` already holds. §FS-keep.4
    let one = keep(&env, &[&s9]);
    assert_eq!(one.code, 0, "{}", String::from_utf8_lossy(&one.stderr));
    assert_eq!(one.json()["status"], "noop", "{}", one.out());
    assert_eq!(one.json()["receipt"], rec);
}

/// Every file under `dir`, recursively.
fn files_under(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if e.file_type().unwrap().is_dir() {
            out.extend(files_under(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// §FS-privacy.3 §FS-sources.3 §FS-keep.7 item 4
/// §DF-secret-transcript-is-not-taken: a transcript whose file name, as named
/// or as a symlink resolves, is a secrets file is never taken. `--all` keeps
/// the session as an unheld item with its transcript path as a `secret`
/// omission, and a single-target keep of it refuses.
#[test]
fn a_transcript_that_is_a_secrets_file_is_never_taken() {
    let env = Env::new("sessions-secret");
    let plans = env.dir.join("plans");
    let key = env.dir.join("sec/id_ed25519");
    let root = rhei_root(&plans.join("p1"), "s-1", &key);
    fs::write(&key, b"FAKE-NOT-A-KEY-1\n").unwrap();
    // A transcript path that leads to a secrets file through a symlink.
    write(&env.dir.join("sec/id_rsa"), b"FAKE-NOT-A-KEY-2\n");
    let link = env.dir.join("sessions/s-2.jsonl");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(env.dir.join("sec/id_rsa"), &link).unwrap();
    fs::write(
        root.join("runtime/accounting/invocations/i2.json"),
        format!(
            r#"{{"agent":"claude-code","cli_session":{{"id":"s-2","store_path":"{}"}}}}"#,
            link.display()
        ),
    )
    .unwrap();
    env.scope("demo", &[&plans], &[], &[]);
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let a = all.json();
    assert_eq!(a["status"], "unheld", "{a}");
    assert_eq!(a["receipt"], Value::Null, "{a}");
    let sessions: Vec<&Value> = a["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["target"].as_str().unwrap().starts_with("session:"))
        .collect();
    assert_eq!(sessions.len(), 2, "{a}");
    assert!(sessions.iter().all(|i| i["status"] == "unheld"), "{a}");
    let secret: Vec<&str> = a["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["reason"] == "secret")
        .map(|o| o["path"].as_str().unwrap())
        .collect();
    for want in ["/claude-code/id_ed25519", "/claude-code/s-2.jsonl"] {
        assert!(secret.iter().any(|p| p.ends_with(want)), "{want} in {a}");
    }
    let rec = a["record"].as_str().unwrap();
    let held: Vec<String> = tree(&env, "demo", rec)
        .into_iter()
        .map(|e| e.0)
        .filter(|p| p.starts_with("session:"))
        .collect();
    assert!(held.is_empty(), "{held:?}");
    for f in files_under(&env.vault("demo")) {
        let bytes = fs::read(&f).unwrap();
        assert!(
            !bytes.windows(12).any(|w| w == b"FAKE-NOT-A-K"),
            "{} holds a secrets file's bytes",
            f.display()
        );
    }
    let sel = a["items"][0]["target"].as_str().unwrap();
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let one = keep(&env, &[&format!("session:{origin}/claude-code/s-1")]);
    assert_eq!(one.code, 1, "{}", one.out());
    assert_eq!(one.error()["code"], "custody_refused", "{:?}", one.error());
}

/// §FS-sources.3 §FS-keep.7 item 4 §DF-special-transcript-is-not-opened: a
/// `store_path` naming a FIFO, a directory or a device is never opened as the
/// transcript. `--all` finishes, keeps the root, and keeps each session as an
/// unheld item with its transcript path as a `special-file` omission and an
/// `accounting-transcripts` gap; a single-target keep refuses, naming the path.
#[test]
fn a_transcript_that_is_not_a_regular_file_is_never_opened() {
    let env = Env::new("sessions-special");
    let plans = env.dir.join("plans");
    let fifo = env.dir.join("sessions/s-1.jsonl");
    let root = rhei_root(&plans.join("p1"), "s-1", &fifo);
    fs::remove_file(&fifo).unwrap();
    let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    let dir = env.dir.join("sessions/s-2.jsonl");
    fs::create_dir_all(&dir).unwrap();
    for (i, path) in [(2, dir.to_str().unwrap()), (3, "/dev/null")] {
        fs::write(
            root.join(format!("runtime/accounting/invocations/i{i}.json")),
            format!(
                r#"{{"agent":"claude-code","cli_session":{{"id":"s-{i}","store_path":"{path}"}}}}"#
            ),
        )
        .unwrap();
    }
    env.scope("demo", &[&plans], &[], &[]);
    // A FIFO opened for reading blocks until a writer comes: the call must
    // finish without one.
    let mut child = env
        .command(&["--json", "keep", "--all"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > std::time::Duration::from_secs(30) {
            child.kill().unwrap();
            panic!("keep --all blocked on a FIFO transcript");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let a: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(a["receipt"], Value::Null, "{a}");
    let items = a["items"].as_array().unwrap();
    let rhei = items
        .iter()
        .find(|i| i["target"].as_str().unwrap().starts_with("rhei:"));
    assert_eq!(
        rhei.map(|i| &i["status"]),
        Some(&Value::from("held")),
        "{a}"
    );
    let sessions: Vec<&Value> = items
        .iter()
        .filter(|i| i["target"].as_str().unwrap().starts_with("session:"))
        .collect();
    assert_eq!(sessions.len(), 3, "{a}");
    assert!(sessions.iter().all(|i| i["status"] == "unheld"), "{a}");
    let special: Vec<&str> = a["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["reason"] == "special-file")
        .map(|o| o["path"].as_str().unwrap())
        .collect();
    for want in [
        "/claude-code/s-1.jsonl",
        "/claude-code/s-2.jsonl",
        "/claude-code/null",
    ] {
        assert!(special.iter().any(|p| p.ends_with(want)), "{want} in {a}");
    }
    let rec = a["record"].as_str().unwrap();
    let held: Vec<String> = tree(&env, "demo", rec)
        .into_iter()
        .map(|e| e.0)
        .filter(|p| p.starts_with("session:"))
        .collect();
    assert!(held.is_empty(), "{held:?}");
    let origin = rhei.unwrap()["target"].as_str().unwrap();
    let origin = origin
        .trim_start_matches("rhei:")
        .split('/')
        .next()
        .unwrap();
    let t = env.histor(&[
        "--json",
        "trace",
        "--scope",
        "demo",
        &format!("session:{origin}/claude-code/s-3"),
    ]);
    let rows = t.json()["coverage"].clone();
    let row = rows.as_array().unwrap().iter().find(|r| {
        r["source"] == "accounting-transcripts"
            && r["subject"].as_str().is_some_and(|x| x.ends_with("/s-3"))
    });
    assert_eq!(
        row.map(|r| &r["state"]),
        Some(&Value::from("gap")),
        "{rows}"
    );
    let one = keep(&env, &[&format!("session:{origin}/claude-code/s-2")]);
    assert_eq!(one.code, 1, "{}", one.out());
    assert_eq!(one.error()["code"], "custody_refused", "{:?}", one.error());
    let detail = one.error()["detail"].as_str().unwrap().to_string();
    assert!(detail.contains(dir.to_str().unwrap()), "{detail}");
}

/// §FS-keep.7 item 4 §FS-sources.1 §FS-sources.5 item 3
/// §DF-unreadable-invocation-is-reported: an invocation record histor cannot
/// read, as one a crash truncated, may name a session and a task. `--all`
/// holds its bytes and reports it with a `bytes_missing` finding, so the
/// receipt is null, on a repeat too, and the root's `accounting` row is a gap.
#[test]
fn an_unreadable_invocation_record_is_reported() {
    let env = Env::new("sessions-unreadable");
    let plans = env.dir.join("plans");
    let transcript = env.dir.join("sessions/s-1.jsonl");
    let root = rhei_root(&plans.join("p1"), "s-1", &transcript);
    let full = r#"{"agent":"codex","run_id":"r1","task_id":"t2","cli_session":{"id":"s-2"}}"#;
    let path = "runtime/accounting/invocations/i2.json";
    fs::write(root.join(path), &full[..40]).unwrap();
    env.scope("demo", &[&plans], &[], &[]);
    let mut sel = String::new();
    for status in ["held", "noop"] {
        let all = keep(&env, &["--all"]);
        assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
        let a = all.json();
        assert_eq!(a["status"], status, "{a}");
        assert_eq!(a["receipt"], Value::Null, "{a}");
        let f = a["findings"].as_array().unwrap();
        assert_eq!(f.len(), 1, "{a}");
        assert_eq!(f[0]["code"], "bytes_missing", "{a}");
        assert!(f[0]["detail"].as_str().unwrap().contains(path), "{a}");
        let rec = a["record"].as_str().unwrap();
        let held = tree(&env, "demo", rec);
        assert!(held.iter().any(|e| e.0.ends_with(path)), "{held:?}");
        sel = a["items"][0]["target"].as_str().unwrap().to_string();
    }
    let t = env
        .histor(&["trace", "--scope", "demo", &sel, "--json"])
        .json();
    assert_eq!(t["status"], "partial", "{t}");
    let acc: Vec<&Value> = t["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["source"] == "accounting" && r["subject"] == sel.as_str())
        .collect();
    assert_eq!(acc.len(), 1, "{t}");
    assert_eq!(acc[0]["state"], "gap", "{t}");
    assert_eq!(
        acc[0]["reason"], "1 of 2 invocation records unreadable",
        "{t}"
    );
}

/// §FS-sources.3 §DF-linked-transcript-is-held: a located transcript whose
/// path is a symbolic link to a regular file, as a store moved and linked
/// back leaves it, is held with the bytes the link leads to, under the name
/// it was located by: `--all` holds it rather than refusing the scope, and a
/// keep of the session repeats it as noop.
#[test]
fn a_transcript_reached_through_a_link_is_held_with_its_bytes() {
    let env = Env::new("sessions-linked");
    let plans = env.dir.join("plans");
    let link = env.dir.join("sessions/s-1.jsonl");
    let root = rhei_root(&plans.join("p1"), "s-1", &link);
    let real = env.dir.join("moved/s-1.jsonl");
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::rename(&link, &real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    env.scope("demo", &[&plans], &[], &[]);
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let a = all.json();
    assert_eq!(a["status"], "held", "{a}");
    let held = tree(&env, "demo", a["record"].as_str().unwrap());
    let t = held
        .iter()
        .find(|e| e.0.ends_with("/claude-code/s-1.jsonl"));
    let want = format!("object:{}", sha256(&fs::read(&real).unwrap()));
    assert_eq!(
        t.map(|e| (e.1.as_str(), e.2.as_deref())),
        Some(("transcript", Some(want.as_str()))),
        "{held:?}"
    );
    let sel = keep(&env, &[root.to_str().unwrap()]).json()["items"][0]["target"]
        .as_str()
        .unwrap()
        .to_string();
    let origin = sel.trim_start_matches("rhei:").split('/').next().unwrap();
    let one = keep(&env, &[&format!("session:{origin}/claude-code/s-1")]);
    assert_eq!(one.code, 0, "{}", String::from_utf8_lossy(&one.stderr));
    assert_eq!(one.json()["status"], "noop", "{}", one.out());
}

/// §FS-sources.1 §DF-record-read-as-held: an invocation record is read as the root's
/// walk holds it. One standing as a symbolic link is held as that link, no
/// JSON object, so the session the file it leads to names is not the root's;
/// one standing as a FIFO, an invocation or a start record, is a
/// `special-file` omission, never opened, so `--all` finishes without a
/// writer on it.
#[test]
fn a_linked_or_fifo_invocation_record_names_no_session_and_blocks_nothing() {
    let env = Env::new("sessions-record-kinds");
    let plans = env.dir.join("plans");
    let transcript = env.dir.join("sessions/s-1.jsonl");
    let root = rhei_root(&plans.join("p1"), "s-1", &transcript);
    let inv = root.join("runtime/accounting/invocations");
    let elsewhere = env.dir.join("elsewhere");
    let other = elsewhere.join("s-2.jsonl");
    write(&other, b"{\"sessionId\":\"s-2\"}\n");
    let rec = format!(
        r#"{{"agent":"codex","cli_session":{{"id":"s-2","store_path":"{}"}}}}"#,
        other.display()
    );
    write(&elsewhere.join("i2.json"), rec.as_bytes());
    std::os::unix::fs::symlink(elsewhere.join("i2.json"), inv.join("i2.json")).unwrap();
    let mkfifo = |p: &Path| {
        let c = std::ffi::CString::new(p.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    };
    mkfifo(&inv.join("i3.json"));
    // The session's start record is sought among its run's, the FIFO first.
    mkfifo(&root.join("runtime/evidence/runs/r1/f.start.json"));
    let own = format!(
        r#"{{"agent":"claude-code","invocation_id":"v1","cli_session":{{"id":"s-1","store_path":"{}"}}}}"#,
        transcript.display()
    );
    fs::write(inv.join("i1.json"), own).unwrap();
    env.scope("demo", &[&plans], &[], &[]);
    let run = |args: &[&str]| {
        let mut child = env
            .command(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let start = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > std::time::Duration::from_secs(30) {
                child.kill().unwrap();
                panic!("histor {args:?} blocked on a FIFO record");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let out = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(0), "{err}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let a = run(&["--json", "keep", "--all"]);
    let targets: Vec<&str> = a["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    assert!(!targets.iter().any(|t| t.contains("s-2")), "{a}");
    assert!(targets.iter().any(|t| t.ends_with("/s-1")), "{a}");
    let held = tree(&env, "demo", a["record"].as_str().unwrap());
    let link = held.iter().find(|e| e.0.ends_with("invocations/i2.json"));
    assert_eq!(link.map(|e| e.1.as_str()), Some("symlink"), "{held:?}");
}

/// §FS-sources.2 §FS-sources.3 §FS-privacy.2 item 1
/// §DF-relative-store-path-names-none: a relative `cli_session.store_path` is
/// never joined to the working directory, so which bytes a session holds
/// never depends on where `keep` runs. Such a record names no transcript: no
/// locator finds one, so from every directory `--all` keeps the session as
/// the same unheld item, in the same record. A named transcript that cannot
/// be read refuses with its selector named once.
#[test]
fn a_relative_store_path_names_no_transcript() {
    let env = Env::new("sessions-relative");
    let plans = env.dir.join("plans");
    let root = rhei_root(&plans.join("p1"), "s-1", &env.dir.join("s-1.jsonl"));
    fs::write(env.dir.join("s-1.jsonl"), b"{}\n").unwrap();
    let inv = root.join("runtime/accounting/invocations/i2.json");
    fs::write(
        &inv,
        r#"{"agent":"codex","run_id":"r1","cli_session":{"id":"rx","store_path":"s/x.jsonl"}}"#,
    )
    .unwrap();
    for (dir, bytes) in [("c1", b"one\n"), ("c2", b"two\n")] {
        write(&env.dir.join(dir).join("s/x.jsonl"), bytes);
    }
    env.scope("demo", &[&plans], &[], &[]);
    let mut seen: Vec<(Value, Value)> = Vec::new();
    for dir in ["c1", "c2", "."] {
        let out = env
            .command(&["--json", "keep", "--all"])
            .current_dir(env.dir.join(dir))
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "from {dir}: {text}");
        let a: Value = serde_json::from_slice(&out.stdout).unwrap();
        let rx: Vec<&Value> = a["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["target"].as_str().unwrap().ends_with("/codex/rx"))
            .collect();
        assert_eq!(rx.len(), 1, "from {dir}: {a}");
        assert_eq!(rx[0]["status"], "unheld", "from {dir}: {a}");
        assert_eq!(a["receipt"], Value::Null, "from {dir}: {a}");
        let rec = a["record"].as_str().unwrap();
        let held: Vec<String> = tree(&env, "demo", rec)
            .into_iter()
            .map(|e| e.0)
            .filter(|p| p.contains("/codex/"))
            .collect();
        assert!(held.is_empty(), "from {dir}: {held:?}");
        seen.push((a["record"].clone(), a["items"].clone()));
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]), "{seen:?}");
    let missing = env.dir.join("gone/x.jsonl");
    fs::write(
        &inv,
        format!(
            r#"{{"agent":"codex","cli_session":{{"id":"rx","store_path":"{}"}}}}"#,
            missing.display()
        ),
    )
    .unwrap();
    let r = keep(&env, &["--all"]);
    assert_eq!(r.code, 1, "{}", r.out());
    let e = r.error();
    assert_eq!(e["code"], "bytes_missing", "{e}");
    let detail = e["detail"].as_str().unwrap();
    assert_eq!(detail.matches("/codex/rx").count(), 1, "{detail}");
}

/// §FS-keep.7 item 4 §DF-held-session-source-may-vanish: once the scope holds
/// a session, its transcript vanishing at the source blocks nothing. `--all`
/// adds no item and no finding for it, still captures a new root, and exits 0
/// with a receipt; a session never held still refuses.
#[test]
fn a_held_session_whose_transcript_vanished_blocks_nothing() {
    let env = Env::new("sessions-vanished");
    let plans = env.dir.join("plans");
    let transcript = env.dir.join("s/s-1.jsonl");
    rhei_root(&plans.join("p1"), "s-1", &transcript);
    env.scope("demo", &[&plans], &[], &[]);
    let first = keep(&env, &["--all"]);
    assert_eq!(first.code, 0, "{}", first.out());
    assert_eq!(first.json()["status"], "held", "{}", first.out());
    fs::remove_file(&transcript).unwrap();
    rhei_root(&plans.join("p2"), "s-2", &env.dir.join("s/s-2.jsonl"));
    let r = keep(&env, &["--all"]);
    assert_eq!(r.code, 0, "{}", r.out());
    let a = r.json();
    assert_eq!(a["status"], "held", "{a}");
    assert_ne!(a["receipt"], Value::Null, "{a}");
    assert_eq!(a["findings"], serde_json::json!([]), "{a}");
    let targets: Vec<&str> = a["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap())
        .collect();
    assert!(targets.iter().any(|t| t.ends_with("/s-2")), "{a}");
    assert!(!targets.iter().any(|t| t.ends_with("/s-1")), "{a}");
    let roots = targets.iter().filter(|t| t.starts_with("rhei:")).count();
    assert_eq!(roots, 2, "{a}");
    let again = keep(&env, &["--all"]);
    assert_eq!(again.code, 0, "{}", again.out());
    assert_eq!(again.json()["record"], a["record"], "{}", again.out());
    // A session the scope never held still refuses.
    rhei_root(&plans.join("p3"), "s-3", &env.dir.join("s/s-3.jsonl"));
    fs::remove_file(env.dir.join("s/s-3.jsonl")).unwrap();
    let r = keep(&env, &["--all"]);
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "bytes_missing", "{}", r.out());
}

/// §FS-keep.7 item 4 §DF-held-session-source-may-vanish §DF-newest-coverage:
/// a held session found by a locator, whose transcript its harness later
/// cleans up, is not unlocated: `--all` adds no `unheld` item and no
/// finding for it, every later call keeps a receipt, and trace still grades
/// its `accounting-transcripts` coverage present.
#[test]
fn a_held_located_session_whose_transcript_vanished_stays_present() {
    let env = Env::new("sessions-located-vanished");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[], &[]);
    name_session(&root, "i2.json", "claude-code", "s-cld");
    let transcript = env
        .dir
        .join("home/.claude/projects/-srv-work-app/s-cld.jsonl");
    write(
        &transcript,
        b"{\"synthetic\":\"claude\",\"sessionId\":\"s-cld\"}\n",
    );
    let first = keep(&env, &["--all"]);
    assert_eq!(first.code, 0, "{}", first.out());
    let sel = first.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap().to_string())
        .find(|t| t.ends_with("/claude-code/s-cld"))
        .unwrap();
    fs::remove_file(&transcript).unwrap();
    for _ in 0..2 {
        let r = keep(&env, &["--all"]);
        assert_eq!(r.code, 0, "{}", r.out());
        let a = r.json();
        assert_ne!(a["receipt"], Value::Null, "{a}");
        assert_eq!(a["findings"], serde_json::json!([]), "{a}");
        let unheld = a["items"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|i| i["status"] == "unheld");
        assert!(!unheld, "{a}");
    }
    let t = env
        .histor(&["trace", "--scope", "demo", &sel, "--json"])
        .json();
    let rows: Vec<&Value> = t["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["subject"] == sel.as_str() && c["source"] == "accounting-transcripts")
        .collect();
    assert_eq!(rows.len(), 1, "{t}");
    assert_eq!(rows[0]["state"], "present", "{t}");
}

/// §FS-sources.3 §DF-whole-session: a session is its transcript and the
/// directory beside it named by the transcript's stem, where a harness keeps
/// subagent transcripts and offloaded tool results. Phase 1 holds the whole
/// session, so `accounting-transcripts` present means complete: every regular
/// file of that tree is a transcript entry, a secrets file in it a `secret`
/// omission and a symlink a `special-file` omission, never followed; restore
/// exports each file with its original path.
#[test]
fn a_session_holds_its_directory_beside_the_transcript() {
    let env = Env::new("sessions-whole");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    env.scope("demo", &[&plans], &[], &[]);
    name_session(&root, "i2.json", "claude-code", "s-cld");
    let store = env.dir.join("home/.claude/projects/-srv-work-app");
    write(
        &store.join("s-cld.jsonl"),
        b"{\"ref\":\"tool-results/t.txt\",\"sessionId\":\"s-cld\"}\n",
    );
    write(
        &store.join("s-cld/subagents/agent-a.jsonl"),
        b"{\"synthetic\":\"sub\"}\n",
    );
    write(
        &store.join("s-cld/tool-results/t.txt"),
        b"synthetic output\n",
    );
    write(
        &store.join("s-cld/tool-results/.env"),
        b"FAKE-NOT-A-KEY-3\n",
    );
    std::os::unix::fs::symlink("/elsewhere", store.join("s-cld/link")).unwrap();
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", all.out());
    let a = all.json();
    assert_eq!(a["status"], "held", "{a}");
    let rec = a["record"].as_str().unwrap();
    let held: Vec<(String, String)> = tree(&env, "demo", rec)
        .into_iter()
        .filter(|e| e.0.starts_with("session:"))
        .map(|e| (e.0.split_once('/').unwrap().1.to_string(), e.1))
        .filter(|e| e.0.starts_with("claude-code/s-cld"))
        .collect();
    let want: Vec<(String, String)> = [
        "claude-code/s-cld.jsonl",
        "claude-code/s-cld/subagents/agent-a.jsonl",
        "claude-code/s-cld/tool-results/t.txt",
    ]
    .iter()
    .map(|p| (p.to_string(), "transcript".to_string()))
    .collect();
    assert_eq!(held, want);
    let mut omitted: Vec<(String, &str)> = a["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| {
            let p = o["path"].as_str().unwrap().split_once('/')?.1;
            Some((p.to_string(), o["reason"].as_str().unwrap()))
        })
        .filter(|o| o.0.starts_with("claude-code/s-cld"))
        .collect();
    omitted.sort();
    assert_eq!(
        omitted,
        [
            ("claude-code/s-cld/link".to_string(), "special-file"),
            ("claude-code/s-cld/tool-results/.env".to_string(), "secret"),
        ],
        "{a}"
    );
    let sel = a["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["target"].as_str().unwrap().to_string())
        .find(|t| t.ends_with("/claude-code/s-cld"))
        .unwrap();
    let r = env.histor(&[
        "--offline",
        "restore",
        "--scope",
        "demo",
        &sel,
        "--to",
        "rr",
    ]);
    assert_eq!(r.code, 0, "{}", r.out());
    let manifest: Value =
        serde_json::from_slice(&fs::read(env.dir.join("rr/manifest.json")).unwrap()).unwrap();
    let originals: Vec<&str> = manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["harness"] == "claude-code")
        .filter_map(|f| f["original_path"]["path"].as_str())
        .collect();
    for want in ["s-cld/subagents/agent-a.jsonl", "s-cld/tool-results/t.txt"] {
        assert!(
            originals.iter().any(|p| p.ends_with(want)),
            "{want} in {manifest}"
        );
    }
}

/// §FS-sources.1 §FS-sources.3 §DF-session-named-once
/// §DF-session-tasks-from-naming-root: a session two roots' invocation
/// records name is `part-of` its naming record's root and run, and its
/// `tasks` come from that root's records alone, so the answer never names a
/// task of the other root's run, whichever record is appended later.
#[test]
fn a_session_named_in_two_roots_takes_its_tasks_from_its_naming_root() {
    let env = Env::new("sessions-tasks-naming-root");
    let plans = env.dir.join("plans");
    let invocation = |root: &str, file: &str, task: &str, id: &str| {
        write(
            &plans.join(root).join("runtime/accounting/invocations").join(file),
            format!(
                r#"{{"agent":"slot-1","agent_family":"claude-code","run_id":"r{root}","task_id":"{task}","cli_session":{{"id":"{id}"}}}}"#
            )
            .as_bytes(),
        );
    };
    for r in ["a", "b"] {
        write(&plans.join(r).join("demo.rhei.md"), b"# Plan\n");
        invocation(r, "i1.json", &format!("t{r}"), "s-x");
    }
    env.scope("demo", &[&plans], &[], &[]);
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let sel = |r: &str| {
        keep(&env, &[plans.join(r).to_str().unwrap()]).json()["items"][0]["target"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (a, b) = (sel("a"), sel("b"));
    let origin = a.trim_start_matches("rhei:").split('/').next().unwrap();
    let x = format!("session:{origin}/claude-code/s-x");
    let answer = || {
        let j = env.histor(&["--json", "trace", "--scope", "demo", &x]);
        assert_eq!(j.code, 0, "{}", String::from_utf8_lossy(&j.stderr));
        let t = j.json();
        let node = t["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == x.as_str());
        let tasks = node.map_or(Value::Null, |n| n["attributes"]["tasks"].clone());
        let runs: Vec<String> = t["relations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["from"] == x.as_str() && r["type"] == "part-of")
            .filter_map(|r| r["to"].as_str().map(String::from))
            .filter(|to| to.contains("/run/"))
            .collect();
        (tasks, runs, t)
    };
    let (tasks, runs, t) = answer();
    assert_eq!(runs, vec![format!("{a}/run/ra")], "{t}");
    assert_eq!(tasks, serde_json::json!(["ta"]), "{t}");
    // A later capture of the other root names the session again: its tasks
    // still come from the root it is part-of.
    invocation("b", "i2.json", "tb2", "s-y");
    let again = keep(&env, &[plans.join("b").to_str().unwrap()]);
    assert_eq!(again.code, 0, "{}", String::from_utf8_lossy(&again.stderr));
    assert_eq!(again.json()["status"], "held", "{} {b}", again.out());
    let (tasks, runs, t) = answer();
    assert_eq!(runs, vec![format!("{a}/run/ra")], "{t}");
    assert_eq!(tasks, serde_json::json!(["ta"]), "{t}");
}

/// §FS-sources.3 §FS-trace.9 items 1 and 6 §DF-session-named-once
/// §DF-session-part-of-every-naming-root: a session two roots' invocation
/// records name is held from its naming record, and the other root relates
/// it `part-of` itself from its own record, so that root's answer reaches the
/// session and grades it with the same `accounting-transcripts` row.
#[test]
fn a_session_named_in_two_roots_is_reached_from_both() {
    let env = Env::new("sessions-reached-from-both");
    let plans = env.dir.join("plans");
    for r in ["a", "b"] {
        write(&plans.join(r).join("demo.rhei.md"), b"# Plan\n");
        write(
            &plans.join(r).join("runtime/accounting/invocations/i1.json"),
            format!(
                r#"{{"agent":"slot-1","agent_family":"claude-code","run_id":"r{r}","task_id":"t{r}","cli_session":{{"id":"s-x"}}}}"#
            )
            .as_bytes(),
        );
    }
    env.scope("demo", &[&plans], &[], &[]);
    let all = keep(&env, &["--all"]);
    assert_eq!(all.code, 0, "{}", String::from_utf8_lossy(&all.stderr));
    let sel = |r: &str| {
        keep(&env, &[plans.join(r).to_str().unwrap()]).json()["items"][0]["target"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (a, b) = (sel("a"), sel("b"));
    let origin = a.trim_start_matches("rhei:").split('/').next().unwrap();
    let x = format!("session:{origin}/claude-code/s-x");
    let answer = |q: &str| {
        let j = env.histor(&["--json", "trace", "--scope", "demo", q]);
        assert_eq!(j.code, 0, "{}", String::from_utf8_lossy(&j.stderr));
        let t = j.json();
        let node = t["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["id"] == x.as_str());
        let row: Vec<(Value, Value)> = t["coverage"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["subject"] == x.as_str() && c["source"] == "accounting-transcripts")
            .map(|c| (c["state"].clone(), c["reason"].clone()))
            .collect();
        (node, row, t)
    };
    let (node, held, t) = answer(&a);
    assert!(node, "{t}");
    assert_eq!(held.len(), 1, "{t}");
    let (node, row, t) = answer(&b);
    assert!(node, "the other root reaches the session: {t}");
    assert_eq!(row, held, "{t}");
    let part_of_b = t["relations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["from"] == x.as_str() && r["type"] == "part-of" && r["to"] == b.as_str());
    assert!(part_of_b, "{t}");
}
