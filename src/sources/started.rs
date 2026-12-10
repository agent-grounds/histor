//! What an agent invocation's start record says of how rhei started it: the
//! argument list it handed the OS, the directory it started in, and the
//! configuration it resolved. rhei writes one start record per invocation,
//! before the agent spawns, under the root's `runtime/evidence/runs/` or, for a
//! Panta member, its project's. §FS-sources.5 item 3 §FS-workspace.1
//! §DF-transcript-chosen-by-its-start-record

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::capture::File;
use super::panta;
use super::rhei::{id_of, is_invocation, read_record, sorted_dir};

/// One agent start record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Start {
    pub argv: Vec<String>,
    pub cwd: Option<String>,
}

impl Start {
    pub fn parse(v: &Value) -> Start {
        let argv = v["argv"].as_array().into_iter().flatten();
        Start {
            argv: argv.filter_map(|a| a.as_str().map(String::from)).collect(),
            cwd: id_of(&v["cwd"]).map(String::from),
        }
    }

    /// The value the argument list sets `name` to, as one of the `NAME=value`
    /// assignments an `env` wrapper takes before the command. An assignment
    /// inside a shell command string is not read: its value is the shell's
    /// to expand. §DF-transcript-inside-its-start-record
    pub fn env(&self, name: &str) -> Option<&str> {
        let (first, rest) = self.argv.split_first()?;
        if Path::new(first).file_name().is_none_or(|n| n != "env") {
            return None;
        }
        let set = rest.iter().map_while(|a| a.split_once('='));
        let mut set = set.take_while(|(k, _)| !k.is_empty() && !k.starts_with('-'));
        let value = set.find_map(|(k, v)| (k == name).then_some(v));
        value.filter(|v| !v.is_empty())
    }
}

/// The directories a root's start records are under: its own and, for a
/// Panta member, its project's. §FS-workspace.1
fn runs(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.join("runtime/evidence/runs")];
    if let Some((project, _)) = panta::member(root) {
        out.push(project.join("runtime/evidence/runs"));
    }
    out
}

/// Whether `start` is the start record rhei wrote for the invocation record
/// `record`: an agent's (`kind` `agent`), of the record's `task_id` and
/// `state`. rhei writes both from one identity, the `invocation_id` that
/// spells the task and state too, so a record naming another invocation's
/// start record was rewritten. §FS-sources.5 item 3
/// §DF-record-names-its-own-start-record
fn owns(start: &Value, record: &Value) -> bool {
    start["kind"] == "agent"
        && id_of(&start["task_id"]) == id_of(&record["task_id"])
        && id_of(&start["state"]) == id_of(&record["state"])
}

/// The start record of the invocation the record `invocation`, relative to
/// `root`, names by its `invocation_id`, read from disk: the first
/// `*.start.json` of `root`'s runs with that `invocation_id` that is the
/// record's own, each record read as the root's walk holds it, through no
/// symbolic link and never from a FIFO. §DF-record-names-its-own-start-record
/// §FS-sources.1 §DF-record-read-as-held
pub fn of(root: &Path, invocation: &str) -> Option<Start> {
    let record: Value = serde_json::from_slice(&read_record(&root.join(invocation))?).ok()?;
    let id = id_of(&record["invocation_id"])?;
    for dir in runs(root) {
        let real = |e: &fs::DirEntry| e.file_type().is_ok_and(|t| t.is_dir());
        for run in sorted_dir(&dir).into_iter().filter(real) {
            for e in sorted_dir(&run.path()) {
                let name = e.file_name();
                if !name.to_string_lossy().ends_with(".start.json") {
                    continue;
                }
                let Some(bytes) = read_record(&e.path()) else {
                    continue;
                };
                let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
                    continue;
                };
                if id_of(&v["invocation_id"]) == Some(id) && owns(&v, &record) {
                    return Some(Start::parse(&v));
                }
            }
        }
    }
    None
}

/// The model a start record handed the agent: its stored configuration's
/// `model_name`, else its `model`, as rhei hands it; with no configuration
/// histor holds naming one, the value after `--model` in its argument list.
/// `object` reads a held evidence object by its SHA-256.
fn handed<'a>(v: &Value, object: impl Fn(&str) -> Option<&'a File>) -> Option<String> {
    let c = &v["config"];
    let sha = match c["stored"].as_str() {
        Some("original") => c["sha256"].as_str(),
        Some("redacted") => c["stored_sha256"].as_str(),
        _ => None,
    };
    let config = sha
        .and_then(object)
        .and_then(|f| f.body.read().ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let named = config.and_then(|c| {
        id_of(&c["model_name"])
            .or(id_of(&c["model"]))
            .map(String::from)
    });
    named.or_else(|| {
        let argv = Start::parse(v).argv;
        let at = argv.iter().position(|a| a == "--model");
        let flag = at.and_then(|i| argv.get(i + 1)).cloned();
        flag.or_else(|| {
            argv.iter()
                .find_map(|a| a.strip_prefix("--model=").map(String::from))
        })
    })
}

/// How a root's held invocation records stand against the start records
/// naming their `invocation_id`, each list of record paths sorted.
/// §FS-sources.5 item 3 §DF-record-names-its-own-start-record
/// §DF-model-matches-its-start-record
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// Records naming no `invocation_id`, which rhei writes on every one, in
    /// a root holding a start record that names one.
    pub unnamed: Vec<String>,
    /// Records whose `invocation_id` a held start record names, though no
    /// agent start record of the record's task and state names it.
    pub foreign: Vec<String>,
    /// Records whose `model` is not the model their own start record handed.
    pub mismatched: Vec<String>,
}

impl Judged {
    /// The records whose model is not claimed: neither of two that disagree,
    /// nor one histor cannot hold to the start record rhei wrote with it.
    pub fn contested(&self) -> std::collections::BTreeSet<&str> {
        let all = self
            .unnamed
            .iter()
            .chain(&self.foreign)
            .chain(&self.mismatched);
        all.map(String::as_str).collect()
    }
}

/// Judges each held invocation record by the start record its
/// `invocation_id` names: a record naming none, in a root holding a start
/// record that names one, is `unnamed`, one whose id
/// names only start records that are not its own is `foreign`, and one whose
/// own start record handed another model than its `model` is `mismatched`:
/// rhei writes both once, from the same resolution, so each was rewritten. A
/// record whose id no held start record names, as one of a run made before
/// rhei recorded evidence, or whose own start record says no model, is not
/// judged here. §FS-sources.5 item 3 §DF-record-names-its-own-start-record
/// §DF-model-matches-its-start-record
pub fn judged(files: &[File]) -> Judged {
    let by_path: BTreeMap<&[u8], &File> = files.iter().map(|f| (&f.path[..], f)).collect();
    let read = |f: &File| {
        let b = f.body.read().ok()?;
        serde_json::from_slice::<Value>(&b)
            .ok()
            .filter(Value::is_object)
    };
    let mut starts: BTreeMap<String, Vec<(Value, Option<String>)>> = BTreeMap::new();
    for f in files {
        // A member's start records name objects at their own prefix. §FS-workspace.1
        let (at, p) = panta::split(&f.path);
        if !(p.starts_with(b"runtime/evidence/runs/") && p.ends_with(b".start.json")) {
            continue;
        }
        let Some(v) = read(f) else {
            continue;
        };
        let Some(id) = id_of(&v["invocation_id"]).map(String::from) else {
            continue;
        };
        let object = |h: &str| {
            let path = [
                at,
                format!("runtime/evidence/objects/sha256/{h}").as_bytes(),
            ]
            .concat();
            by_path.get(&path[..]).copied()
        };
        let model = handed(&v, object);
        starts.entry(id).or_default().push((v, model));
    }
    let mut out = Judged::default();
    for f in files.iter().filter(|f| is_invocation(&f.path)) {
        let Some(v) = read(f) else {
            continue;
        };
        let path = String::from_utf8_lossy(&f.path).into_owned();
        let Some(id) = id_of(&v["invocation_id"]) else {
            // Where rhei keyed its start records, it keyed this record too.
            if !starts.is_empty() {
                out.unnamed.push(path);
            }
            continue;
        };
        let Some(named) = starts.get(id) else {
            continue;
        };
        match named.iter().find(|(s, _)| owns(s, &v)) {
            None => out.foreign.push(path),
            Some((_, Some(m))) if v["model"].as_str() != Some(m) => out.mismatched.push(path),
            Some(_) => {}
        }
    }
    out.unnamed.sort();
    out.foreign.sort();
    out.mismatched.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_env_assignment_is_read_from_the_argument_list() {
        let s = Start::parse(&json!({"argv": ["env", "CLAUDE_CONFIG_DIR=/h/.claude2",
            "claude", "-p", "<prompt>"], "cwd": "/w"}));
        assert_eq!(s.env("CLAUDE_CONFIG_DIR"), Some("/h/.claude2"));
        assert_eq!(s.env("CODEX_HOME"), None);
        assert_eq!(s.cwd.as_deref(), Some("/w"));
        // A shell's command string, as rhei hands one, names no store.
        let shell = Start::parse(&json!({"argv": ["sh", "-lc",
            "CLAUDE_CONFIG_DIR=\"$HOME/.claude2\" exec claude \"$@\"", "cld"]}));
        assert_eq!(shell.env("CLAUDE_CONFIG_DIR"), None);
        let after = Start::parse(&json!({"argv": ["/usr/bin/env", "A=1",
            "claude", "CLAUDE_CONFIG_DIR=/h/.claude2"]}));
        assert_eq!(
            after.env("CLAUDE_CONFIG_DIR"),
            None,
            "an argument of the command"
        );
        assert_eq!(after.env("A"), Some("1"));
    }

    #[test]
    fn a_record_is_judged_by_its_start_records_configuration_else_its_argv() {
        let file = |path: &str, v: Value| File {
            path: path.as_bytes().to_vec(),
            kind: "file",
            mode: crate::model::trees::Mode::File,
            body: crate::sources::capture::Body::Bytes(v.to_string().into_bytes()),
        };
        let config = json!({"model": "profile", "model_name": "m-1"});
        let sha = crate::model::ids::hex(&<sha2::Sha256 as sha2::Digest>::digest(
            config.to_string().as_bytes(),
        ));
        let files = vec![
            file(&format!("runtime/evidence/objects/sha256/{sha}"), config),
            file(
                "runtime/evidence/runs/r/a.start.json",
                json!({"kind": "agent", "invocation_id": "a",
                "config": {"sha256": sha, "stored": "original"}, "argv": ["x"]}),
            ),
            file(
                "runtime/evidence/runs/r/b.start.json",
                json!({"kind": "agent", "invocation_id": "b",
                "argv": ["claude", "--model", "m-2"]}),
            ),
            file(
                "runtime/accounting/invocations/1.json",
                json!({"invocation_id": "a", "model": "m-1"}),
            ),
            file(
                "runtime/accounting/invocations/2.json",
                json!({"invocation_id": "b", "model": "m-9"}),
            ),
            file(
                "runtime/accounting/invocations/3.json",
                json!({"invocation_id": "c", "model": "m-9"}),
            ),
        ];
        assert_eq!(
            judged(&files).mismatched,
            ["runtime/accounting/invocations/2.json"]
        );
    }

    #[test]
    fn a_record_is_judged_only_by_the_agent_start_record_of_its_task_and_state() {
        let file = |path: &str, v: Value| File {
            path: path.as_bytes().to_vec(),
            kind: "file",
            mode: crate::model::trees::Mode::File,
            body: crate::sources::capture::Body::Bytes(v.to_string().into_bytes()),
        };
        let start = |kind: &str, id: &str, state: &str| {
            json!({"kind": kind, "invocation_id": id, "task_id": "t", "state": state,
                   "argv": ["claude", "--model", "m-1"]})
        };
        let record = |id: Option<&str>, state: &str| {
            let mut v = json!({"task_id": "t", "state": state, "model": "m-9"});
            if let Some(id) = id {
                v["invocation_id"] = json!(id);
            }
            v
        };
        let runs = "runtime/evidence/runs/r";
        let mut files = vec![
            file(
                &format!("{runs}/a.start.json"),
                start("agent", "a", "implement"),
            ),
            file(
                &format!("{runs}/p.start.json"),
                start("program", "p", "gate"),
            ),
        ];
        let records = [
            (None, "review"),
            (Some("p"), "gate"),
            (Some("a"), "review"),
            (Some("a"), "implement"),
            (Some("z"), "review"),
        ];
        for (n, (id, state)) in records.into_iter().enumerate() {
            let path = format!("runtime/accounting/invocations/{}.json", n + 1);
            files.push(file(&path, record(id, state)));
        }
        let j = judged(&files);
        assert_eq!(j.unnamed, ["runtime/accounting/invocations/1.json"]);
        assert_eq!(
            j.foreign,
            [
                "runtime/accounting/invocations/2.json",
                "runtime/accounting/invocations/3.json"
            ],
            "a program's start record, and an agent's of another state"
        );
        assert_eq!(j.mismatched, ["runtime/accounting/invocations/4.json"]);
        assert_eq!(j.contested().len(), 4, "the unstarted record is not judged");
    }
}
