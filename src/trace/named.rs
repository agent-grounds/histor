//! The sessions a held invocation record names, graded whether or not a
//! capture holds them: a session the accounting names that no reached capture
//! holds or reports is an `accounting-transcripts` gap of its own, so the
//! answer never depends on which keeps ran. §FS-trace.9 item 6
//! §DF-named-session-is-graded

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

/// The source a session's transcript is graded by. §FS-sources.3
const SOURCE: &str = "accounting-transcripts";

/// Why a named session no reached capture holds or reports is a gap.
pub const UNKEPT: &str = "no retained capture holds its transcript";

/// One `gap` row for each session an invocation model row of `models` names
/// in its `transcripts` that no `accounting-transcripts` row of `coverage`
/// grades, with the first naming row's evidence and the profile of that
/// row's record. §FS-trace.9 item 6 §DF-named-session-is-graded
pub fn unkept(models: &[Value], coverage: &[Value]) -> Vec<Value> {
    let graded: BTreeSet<&str> = coverage
        .iter()
        .filter(|r| r["source"] == SOURCE)
        .filter_map(|r| r["subject"].as_str())
        .collect();
    let profile = |ev: &Value| {
        let same = |r: &&Value| r["evidence"]["record"] == ev["record"] && r["profile"].is_string();
        let row = coverage.iter().find(same);
        row.map_or(Value::Null, |r| r["profile"].clone())
    };
    let mut out: BTreeMap<&str, Value> = BTreeMap::new();
    for row in models.iter().filter(|r| r["source_unit"] == "invocation") {
        let sessions = row["transcripts"].as_array().into_iter().flatten();
        for s in sessions.filter_map(Value::as_str) {
            if graded.contains(s) || out.contains_key(s) {
                continue;
            }
            let ev = row["evidence"].clone();
            out.insert(
                s,
                json!({"subject": s, "profile": profile(&ev), "source": SOURCE,
                       "state": "gap", "reason": UNKEPT, "evidence": ev}),
            );
        }
    }
    out.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_session_no_row_grades_is_added_once() {
        let ev = json!({"record": "record:r", "object": null, "locator": "i.json"});
        let models = vec![
            json!({"source_unit": "invocation", "transcripts": ["s:a", "s:b"], "evidence": ev}),
            json!({"source_unit": "invocation", "transcripts": ["s:b"], "evidence": ev}),
            json!({"source_unit": "transcript", "transcripts": ["s:c"], "evidence": ev}),
        ];
        let coverage = vec![
            json!({"subject": "s:a", "source": SOURCE, "state": "gap", "evidence": ev}),
            json!({"subject": "r", "source": "accounting", "profile": "p", "evidence": ev}),
        ];
        let rows = unkept(&models, &coverage);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0]["subject"], "s:b");
        assert_eq!(rows[0]["reason"], UNKEPT);
        assert_eq!(rows[0]["profile"], "p");
    }
}
