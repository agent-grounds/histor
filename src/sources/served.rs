//! The models that served a held Claude Code session: one field of each
//! reply line, `message.model`, read from its transcript and its subagents'
//! transcripts as their bytes are staged, and nothing else of any line. No
//! turn is decoded. §FS-sources.8 §FS-sources.4 §DF-served-models

use std::collections::BTreeSet;
use std::io::{self, Read};

use serde_json::{json, Value};

use super::capture::File;

/// The harness whose transcripts name the model that served each reply.
pub const HARNESS: &str = "claude-code";

/// What the harness names as the model of a reply no model made.
const SYNTHETIC: &str = "<synthetic>";

/// The paths of the files whose served models a keep reads: the session's
/// transcript, the first of `files`, and each `*.jsonl` file under
/// `subagents`, the session's `subagents/` path. §FS-sources.8 item 1
/// §DF-subagent-is-part-of-its-session
pub fn scanned(files: &[File], subagents: Option<&[u8]>) -> BTreeSet<Vec<u8>> {
    let sub = |f: &File| subagents.is_some_and(|s| f.path.starts_with(s));
    let sub = |f: &File| sub(f) && f.path.ends_with(b".jsonl");
    let scanned = files.iter().enumerate().filter(|(i, f)| *i == 0 || sub(f));
    scanned.map(|(_, f)| f.path.clone()).collect()
}

/// A file's bytes on their way to staging, read line by line for the models
/// its reply lines name, so the models are those of exactly the bytes held.
/// §FS-sources.8 item 1 §DF-served-models
pub struct Tee<R> {
    inner: R,
    line: Vec<u8>,
    models: BTreeSet<String>,
}

impl<R: Read> Tee<R> {
    pub fn new(inner: R) -> Tee<R> {
        Tee {
            inner,
            line: Vec::new(),
            models: BTreeSet::new(),
        }
    }

    /// The `served` row of the file at `path`, read to its end, when it
    /// names a model: its path under the session and its distinct models,
    /// sorted. §FS-sources.8 item 1
    pub fn row(mut self, path: &[u8]) -> Option<Value> {
        self.end_line();
        let at = String::from_utf8_lossy(path);
        (!self.models.is_empty()).then(|| json!({"transcript": at, "models": self.models}))
    }

    fn end_line(&mut self) {
        self.models.extend(model(&self.line));
        self.line.clear();
    }
}

impl<R: Read> Read for Tee<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let mut rest = &buf[..n];
        while let Some(i) = rest.iter().position(|b| *b == b'\n') {
            self.line.extend_from_slice(&rest[..i]);
            self.end_line();
            rest = &rest[i + 1..];
        }
        self.line.extend_from_slice(rest);
        Ok(n)
    }
}

/// The model one line names: only an `assistant` line names one, and
/// `<synthetic>` and an empty value name none. A line a strict JSON read
/// refuses is read again with its surrogate escapes as U+FFFD, so an escaped
/// lone surrogate hides no model. §FS-sources.8 item 1 §DF-served-models
fn model(line: &[u8]) -> Option<String> {
    let reply = b"\"assistant\"";
    // Only a line that can be a reply is parsed at all.
    if !line.windows(reply.len()).any(|w| w == reply) {
        return None;
    }
    let v = serde_json::from_slice::<Value>(line)
        .or_else(|_| serde_json::from_slice::<Value>(&lenient(line)))
        .ok()?;
    if v["type"] != "assistant" {
        return None;
    }
    let m = v["message"]["model"].as_str()?;
    (!m.is_empty() && m != SYNTHETIC).then(|| m.to_string())
}

/// `line` with each escape of a UTF-16 surrogate, paired or not, rewritten
/// as the escape of U+FFFD; an escaped backslash is left as it is.
fn lenient(line: &[u8]) -> Vec<u8> {
    let mut out = line.to_vec();
    let mut i = 0;
    while i + 1 < out.len() {
        if out[i] != b'\\' {
            i += 1;
            continue;
        }
        let hex = out
            .get(i + 2..i + 6)
            .and_then(|h| std::str::from_utf8(h).ok());
        let unit = hex.and_then(|h| u16::from_str_radix(h, 16).ok());
        if out[i + 1] == b'u' && unit.is_some_and(|u| (0xD800..0xE000).contains(&u)) {
            out[i + 2..i + 6].copy_from_slice(b"FFFD");
        }
        i += 2;
    }
    out
}
