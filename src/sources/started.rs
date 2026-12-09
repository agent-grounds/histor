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
use super::rhei::{id_of, is_invocation, sorted_dir};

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

/// The start record of the invocation the record `invocation`, relative to
/// `root`, names by its `invocation_id`, read from disk: the first
/// `*.start.json` of `root`'s runs whose `invocation_id` is that one.
pub fn of(root: &Path, invocation: &str) -> Option<Start> {
    let record: Value = serde_json::from_slice(&fs::read(root.join(invocation)).ok()?).ok()?;
    let id = id_of(&record["invocation_id"])?;
    for dir in runs(root) {
        for run in sorted_dir(&dir) {
            for e in sorted_dir(&run.path()) {
                let name = e.file_name();
                if !name.to_string_lossy().ends_with(".start.json") {
                    continue;
                }
                let Ok(bytes) = fs::read(e.path()) else {
                    continue;
                };
                let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
                    continue;
                };
                if id_of(&v["invocation_id"]) == Some(id) {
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

/// The paths of a root's held invocation records whose `model` is not the
/// model their start record handed the agent, sorted: rhei writes both once,
/// from the same resolution, so a record that disagrees with its start record
/// was rewritten. A record with no held start record, or whose start record
/// is not an agent's or says no model, is not judged here. §FS-sources.5 item 3
/// §DF-model-matches-its-start-record
pub fn mismatched(files: &[File]) -> Vec<String> {
    let by_path: BTreeMap<&[u8], &File> = files.iter().map(|f| (&f.path[..], f)).collect();
    let mut starts: BTreeMap<String, String> = BTreeMap::new();
    for f in files {
        // A member's start records name objects at their own prefix. §FS-workspace.1
        let (at, p) = panta::split(&f.path);
        if !(p.starts_with(b"runtime/evidence/runs/") && p.ends_with(b".start.json")) {
            continue;
        }
        let Some(v) = f
            .body
            .read()
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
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
        // Only an agent's start record hands a model.
        let agent = v.get("kind").is_none_or(|k| k == "agent");
        if let (true, Some(id), Some(model)) =
            (agent, id_of(&v["invocation_id"]), handed(&v, object))
        {
            starts.entry(id.to_string()).or_insert(model);
        }
    }
    let mut out: Vec<String> = files
        .iter()
        .filter(|f| is_invocation(&f.path))
        .filter(|f| {
            let v = f
                .body
                .read()
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            let Some(v) = v else {
                return false;
            };
            let start = id_of(&v["invocation_id"]).and_then(|id| starts.get(id));
            start.is_some_and(|m| v["model"].as_str() != Some(m))
        })
        .map(|f| String::from_utf8_lossy(&f.path).into_owned())
        .collect();
    out.sort();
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
                json!({"invocation_id": "a",
                "config": {"sha256": sha, "stored": "original"}, "argv": ["x"]}),
            ),
            file(
                "runtime/evidence/runs/r/b.start.json",
                json!({"invocation_id": "b",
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
            mismatched(&files),
            ["runtime/accounting/invocations/2.json"]
        );
    }
}
