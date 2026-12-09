//! What stands where a session's transcript is located, on a synthetic Panta
//! member: a file that holds none of the session is no transcript of it.
//! Every byte is made up here. §FS-sources.3 §FS-keep.7 item 4
//! §DF-transcript-names-its-session

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

use crate::common::{Env, Run};
use crate::fixture::{has_git, repo};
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
