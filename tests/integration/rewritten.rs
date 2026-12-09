//! An invocation record rewritten after rhei wrote it, on a synthetic Panta
//! member: rhei writes each record once, beside a start record of the same
//! resolution, so a record that changed, or that disagrees with its start
//! record, is reported instead of answered from. Every byte is made up here.
//! §FS-sources.5 item 3 §DF-model-matches-its-start-record

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::Env;
use crate::fixture::{body, has_git, repo};
use crate::members::{agent_start, member, retain, row};

pub const OPUS: &str = "claude-opus-5-5";
pub const HAIKU: &str = "claude-haiku-4-5";

/// A member whose implement session its accounting names, from an
/// invocation whose start record handed the agent [`OPUS`], in a scope whose
/// policy requires `accounting` and `accounting-transcripts` and adds the
/// model lines to the PR block, and the work begun on its root.
pub struct Fx {
    pub env: Env,
    pub root: PathBuf,
    pub record: PathBuf,
    pub work: String,
}

pub fn setup(tag: &str) -> Option<Fx> {
    if !has_git() {
        return None;
    }
    let env = Env::new(tag);
    let app = repo(&env.dir.join("app"), "sha1");
    let project = env.dir.join("plans/panta");
    let runs = [("ticket.implement", "implement", Some("s-1"))];
    let (root, ids) = member(&project, "m-1", &runs);
    let config = json!({"agent": "cld", "family": "claude-code", "model": OPUS,
                        "model_name": OPUS, "model_provider": "anthropic"});
    let config = retain(&project, config.to_string().as_bytes());
    agent_start(&project, &ids[0], retain(&project, b"prompt\n"), config);
    let links = [("pr_models      = false", "pr_models      = true")];
    env.scope("demo", &[&env.dir.join("plans")], &[&app], &links);
    let file = env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let text: String = text
        .lines()
        .map(|l| match l.starts_with("require ") {
            true => "require = [\"accounting\", \"accounting-transcripts\"]\n".to_string(),
            false => format!("{l}\n"),
        })
        .collect();
    fs::write(&file, text).unwrap();
    let args = ["begin", "--scope", "demo", "--rhei", root.to_str().unwrap()];
    let r = env.histor_in(&app, &args, &[], b"");
    assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
    let work = r.out().trim().to_string();
    let record = root.join(format!("runtime/accounting/invocations/{:032x}.json", 1));
    Some(Fx {
        env,
        root,
        record,
        work,
    })
}

impl Fx {
    /// Keeps everything, then the root as part of the work.
    pub fn keep(&self) -> Value {
        let r = self
            .env
            .histor(&["--json", "keep", "--scope", "demo", "--all"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let root = self.root.to_str().unwrap();
        let args = [
            "--json", "keep", "--scope", "demo", root, "--work", &self.work,
        ];
        let r = self.env.histor(&args);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.json()
    }

    pub fn trace(&self) -> (i32, Value) {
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

    /// Rewrites the record's model, as an agent or a person editing it would.
    pub fn rewrite(&self, model: &str) {
        let mut v: Value = serde_json::from_slice(&fs::read(&self.record).unwrap()).unwrap();
        v["model"] = json!(model);
        fs::write(&self.record, v.to_string()).unwrap();
    }

    pub fn models(t: &Value) -> Vec<String> {
        let rows = t["models"].as_array().unwrap();
        let mut v: Vec<String> = rows
            .iter()
            .map(|m| {
                format!(
                    "{} {}",
                    m["role"].as_str().unwrap(),
                    m["model"].as_str().unwrap_or("null")
                )
            })
            .collect();
        v.sort();
        v
    }
}

/// §FS-sources.5 item 3 §DF-model-matches-its-start-record: a record whose
/// model is not the one its start record handed the agent, rewritten before
/// any keep held it, turns its root's `accounting` row into a gap naming it,
/// so the work answers `partial` on the root, although nothing held the
/// record's earlier bytes to compare.
#[test]
fn a_record_its_start_record_contradicts_is_a_gap() {
    let Some(fx) = setup("rewritten-model") else {
        return;
    };
    fx.rewrite(HAIKU);
    let v = fx.keep();
    let target = v["items"][0]["target"].as_str().unwrap().to_string();
    let b = body(&fx.env, "demo", v["record"].as_str().unwrap());
    let accounting = row(&b, "accounting", &target);
    let reason = format!(
        "1 of 1 invocation records name a model their start record did not hand: \
         runtime/accounting/invocations/{:032x}.json",
        1
    );
    assert_eq!(
        (accounting["state"].as_str(), accounting["reason"].as_str()),
        (Some("gap"), Some(reason.as_str()))
    );
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    let gaps: Vec<(&str, &str)> = t["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| (g["subject"].as_str().unwrap(), g["code"].as_str().unwrap()))
        .collect();
    assert_eq!(gaps, [(target.as_str(), "missing_required")], "{t}");
    assert_eq!(
        Fx::models(&t),
        ["implement null"],
        "neither model is claimed"
    );
    let pr = block(&fx);
    assert!(
        pr.contains("Histor-Model: implement unknown claude-code 1\n"),
        "{pr}"
    );
    assert!(!pr.contains(HAIKU) && !pr.contains(OPUS), "{pr}");
}

/// §FS-sources.5 item 3: the record rhei wrote, whose model is the one its
/// start record handed, is no gap: the work answers `complete`.
#[test]
fn a_record_its_start_record_agrees_with_is_no_gap() {
    let Some(fx) = setup("rewritten-none") else {
        return;
    };
    fx.keep();
    let (code, t) = fx.trace();
    assert_eq!(code, 0, "{t}");
    assert_eq!(Fx::models(&t), [format!("implement {OPUS}")]);
}

/// The gaps of `t` as `(subject, code)`.
fn gaps(t: &Value) -> Vec<(String, String)> {
    let gaps = t["gaps"].as_array().unwrap();
    let pair = |g: &Value| {
        (
            g["subject"].as_str().unwrap().into(),
            g["code"].as_str().unwrap().into(),
        )
    };
    gaps.iter().map(pair).collect()
}

/// The work's PR block.
fn block(fx: &Fx) -> String {
    let args = ["trace", "--scope", "demo", &fx.work, "--format", "pr"];
    fx.env.histor(&args).out()
}

/// The root's id, as the keep named its target.
fn root_id(v: &Value) -> String {
    v["items"][0]["target"].as_str().unwrap().to_string()
}

/// §FS-sources.1 §FS-trace.6 §DF-held-record-is-not-rewritten: a record
/// rewritten after a keep held it, its start record rewritten to agree, is a
/// `record_rewritten` gap of its root, and the answer and the PR block keep
/// the model the record first held named.
#[test]
fn a_held_record_rewritten_later_is_a_conflict_and_its_rows_stay() {
    let Some(fx) = setup("rewritten-held") else {
        return;
    };
    let root = root_id(&fx.keep());
    fx.rewrite(HAIKU);
    let project = fx.root.parent().unwrap();
    let config = json!({"agent": "cld", "family": "claude-code", "model": HAIKU,
                        "model_name": HAIKU, "model_provider": "anthropic"});
    let config = retain(project, config.to_string().as_bytes());
    let id: Value = serde_json::from_slice(&fs::read(&fx.record).unwrap()).unwrap();
    let id = id["invocation_id"].as_str().unwrap();
    agent_start(project, id, retain(project, b"prompt\n"), config);
    let v = fx.keep();
    let b = body(&fx.env, "demo", v["record"].as_str().unwrap());
    assert_eq!(
        row(&b, "accounting", &root)["state"],
        "present",
        "the start record agrees"
    );
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    assert_eq!(
        gaps(&t),
        [(root.clone(), "record_rewritten".to_string())],
        "{t}"
    );
    let g = &t["gaps"][0];
    let detail = g["detail"].as_str().unwrap();
    assert!(
        detail.starts_with(&format!(
            "runtime/accounting/invocations/{:032x}.json holds other bytes",
            1
        )),
        "{detail}"
    );
    assert_eq!(Fx::models(&t), [format!("implement {OPUS}")]);
    let pr = block(&fx);
    assert!(
        pr.contains(&format!("Histor-Model: implement {OPUS} claude-code 1\n")),
        "{pr}"
    );
    assert!(!pr.contains(HAIKU), "{pr}");
}

/// §FS-sources.1 §DF-held-record-is-not-rewritten: a held record rewritten
/// to name another session, whose transcript names it, credits that session
/// to nothing: the rewrite is a gap, and the rows still name the session the
/// record first named.
#[test]
fn a_held_record_rewritten_to_another_session_is_a_conflict() {
    let Some(fx) = setup("rewritten-session") else {
        return;
    };
    let root = root_id(&fx.keep());
    let foreign = fx.env.dir.join("other/s-9.jsonl");
    fs::create_dir_all(foreign.parent().unwrap()).unwrap();
    fs::write(&foreign, "{\"sessionId\":\"s-9\"}\n").unwrap();
    let mut v: Value = serde_json::from_slice(&fs::read(&fx.record).unwrap()).unwrap();
    v["cli_session"] = json!({"id": "s-9", "store_path": foreign.to_str().unwrap()});
    fs::write(&fx.record, v.to_string()).unwrap();
    fx.keep();
    let (code, t) = fx.trace();
    assert_eq!(code, 3, "{t}");
    assert!(
        gaps(&t).contains(&(root, "record_rewritten".to_string())),
        "{t}"
    );
    let named: Vec<&str> = t["models"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["transcripts"].as_array().unwrap())
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(named.len(), 1, "{t}");
    assert!(named[0].ends_with("/s-1"), "{t}");
}
