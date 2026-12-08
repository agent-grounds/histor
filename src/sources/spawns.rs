//! A root's agent spawn records reconciled against its invocation records,
//! per attempt: an attempt rhei spawned that no invocation record answers,
//! one killed together with its run among them, is a named `accounting` gap.
//! §FS-sources.1 §FS-sources.5 item 3 §DF-uncovered-agent-task-is-a-gap

use serde_json::Value;

use super::capture::File;
use super::panta;
use super::rhei::{id_of, is_invocation};

const SPAWNS: &[u8] = b"runtime/spawns/";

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

/// The tree paths of a root's held agent spawn records that no invocation
/// record answers, sorted, with the count of agent spawn records. A spawn
/// whose attempt, or an earlier one of its visit, was killed together with
/// its run is never answered: such an attempt writes no invocation record.
/// A member's spawn records are its own and its project's. §FS-sources.1
/// §FS-sources.5 item 3 §FS-workspace.1 §DF-uncovered-agent-task-is-a-gap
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
    for f in files.iter().filter(|f| {
        panta::split(&f.path)
            .1
            .strip_prefix(SPAWNS)
            .is_some_and(|n| n.ends_with(b".json") && !n.contains(&b'/'))
    }) {
        let Some(v) = json(f).filter(|v| v["kind"] == "agent") else {
            continue;
        };
        let Some(task) = id_of(&v["task"]) else {
            continue;
        };
        agents += 1;
        let attempt = v["moves"].as_u64().zip(v["attempt"].as_u64());
        let spawn = Step {
            task,
            state: id_of(&v["state"]),
            attempt,
        };
        let killed = v["ending"] == "killed" || v["killed"].as_u64().is_some_and(|k| k > 0);
        if killed || !invoked.iter().any(|i| i.answers(&spawn)) {
            out.push(String::from_utf8_lossy(&f.path).into_owned());
        }
    }
    out.sort();
    (out, agents)
}

#[cfg(test)]
mod tests {
    use super::*;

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
