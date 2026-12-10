//! The models that served a held Claude Code session: one field of each
//! reply line, `message.model`, read from its transcript and its subagents'
//! transcripts as their bytes are staged, and nothing else of any line. No
//! turn is decoded. §FS-sources.8 §FS-sources.4 §DF-served-models

use std::collections::BTreeSet;
use std::io::{self, Read};

use serde_json::{json, Value};

use super::capture::File;
use super::served_line::Line;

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
/// No line is held whole: each is read as its bytes pass. §FS-sources.8 item 1
/// §DF-served-models §DF-served-model-read-as-it-passes
pub struct Tee<R> {
    inner: R,
    line: Line,
    models: BTreeSet<String>,
}

impl<R: Read> Tee<R> {
    pub fn new(inner: R) -> Tee<R> {
        Tee {
            inner,
            line: Line::default(),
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

    /// `<synthetic>` and an empty value name no model. §FS-sources.8 item 1
    fn end_line(&mut self) {
        let m = std::mem::take(&mut self.line).model();
        self.models
            .extend(m.filter(|m| !m.is_empty() && m != SYNTHETIC));
    }
}

impl<R: Read> Read for Tee<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let mut rest = &buf[..n];
        while let Some(i) = rest.iter().position(|b| *b == b'\n') {
            self.line.feed(&rest[..i]);
            self.end_line();
            rest = &rest[i + 1..];
        }
        self.line.feed(rest);
        Ok(n)
    }
}
