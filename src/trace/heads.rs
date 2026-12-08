//! The heads pull requests name: a pull request's `head_oid` is a head of
//! every work it is `part-of`, whether or not a capture holds it, so a
//! shipped head nothing bound is graded. §FS-trace.9 item 6
//! §DF-pr-head-is-a-head

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::node_kind;
use crate::git::revision::is_full_oid;

/// A pull request head: the works its pull requests are `part-of`, and the
/// index in the walk of the newest record that names it as a head.
#[derive(Debug, PartialEq, Eq)]
pub struct PrHead {
    pub works: BTreeSet<String>,
    pub seen: usize,
}

/// Each pull request head of the answer's relations, as a revision
/// selector; `seen` is each pull request's newest record naming its head.
pub fn of_prs(
    relations: &[Value],
    attributes: &BTreeMap<String, Map<String, Value>>,
    seen: &BTreeMap<String, usize>,
) -> BTreeMap<String, PrHead> {
    let mut out: BTreeMap<String, PrHead> = BTreeMap::new();
    for r in relations {
        let s = |k: &str| r[k].as_str().unwrap_or_default();
        let (pr, work) = (s("from"), s("to"));
        if s("type") != "part-of" || node_kind(pr) != Some("pr") || node_kind(work) != Some("work")
        {
            continue;
        }
        let head = attributes.get(pr).and_then(|a| a.get("head_oid"));
        if let Some(sel) = head.and_then(Value::as_str).and_then(revision) {
            // One whose observation is unknown is never retired.
            let at = seen.get(pr).copied().unwrap_or(usize::MAX);
            let slot = out.entry(sel).or_insert(PrHead {
                works: BTreeSet::new(),
                seen: at,
            });
            slot.works.insert(work.to_owned());
            slot.seen = slot.seen.max(at);
        }
    }
    out
}

/// The pull request heads to grade beyond `heads`: each one not retired by a
/// supersession recorded after the newest observation naming it, so one the
/// forge names again after a keep declared it rewritten is graded.
/// §FS-trace.9 item 6 §DF-pr-head-is-a-head
pub fn unbound(
    prs: &BTreeMap<String, PrHead>,
    heads: &[String],
    superseded_at: &BTreeMap<String, usize>,
) -> Vec<String> {
    let retired = |h: &str, seen: usize| superseded_at.get(h).is_some_and(|&at| at > seen);
    prs.iter()
        .filter(|(h, ph)| !retired(h, ph.seen) && !heads.contains(h))
        .map(|(h, _)| h.clone())
        .collect()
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
        let seen = BTreeMap::from([(pr.to_string(), 4)]);
        let got = of_prs(&rels, &attrs, &seen);
        let a = format!("git:sha1:{}", "a".repeat(40));
        let works = BTreeSet::from([w1, w2]);
        let want = BTreeMap::from([(a.clone(), PrHead { works, seen: 4 })]);
        assert_eq!(got, want);
        // Retired only by a supersession newer than the observation.
        for (at, graded) in [(3, true), (4, true), (5, false)] {
            let sup = BTreeMap::from([(a.clone(), at)]);
            assert_eq!(unbound(&got, &[], &sup).is_empty(), !graded, "{at}");
        }
        assert!(unbound(&got, std::slice::from_ref(&a), &BTreeMap::new()).is_empty());
        assert_eq!(
            revision(&"b".repeat(64)),
            Some(format!("git:sha256:{}", "b".repeat(64)))
        );
    }
}
