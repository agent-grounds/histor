//! An agent invocation that names no session: a record of a session-bearing
//! harness without `cli_session.id`, as an attempt killed or timed out before
//! its harness reported one leaves, is a node of its own with an
//! `accounting-transcripts` gap, so the session it ran is never silently
//! absent. §FS-sources.3 §DF-unnamed-session-is-a-gap

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::capture::{coverage, evidence, relation, Part};
use super::rhei::{harness, id_of, is_invocation, Root};
use crate::model::ids::{hex, ObjectId};

/// The harnesses whose every invocation runs a session with a transcript.
pub const SESSION_BEARING: [&str; 3] = ["claude-code", "codex", "pi"];

/// The reason of an unnamed invocation's `accounting-transcripts` gap.
pub const NO_SESSION_ID: &str = "no session id";

/// One held invocation record that names no session.
struct Unnamed {
    selector: String,
    run: Option<String>,
    evidence: Value,
    attributes: Value,
}

/// The held invocation records of `p` that name no session although their
/// harness is session-bearing, in path order. §FS-sources.3
fn unnamed(p: &Part, root: &Root) -> Vec<Unnamed> {
    let mut out = Vec::new();
    for f in p.files.iter().filter(|f| is_invocation(&f.path)) {
        let Ok(bytes) = f.body.read() else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let Some(h) = harness(&v).filter(|h| SESSION_BEARING.contains(h)) else {
            continue;
        };
        if id_of(&v["cli_session"]["id"]).is_some() {
            continue;
        }
        let path = String::from_utf8_lossy(&f.path).into_owned();
        let name = path.rsplit('/').next().unwrap_or(&path);
        let record = name.strip_suffix(".json").unwrap_or(name);
        let object = ObjectId::from_hex(&hex(&Sha256::digest(&bytes)));
        out.push(Unnamed {
            selector: root.invocation_selector(record),
            run: id_of(&v["run_id"]).map(String::from),
            evidence: evidence(object.as_ref(), Some(&path)),
            attributes: json!({
                "invocation_id": id_of(&v["invocation_id"]),
                "task_id": id_of(&v["task_id"]),
                "state": id_of(&v["state"]),
                "harness": h,
            }),
        });
    }
    out
}

/// Records in `p`, the part of `root`, each invocation that names no session:
/// a node `part-of` the root and the run its record names, with an
/// `accounting-transcripts` gap whose subject it is. §FS-sources.3
/// §DF-unnamed-session-is-a-gap
pub fn add(p: &mut Part, root: &Root) {
    for u in unnamed(p, root) {
        let mut to = vec![p.target.clone()];
        to.extend(u.run.as_deref().map(|r| root.run_selector(r)));
        for t in to {
            let r = relation(&u.selector, "part-of", &t, "recorded", u.evidence.clone());
            p.relations.push(r);
        }
        let gap = coverage(&u.selector, "accounting-transcripts", "gap", NO_SESSION_ID);
        p.coverage.push(gap);
        p.nodes.insert(u.selector, u.attributes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::trees::Mode;
    use crate::sources::capture::{Body, File, Hold};
    use std::path::PathBuf;

    fn file(name: &str, v: Value) -> File {
        File {
            path: format!("runtime/accounting/invocations/{name}.json").into_bytes(),
            kind: "file",
            mode: Mode::File,
            body: Body::Bytes(v.to_string().into_bytes()),
        }
    }

    #[test]
    fn only_a_session_bearing_invocation_without_a_session_id_is_unnamed() {
        let root = Root {
            origin: "local".into(),
            origin_id: "o".into(),
            id: "r".repeat(32),
            path: PathBuf::from("/nonexistent"),
            locator: "*".into(),
        };
        let mut p = Part::new(root.selector(), Hold::Held);
        let named = json!({"agent_family": "codex", "cli_session": {"id": "s"}});
        let killed = json!({"agent_family": null, "agent": "claude-code", "run_id": "r1",
                            "invocation_id": "t::s::v::attempt-1", "cli_session": {"id": ""}});
        let program = json!({"agent": "make", "run_id": "r1"});
        p.files = vec![file("a", named), file("b", killed), file("c", program)];
        add(&mut p, &root);
        let sel = root.invocation_selector("b");
        assert_eq!(p.nodes.keys().collect::<Vec<_>>(), [&sel]);
        assert_eq!(p.nodes[&sel]["harness"], "claude-code");
        assert_eq!(p.nodes[&sel]["invocation_id"], "t::s::v::attempt-1");
        let to: Vec<&str> = p
            .relations
            .iter()
            .map(|r| r["to"].as_str().unwrap())
            .collect();
        assert_eq!(to, [root.selector(), root.run_selector("r1")]);
        assert_eq!(p.coverage.len(), 1);
        assert_eq!(p.coverage[0]["subject"], sel.as_str());
        assert_eq!(p.coverage[0]["reason"], NO_SESSION_ID);
    }
}
