//! A root's agent spawn records reconciled against its invocation records,
//! per attempt: an attempt rhei spawned that no invocation record answers is
//! a named `accounting` gap on the root's row, and a visit with an attempt
//! killed together with its run is a node of its own with an `accounting`
//! gap, so no later capture closes it. §FS-sources.1 §FS-sources.5 item 3
//! §DF-uncovered-agent-task-is-a-gap

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::capture::{coverage, evidence, relation, File, Part};
use super::panta;
use super::rhei::{id_of, is_invocation, Root};
use crate::model::ids::{hex, ObjectId};
use crate::model::trees::Mode;

const SPAWNS: &[u8] = b"runtime/spawns/";

/// The reason of a killed visit's `accounting` gap.
pub const KILLED: &str = "killed together with its run";

/// The `(moves, attempt)` an invocation id names by its
/// `::move-<moves>::attempt-<attempt>` suffix, as rhei numbers an attempt.
fn attempt_of(id: &str) -> Option<(u64, u64)> {
    let (rest, attempt) = id.rsplit_once("::attempt-")?;
    let (_, moves) = rest.rsplit_once("::move-")?;
    Some((moves.parse().ok()?, attempt.parse().ok()?))
}

/// What reconciling reads of one record: its task, its state, and the
/// attempt it names.
struct Step<'a> {
    task: &'a str,
    state: Option<&'a str>,
    attempt: Option<(u64, u64)>,
}

impl Step<'_> {
    /// Whether invocation `self` answers spawn `s`: the same task, and the
    /// same attempt and state wherever both name one; with no attempt on
    /// either side, the task alone.
    fn answers(&self, s: &Step<'_>) -> bool {
        let state = match (self.state, s.state) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };
        self.task == s.task
            && match (self.attempt, s.attempt) {
                (Some(a), Some(b)) => a == b && state,
                _ => true,
            }
    }
}

fn json(f: &File) -> Option<Value> {
    let v: Value = serde_json::from_slice(&f.body.read().ok()?).ok()?;
    v.is_object().then_some(v)
}

/// The held agent spawn records, a member's own and its project's, each
/// with its task. §FS-workspace.1
fn agent_spawns(files: &[File]) -> impl Iterator<Item = (&File, Value)> {
    files
        .iter()
        .filter(|f| {
            panta::split(&f.path)
                .1
                .strip_prefix(SPAWNS)
                .is_some_and(|n| n.ends_with(b".json") && !n.contains(&b'/'))
        })
        .filter_map(|f| Some((f, json(f)?)))
        .filter(|(_, v)| v["kind"] == "agent" && id_of(&v["task"]).is_some())
}

/// Whether an attempt of the spawn record's visit was killed together with
/// its run: such an attempt writes no invocation record.
fn killed(v: &Value) -> bool {
    v["ending"] == "killed" || v["killed"].as_u64().is_some_and(|k| k > 0)
}

/// The tree paths of a root's held agent spawn records whose visit had no
/// kill and that no invocation record answers, sorted, with the count of
/// agent spawn records. §FS-sources.1 §FS-sources.5 item 3 §FS-workspace.1
/// §DF-uncovered-agent-task-is-a-gap
pub fn unanswered(files: &[File]) -> (Vec<String>, usize) {
    let records: Vec<Value> = files
        .iter()
        .filter(|f| is_invocation(&f.path))
        .filter_map(json)
        .collect();
    let invoked: Vec<Step<'_>> = records
        .iter()
        .filter_map(|v| {
            Some(Step {
                task: id_of(&v["task_id"])?,
                state: id_of(&v["state"]),
                attempt: id_of(&v["invocation_id"]).and_then(attempt_of),
            })
        })
        .collect();
    let mut agents = 0;
    let mut out = Vec::new();
    for (f, v) in agent_spawns(files) {
        agents += 1;
        let spawn = Step {
            task: id_of(&v["task"]).unwrap_or_default(),
            state: id_of(&v["state"]),
            attempt: v["moves"].as_u64().zip(v["attempt"].as_u64()),
        };
        if !killed(&v) && !invoked.iter().any(|i| i.answers(&spawn)) {
            out.push(String::from_utf8_lossy(&f.path).into_owned());
        }
    }
    out.sort();
    (out, agents)
}

/// The reasons of a root whose spawn records cannot all be read: its own
/// `runtime/spawns` held as a symbolic link, and a project's omitted as
/// `unlisted`. §FS-sources.5 item 3 §DF-uncovered-agent-task-is-a-gap
pub fn unlisted(files: &[File], omitted: &[(Vec<u8>, String)]) -> Vec<String> {
    let own = b"runtime/spawns".as_slice();
    let link = files
        .iter()
        .filter(|f| f.path == own && f.mode == Mode::Symlink);
    let project = omitted.iter().filter(|(_, r)| r == panta::UNLISTED);
    link.map(|f| &f.path)
        .chain(project.map(|(p, _)| p))
        .map(|d| {
            let d = String::from_utf8_lossy(d);
            format!("{d} is not a directory histor can list")
        })
        .collect()
}

/// Records in `p`, the part of `root`, each held agent spawn record whose
/// visit had a kill: a node `part-of` the root, the record its evidence,
/// with an `accounting` gap whose subject it is. A capture never gives that
/// subject another row, so the gap outlives the record.
/// §FS-sources.5 item 3 §DF-uncovered-agent-task-is-a-gap
pub fn add(p: &mut Part, root: &Root) {
    let mut found = Vec::new();
    for (f, v) in agent_spawns(&p.files).filter(|(_, v)| killed(v)) {
        let path = String::from_utf8_lossy(&f.path).into_owned();
        let name = path.rsplit('/').next().unwrap_or(&path);
        let selector = root.spawn_selector(name.strip_suffix(".json").unwrap_or(name));
        let object = f.body.read().ok().map(|b| hex(&Sha256::digest(b)));
        let object = object.and_then(|h| ObjectId::from_hex(&h));
        let attributes = json!({
            "task": id_of(&v["task"]), "state": id_of(&v["state"]),
            "moves": v["moves"].as_u64(), "attempt": v["attempt"].as_u64(),
            "killed": v["killed"].as_u64().unwrap_or(0).max(1),
            "ending": v["ending"].as_str(),
        });
        found.push((selector, evidence(object.as_ref(), Some(&path)), attributes));
    }
    for (selector, ev, attributes) in found {
        let r = relation(&selector, "part-of", &p.target, "recorded", ev);
        p.relations.push(r);
        p.coverage
            .push(coverage(&selector, "accounting", "gap", KILLED));
        p.nodes.insert(selector, attributes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::capture::{Body, Hold};
    use std::path::PathBuf;

    fn file(path: &str, mode: Mode, v: Value) -> File {
        let body = Body::Bytes(v.to_string().into_bytes());
        let (path, kind) = (path.as_bytes().to_vec(), "file");
        File {
            path,
            kind,
            mode,
            body,
        }
    }

    #[test]
    fn only_a_visit_with_a_kill_is_a_spawn_node_with_a_gap() {
        let root = Root {
            origin: "local".into(),
            origin_id: "o".into(),
            id: "r".repeat(32),
            path: PathBuf::from("/nonexistent"),
            locator: "*".into(),
        };
        let spawn = |ending: &str, killed: u64| {
            json!({"task": "m.t", "state": "review", "moves": 3, "attempt": 2,
                   "kind": "agent", "ending": ending, "killed": killed})
        };
        let mut p = Part::new(root.selector(), Hold::Held);
        p.files = vec![
            file(
                "runtime/spawns/task-m.t-review.json",
                Mode::File,
                spawn("exited", 0),
            ),
            file(
                ".panta/runtime/spawns/task-m.t-review-2.json",
                Mode::File,
                spawn("exited", 1),
            ),
            file(
                "runtime/spawns/task-m.t-fix.json",
                Mode::File,
                spawn("killed", 0),
            ),
        ];
        p.files[2].body = Body::Bytes(b"{\"kind\": \"program\", \"ending\": \"killed\"}".to_vec());
        add(&mut p, &root);
        let sel = root.spawn_selector("task-m.t-review-2");
        assert_eq!(p.nodes.keys().collect::<Vec<_>>(), [&sel]);
        assert_eq!(
            (
                p.nodes[&sel]["killed"].as_u64(),
                p.nodes[&sel]["attempt"].as_u64()
            ),
            (Some(1), Some(2))
        );
        assert_eq!(p.relations.len(), 1);
        assert_eq!(p.relations[0]["to"], root.selector());
        assert_eq!(p.coverage.len(), 1);
        let row = &p.coverage[0];
        assert_eq!(
            (&row["subject"], &row["source"], &row["reason"]),
            (&json!(sel), &json!("accounting"), &json!(KILLED))
        );
        assert_eq!(
            unanswered(&p.files),
            (vec!["runtime/spawns/task-m.t-review.json".into()], 2)
        );
    }

    #[test]
    fn a_spawn_directory_histor_cannot_list_is_named() {
        let link = file("runtime/spawns", Mode::Symlink, Value::Null);
        let omitted = vec![(
            b".panta/runtime/spawns".to_vec(),
            panta::UNLISTED.to_string(),
        )];
        let want = ["runtime/spawns", ".panta/runtime/spawns"]
            .map(|d| format!("{d} is not a directory histor can list"));
        assert_eq!(unlisted(&[link], &omitted), want);
        assert!(unlisted(&[], &[(b"x".to_vec(), "reserved".into())]).is_empty());
    }

    #[test]
    fn an_attempt_is_named_by_its_move_and_attempt() {
        let id = "m.ticket::supervising::cdx::visit-10::run-9463cc::move-9::attempt-2";
        assert_eq!(attempt_of(id), Some((9, 2)));
        assert_eq!(attempt_of("t::s::v::attempt-1"), None);
        assert_eq!(attempt_of("t::move-x::attempt-1"), None);
    }

    #[test]
    fn a_spawn_is_answered_per_attempt_or_by_task_when_either_names_none() {
        let step = |task, state, attempt| Step {
            task,
            state,
            attempt,
        };
        let spawn = step("t", Some("review"), Some((3, 1)));
        assert!(step("t", Some("review"), Some((3, 1))).answers(&spawn));
        assert!(!step("t", Some("review"), Some((2, 1))).answers(&spawn));
        assert!(!step("t", Some("fix"), Some((3, 1))).answers(&spawn));
        assert!(!step("u", Some("review"), Some((3, 1))).answers(&spawn));
        assert!(step("t", None, None).answers(&spawn));
        assert!(step("t", Some("fix"), Some((3, 1))).answers(&step("t", None, None)));
    }
}
