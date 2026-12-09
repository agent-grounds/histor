//! The models that served a held Claude Code session: one field of each
//! reply line, `message.model`, read from its transcript and its subagents'
//! transcripts, and nothing else of any line. No turn is decoded.
//! §FS-sources.8 §FS-sources.4 §DF-served-models

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::{json, Value};

use super::capture::{Body, File};

/// The harness whose transcripts name the model that served each reply.
pub const HARNESS: &str = "claude-code";

/// What the harness names as the model of a reply no model made.
const SYNTHETIC: &str = "<synthetic>";

/// The distinct models the `assistant` lines of the file at `path` name,
/// sorted; a line that is not such a JSON object names none. A file that
/// cannot be read names none here: staging reads it again and refuses.
/// §FS-sources.8 item 1
fn models(path: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Ok(f) = fs::File::open(path) else {
        return out;
    };
    let reply = b"\"assistant\"";
    for line in BufReader::new(f).split(b'\n') {
        let Ok(line) = line else {
            break;
        };
        // Only a line that can be a reply is parsed at all.
        if !line.windows(reply.len()).any(|w| w == reply) {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        if v["type"] != "assistant" {
            continue;
        }
        let model = v["message"]["model"].as_str();
        if let Some(m) = model.filter(|m| !m.is_empty() && *m != SYNTHETIC) {
            out.insert(m.to_string());
        }
    }
    out
}

/// A session's `served` rows: one `{transcript, models}` per file that names
/// a model, among its transcript, the first of `files`, and each `*.jsonl`
/// file under `subagents`, the session's `subagents/` path, in path order.
/// §FS-sources.8 item 1 §DF-subagent-is-part-of-its-session
pub fn rows(files: &[File], subagents: Option<&[u8]>) -> Vec<Value> {
    let read = |i: usize, f: &File| {
        let sub = |s: &[u8]| f.path.starts_with(s) && f.path.ends_with(b".jsonl");
        i == 0 || subagents.is_some_and(sub)
    };
    files
        .iter()
        .enumerate()
        .filter(|(i, f)| read(*i, f))
        .filter_map(|(_, f)| {
            let Body::Path(path) = &f.body else {
                return None;
            };
            let m = models(path);
            let at = String::from_utf8_lossy(&f.path);
            (!m.is_empty()).then(|| json!({"transcript": at, "models": m}))
        })
        .collect()
}
