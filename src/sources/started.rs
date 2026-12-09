//! What an agent invocation's start record says of how rhei started it: the
//! argument list it handed the OS, the directory it started in, and the
//! configuration it resolved. rhei writes one start record per invocation,
//! before the agent spawns, under the root's `runtime/evidence/runs/` or, for a
//! Panta member, its project's. §FS-sources.5 item 3 §FS-workspace.1
//! §DF-transcript-chosen-by-its-start-record

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::panta;
use super::rhei::{id_of, sorted_dir};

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

    /// The value the argument list sets `name` to, as the `NAME=value`
    /// assignment an `env` wrapper takes before the command.
    pub fn env(&self, name: &str) -> Option<&str> {
        let at = format!("{name}=");
        let set = self.argv.iter().find_map(|a| a.strip_prefix(&at));
        set.filter(|v| !v.is_empty())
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
    }
}
