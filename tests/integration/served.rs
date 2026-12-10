//! A Claude Code session's subagents and the models that served it, on
//! synthetic layouts: subagents are held as part of their session, and the
//! model rows and the PR block name every model that served the work.
//! §FS-sources.3 §FS-sources.8 §FS-trace.7 item 2 §DF-served-models
//! §DF-subagent-is-part-of-its-session §DF-unreadable-session-file-is-a-gap

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{Env, Run};
use crate::fixture::{body, has_git, repo, tree};

pub const OPUS: &str = "claude-opus-4-1";
pub const HAIKU: &str = "claude-haiku-4-5";
pub const SONNET: &str = "claude-sonnet-4-5";

/// Synthetic transcript lines: a prompt, a reply from each model, and a
/// reply no model made.
pub fn lines(models: &[&str]) -> String {
    let mut out = String::from("{\"type\":\"user\",\"message\":{\"content\":\"synthetic\"}}\n");
    for m in models {
        out.push_str(&format!(
            "{{\"type\":\"assistant\",\"message\":{{\"model\":\"{m}\",\"content\":[]}}}}\n"
        ));
    }
    out.push_str("{\"type\":\"assistant\",\"message\":{\"model\":\"<synthetic>\"}}\n");
    out
}

/// Writes `text`; a `.jsonl` file opens with a line naming its stem as its
/// session id, as a harness's transcript names its session.
pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let named = match path.extension().is_some_and(|e| e == "jsonl") {
        true => {
            let id = path.file_stem().unwrap().to_str().unwrap();
            format!("{{\"type\":\"user\",\"sessionId\":\"{id}\"}}\n{text}")
        }
        false => text.to_string(),
    };
    fs::write(path, named).unwrap();
}

pub struct Fx {
    pub env: Env,
    pub root: PathBuf,
    /// The Claude Code project directory the sessions' transcripts are in.
    pub store: PathBuf,
    pub work: String,
}

/// A root whose invocation records ran `sessions`, each `(id, requested
/// model)`, in state `implement`, in a scope whose `[links]` add the model
/// and cost lines, and a work begun on a checkout.
pub fn setup(tag: &str, sessions: &[(&str, &str)]) -> Option<Fx> {
    if !has_git() {
        return None;
    }
    let env = Env::new(tag);
    let plans = env.dir.join("plans");
    let root = plans.join("p1");
    write(&root.join("demo.rhei.md"), "# Plan\n");
    for (i, (id, model)) in sessions.iter().enumerate() {
        let inv = format!(
            r#"{{"agent":"slot-1","agent_family":"claude-code","run_id":"r1","task_id":"t{i}","state":"implement","model":"{model}","cli_session":{{"id":"{id}"}}}}"#
        );
        write(
            &root.join(format!("runtime/accounting/invocations/i{i}.json")),
            &inv,
        );
    }
    let app = repo(&env.dir.join("app"), "sha1");
    let links = [
        ("pr_models      = false", "pr_models      = true"),
        ("pr_cost        = false", "pr_cost        = true"),
    ];
    env.scope("demo", &[&plans], &[&app], &links);
    let r = env.histor(&["begin", "--scope", "demo", "--repo", app.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.out());
    let work = r.out().trim().to_string();
    let store = env.dir.join("home/.claude/projects/-srv-work-app");
    Some(Fx {
        env,
        root: fs::canonicalize(&root).unwrap(),
        store,
        work,
    })
}

impl Fx {
    pub fn keep_all(&self) -> Run {
        self.env
            .histor(&["--json", "keep", "--scope", "demo", "--all"])
    }

    /// Keeps everything, then the root as part of the work.
    pub fn keep(&self) -> Value {
        let all = self.keep_all();
        assert_eq!(all.code, 0, "{}", all.out());
        let root = self.root.to_str().unwrap();
        let r = self
            .env
            .histor(&["keep", "--scope", "demo", root, "--work", &self.work]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        all.json()
    }

    fn block(&self) -> String {
        let r = self
            .env
            .histor(&["trace", "--scope", "demo", &self.work, "--format", "pr"]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        r.out()
    }

    pub fn models(&self) -> Vec<Value> {
        let r = self
            .env
            .histor(&["--json", "trace", "--scope", "demo", &self.work]);
        r.json()["models"].as_array().unwrap().clone()
    }
}

/// The paths a keep record holds under the session `id`, without the top.
pub fn held(fx: &Fx, rec: &Value, id: &str) -> Vec<String> {
    let rec = rec["record"].as_str().unwrap();
    let under = format!("claude-code/{id}");
    tree(&fx.env, "demo", rec)
        .into_iter()
        .filter_map(|e| Some(e.0.split_once('/')?.1.to_string()))
        .filter(|p| p.starts_with(&under))
        .collect()
}

/// The `(path, reason)` omissions a keep result names under session `id`.
pub fn omitted(rec: &Value, id: &str) -> Vec<(String, String)> {
    let under = format!("claude-code/{id}");
    let mut v: Vec<(String, String)> = rec["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| {
            let p = o["path"].as_str()?.split_once('/')?.1.to_string();
            Some((p, o["reason"].as_str()?.to_string()))
        })
        .filter(|o| o.0.starts_with(&under))
        .collect();
    v.sort();
    v
}

fn block_of(work: &str, lines: &[String], cost: &str) -> String {
    let mut out = format!("<!-- histor:v1:start -->\nHistor-Work: {work}\n");
    for l in lines {
        out.push_str(&format!("Histor-Model: {l}\n"));
    }
    out.push_str(&format!("Histor-Cost: {cost}\n<!-- histor:v1:end -->\n"));
    out
}

const UNPRICED: &str = "0 micro-USD exactly as recorded; 1 of unknown cost";

/// §FS-sources.3 §FS-sources.8 §FS-trace.7 item 2 §DF-subagent-is-part-of-its-session
/// §DF-served-models: a session with two subagents, one on another model:
/// both are held with their metadata, the other model gets a `transcript`
/// row under the same role, with no spend of its own, and the block names it.
#[test]
fn a_subagent_on_another_model_is_held_and_named() {
    let Some(fx) = setup("served-subagents", &[("s-a", OPUS)]) else {
        return;
    };
    write(&fx.store.join("s-a.jsonl"), &lines(&[OPUS]));
    let sub = fx.store.join("s-a/subagents");
    write(&sub.join("agent-1.jsonl"), &lines(&[OPUS]));
    write(
        &sub.join("agent-1.meta.json"),
        "{\"agentType\":\"general\"}\n",
    );
    write(&sub.join("agent-2.jsonl"), &lines(&[HAIKU, HAIKU]));
    write(
        &sub.join("agent-2.meta.json"),
        "{\"agentType\":\"Explore\"}\n",
    );
    let all = fx.keep();
    let want = [
        "claude-code/s-a.jsonl",
        "claude-code/s-a/subagents/agent-1.jsonl",
        "claude-code/s-a/subagents/agent-1.meta.json",
        "claude-code/s-a/subagents/agent-2.jsonl",
        "claude-code/s-a/subagents/agent-2.meta.json",
    ];
    assert_eq!(held(&fx, &all, "s-a"), want);
    let rows = fx.models();
    let haiku = rows
        .iter()
        .find(|r| r["model"] == HAIKU)
        .expect("a haiku row");
    assert_eq!(haiku["source_unit"], "transcript", "{haiku}");
    assert_eq!(haiku["role"], "implement", "{haiku}");
    assert_eq!(haiku["requested"], OPUS, "{haiku}");
    assert_eq!(haiku["known_micro_usd"], Value::Null, "{haiku}");
    assert_eq!(haiku["unknown_count"], "0", "{haiku}");
    let lines = [
        format!("implement {HAIKU} claude-code 1 transcript requested {OPUS}"),
        format!("implement {OPUS} claude-code 1"),
    ];
    assert_eq!(fx.block(), block_of(&fx.work, &lines, UNPRICED));
}

/// §FS-sources.3 §FS-sources.8 item 1 §DF-subagent-is-part-of-its-session: a
/// workflow's subtree under `subagents/workflows/` is held, its journal
/// included, and its agents' models are read.
#[test]
fn a_workflow_subtree_is_held_and_its_models_read() {
    let Some(fx) = setup("served-workflows", &[("s-w", OPUS)]) else {
        return;
    };
    write(&fx.store.join("s-w.jsonl"), &lines(&[OPUS]));
    let wf = fx.store.join("s-w/subagents/workflows/wf_1");
    write(&wf.join("journal.jsonl"), "{\"type\":\"started\"}\n");
    write(&wf.join("agent-3.jsonl"), &lines(&[SONNET]));
    write(
        &wf.join("agent-3.meta.json"),
        "{\"agentType\":\"worker\"}\n",
    );
    let all = fx.keep();
    let want = [
        "claude-code/s-w.jsonl",
        "claude-code/s-w/subagents/workflows/wf_1/agent-3.jsonl",
        "claude-code/s-w/subagents/workflows/wf_1/agent-3.meta.json",
        "claude-code/s-w/subagents/workflows/wf_1/journal.jsonl",
    ];
    assert_eq!(held(&fx, &all, "s-w"), want);
    let lines = [
        format!("implement {OPUS} claude-code 1"),
        format!("implement {SONNET} claude-code 1 transcript requested {OPUS}"),
    ];
    assert_eq!(fx.block(), block_of(&fx.work, &lines, UNPRICED));
}

/// §FS-sources.8 item 2 §FS-trace.7 item 2 §DF-served-models: under a
/// fallback, another model served the whole session: the row names the
/// served model and keeps the requested one, in JSON, text and the block.
#[test]
fn a_fallback_row_names_the_served_model() {
    let Some(fx) = setup("served-fallback", &[("s-f", OPUS)]) else {
        return;
    };
    write(&fx.store.join("s-f.jsonl"), &lines(&[SONNET, SONNET]));
    fx.keep();
    let rows = fx.models();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["model"], SONNET);
    assert_eq!(rows[0]["requested"], OPUS);
    assert_eq!(rows[0]["source_unit"], "invocation");
    let text = fx
        .env
        .histor(&["trace", "--scope", "demo", &fx.work, "--models"]);
    let line = text
        .out()
        .lines()
        .find(|l| l.starts_with("model "))
        .unwrap()
        .to_string();
    assert!(
        line.contains(&format!(" requested {OPUS} invocations 1")),
        "{line}"
    );
    let lines = [format!("implement {SONNET} claude-code 1 requested {OPUS}")];
    assert_eq!(fx.block(), block_of(&fx.work, &lines, UNPRICED));
}

/// §FS-sources.8 item 4 §FS-trace.7 item 2: a session served by the model it
/// requested, its subagent on that model too, leaves the rows and the block
/// as they were: no `requested`, no further row, the same bytes.
#[test]
fn the_requested_model_serving_leaves_the_block_as_it_was() {
    let Some(fx) = setup("served-common", &[("s-c", OPUS)]) else {
        return;
    };
    write(&fx.store.join("s-c.jsonl"), &lines(&[OPUS]));
    write(
        &fx.store.join("s-c/subagents/agent-1.jsonl"),
        &lines(&[OPUS]),
    );
    let all = fx.keep();
    let lines = [format!("implement {OPUS} claude-code 1")];
    assert_eq!(fx.block(), block_of(&fx.work, &lines, UNPRICED));
    let rows = fx.models();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].get("requested").is_none(), "{}", rows[0]);
    // The models were read, and changed nothing.
    let b = body(&fx.env, "demo", all["record"].as_str().unwrap());
    let items = b["details"]["items"].as_array().unwrap().iter();
    let item = items.clone().find(|i| i["kind"] == "session").unwrap();
    assert_eq!(
        item["served"][0]["models"],
        serde_json::json!([OPUS]),
        "{item}"
    );
}

/// §FS-sources.8 item 3 §DF-served-models: two rows of one role that
/// requested different models, each with a subagent on a third, give the
/// third one row per request, each counting its own transcript, rather than
/// crediting the first request with both.
#[test]
fn a_further_model_is_counted_under_each_request() {
    let Some(fx) = setup("served-two", &[("s-1", OPUS), ("s-2", SONNET)]) else {
        return;
    };
    for (id, model) in [("s-1", OPUS), ("s-2", SONNET)] {
        write(&fx.store.join(format!("{id}.jsonl")), &lines(&[model]));
        let sub = fx.store.join(format!("{id}/subagents/agent-1.jsonl"));
        write(&sub, &lines(&[HAIKU]));
    }
    fx.keep();
    let lines = [
        format!("implement {HAIKU} claude-code 1 transcript requested {OPUS}"),
        format!("implement {HAIKU} claude-code 1 transcript requested {SONNET}"),
        format!("implement {OPUS} claude-code 1"),
        format!("implement {SONNET} claude-code 1"),
    ];
    let cost = "0 micro-USD exactly as recorded; 2 of unknown cost";
    assert_eq!(fx.block(), block_of(&fx.work, &lines, cost));
}

/// §FS-sources.8 item 1 §DF-served-models: a reply line carrying an escaped
/// lone surrogate, which a strict JSON reader refuses, still names its model.
#[test]
fn a_lone_surrogate_escape_hides_no_model() {
    let Some(fx) = setup("served-surrogate", &[("s-s", OPUS)]) else {
        return;
    };
    let mut text = lines(&[OPUS]);
    let content = r#"[{"type":"text","text":"\ud83d \\ud83d"}]"#;
    let reply =
        format!(r#"{{"type":"assistant","message":{{"model":"{SONNET}","content":{content}}}}}"#);
    text.push_str(&format!("{reply}\n"));
    write(&fx.store.join("s-s.jsonl"), &text);
    fx.keep();
    let lines = [
        format!("implement {OPUS} claude-code 1"),
        format!("implement {SONNET} claude-code 1 transcript requested {OPUS}"),
    ];
    assert_eq!(fx.block(), block_of(&fx.work, &lines, UNPRICED));
}

/// §FS-sources.8 item 1 §FS-append.1 step 4 §DF-served-model-read-as-it-passes:
/// a reply line is read for its model as its bytes pass, never held whole, so
/// a transcript with a 64 MiB reply line is kept within an 8 MiB data segment
/// and that line still names its model.
#[test]
fn a_long_reply_line_is_read_in_bounded_memory() {
    use std::io::Write;
    let Some(fx) = setup("served-long", &[("s-l", OPUS)]) else {
        return;
    };
    let path = fx.store.join("s-l.jsonl");
    write(&path, &lines(&[OPUS]));
    let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
    let head = format!(r#"{{"type":"assistant","message":{{"model":"{SONNET}","content":"#);
    f.write_all(format!(r#"{head}[{{"type":"text","text":""#).as_bytes())
        .unwrap();
    let chunk = "synthetic \\\"reply\\\" \\u00e9 ".repeat(1 << 15);
    let mut written = 0;
    while written < 64 << 20 {
        f.write_all(chunk.as_bytes()).unwrap();
        written += chunk.len();
    }
    f.write_all(b"\"}]}}\n").unwrap();
    drop(f);
    let all = fx
        .env
        .command(&["--json", "keep", "--scope", "demo", "--all"]);
    let o = crate::common::data_limited(&all, 8 << 10).output().unwrap();
    assert!(
        o.status.success(),
        "keep --all under an 8 MiB data limit: {}\n{}",
        o.status,
        String::from_utf8_lossy(&o.stderr)
    );
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    let b = body(&fx.env, "demo", v["record"].as_str().unwrap());
    let items = b["details"]["items"].as_array().unwrap().iter();
    let item = items.clone().find(|i| i["kind"] == "session").unwrap();
    let served = &item["served"][0];
    assert_eq!(
        served["models"],
        serde_json::json!([OPUS, SONNET]),
        "{served}"
    );
}
