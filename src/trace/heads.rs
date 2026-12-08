//! The heads pull requests name: a pull request's `head_oid` is a head of
//! every work it is `part-of`, whether or not a capture holds it, so a
//! shipped head nothing bound is graded. §FS-trace.9 item 6
//! §DF-pr-head-is-a-head

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::node_kind;
use crate::git::revision::is_full_oid;

/// Each pull request head of the answer's relations, as a revision
/// selector, with the works its pull requests are `part-of`.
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
        let head = attributes.get(pr).and_then(|a| a.get("head_oid"));
        if let Some(sel) = head.and_then(Value::as_str).and_then(revision) {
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
    fn a_pull_requests_head_is_a_head_of_each_of_its_works() {
        let (w1, w2) = (
            format!("histor:v1:{}", "1".repeat(32)),
            format!("histor:v1:{}", "2".repeat(32)),
        );
        let pr = "pr:forge.example/acme/app#3";
        let rels = vec![
            json!({"from": pr, "type": "part-of", "to": w1}),
            json!({"from": pr, "type": "part-of", "to": w2}),
            json!({"from": "pr:forge.example/acme/app#4", "type": "part-of", "to": w1}),
            json!({"from": pr, "type": "lands", "to": w1}),
        ];
        let mut attrs = BTreeMap::new();
        let head = |o: &str| json!({"head_oid": o}).as_object().cloned().unwrap();
        attrs.insert(pr.to_string(), head(&"a".repeat(40)));
        attrs.insert("pr:forge.example/acme/app#4".into(), head("short"));
        let got = of_prs(&rels, &attrs);
        let want = BTreeSet::from([w1, w2]);
        assert_eq!(
            got,
            BTreeMap::from([(format!("git:sha1:{}", "a".repeat(40)), want)])
        );
        assert_eq!(
            revision(&"b".repeat(64)),
            Some(format!("git:sha256:{}", "b".repeat(64)))
        );
    }
}
