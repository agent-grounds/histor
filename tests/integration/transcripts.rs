//! What stands where a session's transcript is located, on a synthetic Panta
//! member: a file that holds none of the session is no transcript of it.
//! Every byte is made up here. §FS-sources.3 §FS-keep.7 item 4
//! §DF-transcript-names-its-session

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::{append_record, canonical, put_object, read_record, Env, Run};
use crate::fixture::{has_git, object, repo};
use crate::members::member;
use crate::unkept::{gaps, scope, transcripts};

const S1: &str = "session:local/claude-code/s-1";
const S2: &str = "session:local/claude-code/s-2";

/// A member whose implement and review sessions its accounting names, each
/// transcript beside the project, in a scope requiring only
/// `accounting-transcripts`, and the work begun on its root.
struct Fx {
    env: Env,
    root: PathBuf,
    work: String,
}

fn setup(tag: &str) -> Option<Fx> {
    if !has_git() {
        return None;
    }
    let env = Env::new(tag);
    let app = repo(&env.dir.join("app"), "sha1");
    let runs = [
        ("ticket.implement", "implement", Some("s-1")),
        ("ticket.review-1", "review", Some("s-2")),
    ];
    let (root, _) = member(&env.dir.join("plans/panta"), "m-1", &runs);
    scope(&env, &env.dir.join("plans"), &[&app]);
    let args = ["begin", "--scope", "demo", "--rhei", root.to_str().unwrap()];
    let r = env.histor_in(&app, &args, &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let work = r.out().trim().to_string();
    Some(Fx { env, root, work })
}

impl Fx {
    fn keep(&self, target: &str) -> Run {
        let args = [
            "--json", "keep", "--scope", "demo", target, "--work", &self.work,
        ];
        self.env.histor(&args)
    }

    fn all(&self) -> Value {
        let r = self
            .env
            .histor(&["--json", "keep", "--scope", "demo", "--all"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.json()
    }

    fn trace(&self) -> (i32, Value) {
        let args = [
            "--json",
            "trace",
            "--scope",
            "demo",
            &self.work,
            "--require-complete",
        ];
        let r = self.env.histor(&args);
        (r.code, r.json())
    }

    fn transcript(&self, id: &str) -> PathBuf {
        self.env.dir.join(format!("sessions/{id}.jsonl"))
    }
}

/// The review session's transcript holds `bytes`: kept alone it refuses
/// `bytes_missing` naming `reason`, `--all` records it `unheld` with that
/// reason as its `accounting-transcripts` gap and a `bytes_missing` finding,
/// and the work answers `partial` on it while the implement session is held.
fn refused(tag: &str, bytes: &[u8], reason: &str) {
    let Some(fx) = setup(tag) else {
        return;
    };
    fs::write(fx.transcript("s-2"), bytes).unwrap();
    let r = fx.keep(fx.root.to_str().unwrap());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(fx.keep(S1).code, 0);
    let one = fx.keep(S2);
    assert_eq!(one.code, 1, "{}", one.out());
    let e = one.error();
    assert_eq!(e["code"], "bytes_missing", "{e}");
    assert!(e["detail"].as_str().unwrap().ends_with(reason), "{e}");
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    assert_eq!(transcripts(&t, S1)["state"], "present", "{t}");
    assert_eq!(transcripts(&t, S2)["state"], "gap", "{t}");

    let a = fx.all();
    assert!(a["receipt"].is_null(), "{a}");
    let found: Vec<&str> = a["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["code"] == "bytes_missing")
        .filter_map(|f| f["detail"].as_str())
        .collect();
    assert_eq!(found, [format!("{S2}: {reason}")], "{a}");
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    let row = transcripts(&t, S2);
    assert_eq!(
        (row["state"].as_str(), row["reason"].as_str()),
        (Some("gap"), Some(reason))
    );
    let detail = "required source accounting-transcripts is gap";
    let want = vec![(
        S2.to_string(),
        "missing_required".to_string(),
        detail.to_string(),
    )];
    assert_eq!(gaps(&t), want, "{t}");
}

/// §FS-sources.3 §DF-transcript-names-its-session: a zero-byte transcript,
/// as a crash or a full disk leaves, holds none of its session.
#[test]
fn an_empty_transcript_holds_no_session() {
    refused("transcript-empty", b"", "its transcript is empty");
}

/// §FS-sources.3 §DF-transcript-names-its-session: a transcript whose bytes
/// never name its session id, as another session's file at its path, holds
/// none of it.
#[test]
fn a_transcript_naming_another_session_holds_none_of_it() {
    let other = b"{\"type\":\"user\",\"sessionId\":\"s-other\"}\n";
    refused(
        "transcript-foreign",
        other,
        "its transcript never names its session id",
    );
}

/// §FS-keep.7 item 4 §DF-held-session-source-may-vanish: a session held once
/// whose transcript is emptied later keeps its held capture: `--all` adds no
/// item and no finding for it, and the work stays `complete`.
#[test]
fn a_held_session_emptied_later_stays_held() {
    let Some(fx) = setup("transcript-emptied") else {
        return;
    };
    let a = fx.all();
    assert_eq!(a["findings"], Value::Array(vec![]), "{a}");
    let r = fx.keep(fx.root.to_str().unwrap());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    fs::write(fx.transcript("s-2"), b"").unwrap();
    let a = fx.all();
    assert_eq!(a["findings"], Value::Array(vec![]), "{a}");
    let (code, t) = fx.trace();
    assert_eq!(code, 0, "{t}");
    assert_eq!(transcripts(&t, S2)["state"], "present", "{t}");
}

/// Holds everything, the root as part of the work, then appends a capture
/// of the `--all` record's body and tree with S2's transcript the empty
/// object, as a histor that held whatever file it located wrote one.
fn held_empty(fx: &Fx) {
    let a = fx.all();
    let r = fx.keep(fx.root.to_str().unwrap());
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let vault = fx.env.vault("demo");
    let rec = read_record(&vault, a["record"].as_str().unwrap());
    let mut tree: Value =
        serde_json::from_slice(&object(&fx.env, "demo", rec["tree"].as_str().unwrap())).unwrap();
    let empty = put_object(&vault, b"");
    let main = format!("{}/claude-code/s-2.jsonl", S2.replace('/', "%2F"));
    let entries = tree["entries"].as_array_mut().unwrap();
    let e = entries
        .iter_mut()
        .find(|e| e["path"] == main.as_str())
        .unwrap();
    e["object"] = json!(empty);
    e["bytes"] = json!("0");
    let tree = put_object(&vault, &canonical(&tree));
    let body = rec["body"].as_str().unwrap();
    let extra = [empty.as_str()];
    append_record(
        &vault,
        "capture",
        &[],
        Some(&tree),
        Some(body),
        &extra,
        Value::Null,
    );
}

/// §FS-trace.9 item 6 §FS-keep.7 item 4 §DF-held-transcript-is-judged: a
/// session whose newest held capture holds its transcript empty is graded a
/// gap whatever that capture said, and is not kept by it: with its
/// transcript still empty, `--all` records it `unheld` and reports it.
#[test]
fn a_session_held_empty_is_not_kept_by_that_capture() {
    let Some(fx) = setup("transcript-held-empty") else {
        return;
    };
    held_empty(&fx);
    let empty = |t: &Value| {
        let row = transcripts(t, S2);
        (row["state"].clone(), row["reason"].clone())
    };
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    assert_eq!(empty(&t), (json!("gap"), json!("its transcript is empty")));
    fs::write(fx.transcript("s-2"), b"").unwrap();
    let a = fx.all();
    let found: Vec<&str> = a["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["detail"].as_str())
        .collect();
    assert_eq!(found, [format!("{S2}: its transcript is empty")], "{a}");
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    assert_eq!(empty(&t), (json!("gap"), json!("its transcript is empty")));
}

/// §FS-trace.9 item 6 §DF-held-session-source-may-vanish
/// §DF-held-transcript-is-judged: once the transcript a session was held
/// empty as can no longer be read, `--all` passes over it as over any held
/// session, so the scope is not stuck, and the trace still grades it a gap.
#[test]
fn a_session_held_empty_whose_transcript_vanished_is_still_a_gap() {
    let Some(fx) = setup("transcript-held-empty-gone") else {
        return;
    };
    held_empty(&fx);
    fs::remove_file(fx.transcript("s-2")).unwrap();
    fx.all();
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    let row = transcripts(&t, S2);
    assert_eq!(
        (row["state"].as_str(), row["reason"].as_str()),
        (Some("gap"), Some("its transcript is empty"))
    );
}
