//! The heads pull requests name: a pull request's `head_oid`, as its newest
//! observation names it, is a head of every work it is `part-of`, whether or
//! not a capture holds it and whatever a supersession says, so a shipped head
//! nothing bound is graded. §FS-trace.9 item 6 §DF-pr-head-is-a-head

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::node_kind;
use crate::git::revision::is_full_oid;

/// Each pull request head of the answer's relations, as a revision selector,
/// with the works its pull requests are `part-of`. A pull request whose
/// newest observation is `closed`, closed without merging, ships nothing and
/// names no head. §FS-trace.9 item 6 §DF-pr-head-is-a-head
pub fn of_prs(
    relations: &[Value],
    attributes: &BTreeMap<String, Map<String, Value>>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in relations {
        let s = |k: &str| r[k].as_str().unwrap_or_default();
        let (pr, work) = (s("from"), s("to"));
        if s("type") != "part-of" || node_kind(pr) != Some("pr") || node_kind(work) != Some("work")
        {
            continue;
        }
        let Some(a) = attributes.get(pr) else {
            continue;
        };
        if a.get("state").and_then(Value::as_str) == Some("closed") {
            continue;
        }
        if let Some(sel) = a.get("head_oid").and_then(Value::as_str).and_then(revision) {
            out.entry(sel).or_default().insert(work.to_owned());
        }
    }
    out
}

/// A full oid as a revision selector: 40 hex digits are SHA-1's, 64
/// SHA-256's.
fn revision(oid: &str) -> Option<String> {
    let format = if oid.len() == 64 { "sha256" } else { "sha1" };
    is_full_oid(oid).then(|| format!("git:{format}:{oid}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_unclosed_pull_requests_head_is_a_head_of_each_of_its_works() {
        let (w1, w2) = (
            format!("histor:v1:{}", "1".repeat(32)),
            format!("histor:v1:{}", "2".repeat(32)),
        );
        let (pr, short, closed) = (
            "pr:forge.example/acme/app#3",
            "pr:forge.example/acme/app#4",
            "pr:forge.example/acme/app#5",
        );
        let rels = vec![
            json!({"from": pr, "type": "part-of", "to": w1}),
            json!({"from": pr, "type": "part-of", "to": w2}),
            json!({"from": short, "type": "part-of", "to": w1}),
            json!({"from": closed, "type": "part-of", "to": w1}),
            json!({"from": pr, "type": "lands", "to": w1}),
        ];
        let node = |o: &str, state: &str| {
            let v = json!({"head_oid": o, "state": state});
            v.as_object().cloned().unwrap()
        };
        let attrs = BTreeMap::from([
            (pr.to_string(), node(&"a".repeat(40), "merged")),
            (short.to_string(), node("short", "open")),
            (closed.to_string(), node(&"c".repeat(40), "closed")),
        ]);
        let a = format!("git:sha1:{}", "a".repeat(40));
        let want = BTreeMap::from([(a, BTreeSet::from([w1, w2]))]);
        assert_eq!(of_prs(&rels, &attrs), want);
        assert_eq!(
            revision(&"b".repeat(64)),
            Some(format!("git:sha256:{}", "b".repeat(64)))
        );
    }
}
