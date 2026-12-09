//! Several files a locator finds for one session id: copies of a transcript,
//! stale or diverged, as account backups and moved accounts leave them. The
//! one held is the session's own, chosen by the bytes and by the start record
//! of the invocation that ran it, and copies nothing decides are a gap.
//! Every byte is made up here. §FS-sources.3 §FS-scope-file.3 item 4
//! §DF-transcript-chosen-by-its-start-record

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common::{sha256, Env};
use crate::fixture::rhei_root;

const ID: &str = "0b7c9a3e-1d2f-4e5a-8b6c-7d8e9f0a1b2c";
const SEL: &str = "session:local/claude-code/0b7c9a3e-1d2f-4e5a-8b6c-7d8e9f0a1b2c";

/// The project directory Claude Code keeps a session started in `/srv/work/app`.
const SLUG: &str = "-srv-work-app";

fn line(n: usize) -> String {
    format!("{{\"type\":\"user\",\"sessionId\":\"{ID}\",\"n\":{n}}}\n")
}

fn write(path: &Path, text: &str) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    path.to_path_buf()
}

/// A root whose accounting names the session by id alone, from an
/// invocation whose start record ran it with the argument list `argv` makes
/// of the scope's home in `/srv/work/app`, and that home, where the locators
/// look.
fn setup(tag: &str, argv: impl Fn(&Path) -> Value) -> (Env, PathBuf) {
    let env = Env::new(tag);
    let home = env.dir.join("home");
    let plans = env.dir.join("plans");
    let root = rhei_root(
        &plans.join("p1"),
        "s-1",
        &env.dir.join("sessions/s-1.jsonl"),
    );
    let inv = "p1.ticket::implement::cld::visit-1::run-r1::move-0::attempt-1";
    let record = json!({"agent": "cld", "agent_family": "claude-code", "run_id": "r1",
        "task_id": "p1.ticket", "state": "implement", "invocation_id": inv,
        "cli_session": {"id": ID}});
    write(
        &root.join("runtime/accounting/invocations/i2.json"),
        &record.to_string(),
    );
    let start = json!({"kind": "agent", "invocation_id": inv, "argv": argv(&home),
        "cwd": "/srv/work/app", "phase": "start", "run_id": "r1"});
    write(
        &root.join("runtime/evidence/runs/r1/s2.start.json"),
        &start.to_string(),
    );
    env.scope("demo", &[&plans], &[], &[]);
    (env, home)
}

fn keep_all(env: &Env) -> Value {
    let r = env.histor(&["--json", "keep", "--scope", "demo", "--all"]);
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    r.json()
}

/// The object the session's transcript is held as, and its row.
fn held(env: &Env) -> (Option<String>, Value) {
    let t = env
        .histor(&["--json", "trace", "--scope", "demo", SEL])
        .json();
    let object = t["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["kind"] == "transcript" && a["path"].as_str().unwrap().contains(ID))
        .and_then(|a| a["object"].as_str().map(String::from));
    let rows = t["coverage"].as_array().unwrap();
    let row = rows
        .iter()
        .find(|c| c["source"] == "accounting-transcripts" && c["subject"] == SEL);
    (object, row.cloned().unwrap_or_default())
}

fn object_of(path: &Path) -> Option<String> {
    Some(format!("object:{}", sha256(&fs::read(path).unwrap())))
}

/// §FS-sources.3 §DF-transcript-chosen-by-its-start-record: a stale copy of
/// the transcript's first line in an account backup, or under the default
/// account directory that sorts before every numbered one, is a prefix of
/// the live transcript, so the live one is held, whichever sorts first.
#[test]
fn a_stale_copy_never_shadows_the_live_transcript() {
    for (n, shadow) in [".claude1.bak/projects/stale", ".claude/projects/stale"]
        .iter()
        .enumerate()
    {
        let argv = |_: &Path| json!(["claude", "-p", "<prompt>"]);
        let (env, home) = setup(&format!("copies-stale-{n}"), argv);
        let live = write(
            &home.join(format!(".claude2/projects/{SLUG}/{ID}.jsonl")),
            &format!("{}{}", line(1), line(2)),
        );
        write(&home.join(format!("{shadow}/{ID}.jsonl")), &line(1));
        let a = keep_all(&env);
        assert_eq!(a["findings"], Value::Array(vec![]), "{a}");
        let (object, row) = held(&env);
        assert_eq!(object, object_of(&live), "{shadow}");
        assert_eq!(row["state"], "present", "{row}");
    }
}

/// §FS-sources.3 §DF-transcript-chosen-by-its-start-record: two copies that
/// diverged are told apart by the start record: the one under the store its
/// `env` wrapper set, in the project directory of the directory it started
/// in, is held.
#[test]
fn the_start_record_chooses_between_diverged_copies() {
    let argv = |home: &Path| {
        let store = format!("CLAUDE_CONFIG_DIR={}", home.join(".claude2").display());
        json!(["env", store, "claude", "-p", "<prompt>"])
    };
    let (env, home) = setup("copies-diverged", argv);
    let store = home.join(".claude2");
    let own = write(
        &store.join(format!("projects/{SLUG}/{ID}.jsonl")),
        &format!("{}{}", line(1), line(2)),
    );
    write(
        &home.join(format!(".claude1/projects/{SLUG}/{ID}.jsonl")),
        &format!("{}{}", line(1), line(3)),
    );
    let a = keep_all(&env);
    assert_eq!(a["findings"], Value::Array(vec![]), "{a}");
    assert_eq!(held(&env).0, object_of(&own));
}

/// §FS-sources.3 §FS-keep.7 item 4 §DF-transcript-chosen-by-its-start-record:
/// diverged copies the start record cannot tell apart, both in its project
/// directory with no store named, are ambiguous: `--all` records the session
/// `unheld` with the reason and both paths and reports it, and a keep of the
/// session alone refuses `bytes_missing`.
#[test]
fn diverged_copies_nothing_decides_are_a_gap() {
    let argv = |_: &Path| json!(["claude", "-p", "<prompt>"]);
    let (env, home) = setup("copies-ambiguous", argv);
    let a1 = write(
        &home.join(format!(".claude1/projects/{SLUG}/{ID}.jsonl")),
        &format!("{}{}", line(1), line(3)),
    );
    let a2 = write(
        &home.join(format!(".claude2/projects/{SLUG}/{ID}.jsonl")),
        &format!("{}{}", line(1), line(2)),
    );
    let reason = "its transcript is ambiguous: files with different bytes name its session id \
                  and its start record decides none of them";
    let a = keep_all(&env);
    assert!(a["receipt"].is_null(), "{a}");
    let found: Vec<&str> = a["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["detail"].as_str())
        .collect();
    assert_eq!(found, [format!("{SEL}: {reason}")], "{a}");
    let (object, row) = held(&env);
    assert_eq!(object, None, "neither copy is held");
    assert_eq!(
        (row["state"].as_str(), row["reason"].as_str()),
        (Some("gap"), Some(reason))
    );
    let rec = a["record"].as_str().unwrap();
    let b = crate::fixture::body(&env, "demo", rec);
    let item = b["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["target"] == SEL)
        .cloned()
        .unwrap();
    let paths = [a1, a2].map(|p| json!(p.to_str().unwrap()));
    assert_eq!(item["paths"], json!(paths), "{item}");
    let one = env.histor(&["--json", "keep", "--scope", "demo", SEL]);
    assert_eq!(one.code, 1, "{}", one.out());
    assert_eq!(one.error()["code"], "bytes_missing");
}
