//! The parts of a work: what an answer's relations say it is made of, the
//! rows that grade it on its own. §FS-trace.9 item 6
//! §DF-each-work-is-graded-on-its-own

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::node_kind;

/// The work and every entity `part-of` it, directly or through a chain of
/// `part-of` relations that passes through no other work: its roots, their
/// runs and sessions, its commits, and its pull requests with their commits.
pub fn of(relations: &[Value], work: &str) -> BTreeSet<String> {
    let mut own = BTreeSet::from([work.to_string()]);
    loop {
        let add: Vec<String> = relations
            .iter()
            .filter(|r| r["type"] == "part-of")
            .filter_map(|r| Some((r["from"].as_str()?, r["to"].as_str()?)))
            .filter(|(from, to)| {
                own.contains(*to) && !own.contains(*from) && node_kind(from) != Some("work")
            })
            .map(|(from, _)| from.to_string())
            .collect();
        if add.is_empty() {
            return own;
        }
        own.extend(add);
    }
}

/// Each work's own subjects, for the works `graded` keeps: its parts and the
/// heads of the pull requests that are `part-of` it, as `pr_heads` maps a
/// head to those works. A subject one of them owns is graded under its
/// owners' policies alone. §FS-trace.9 item 6 §DF-each-work-is-graded-on-its-own
pub fn owners<'a>(
    relations: &[Value],
    pr_heads: &BTreeMap<String, BTreeSet<String>>,
    graded: impl Iterator<Item = &'a String>,
) -> BTreeMap<String, BTreeSet<String>> {
    graded
        .map(|work| {
            let mut own = of(relations, work);
            let heads = pr_heads.iter().filter(|(_, ws)| ws.contains(work));
            own.extend(heads.map(|(h, _)| h.clone()));
            (work.clone(), own)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_chain_of_parts_stops_at_another_work() {
        let (w1, w2) = ("histor:v1:1", "histor:v1:2");
        let (root, run, pr, c) = ("rhei:o/r", "rhei:o/r/run/x", "pr:f/a/b#1", "git:sha1:c");
        let rels = vec![
            json!({"from": root, "type": "part-of", "to": w1}),
            json!({"from": run, "type": "part-of", "to": root}),
            json!({"from": pr, "type": "part-of", "to": w1}),
            json!({"from": c, "type": "part-of", "to": pr}),
            json!({"from": c, "type": "part-of", "to": w2}),
            json!({"from": w2, "type": "part-of", "to": pr}),
            json!({"from": "git:sha1:d", "type": "lands", "to": pr}),
        ];
        let want: BTreeSet<String> = [w1, root, run, pr, c].map(String::from).into();
        assert_eq!(of(&rels, w1), want);
        assert_eq!(of(&rels, w2), [w2, c].map(String::from).into());
    }
}
