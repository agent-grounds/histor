//! The models that served each held session, joined to the model rows its
//! invocations established: a row names the model that served it, keeping
//! the requested one, and each further model that served gets a
//! `transcript` row of its own. §FS-sources.8 §DF-served-models

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use super::{Loaded, Walk};

/// One held transcript's served models, with the evidence of its capture.
struct Transcript {
    /// Its path under the session: the transcript itself is the one with no
    /// directory beneath the harness.
    path: String,
    models: Vec<String>,
    evidence: Value,
}

/// A model row's subject, role, harness and model.
type Named = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// A further served model's row before it is added: its subject, role,
/// harness and model with the requested one, and its transcript count,
/// sessions and evidence.
type Further = ((Named, Option<String>), (u64, BTreeSet<String>, Value));

fn named(r: &Value) -> Named {
    let f = |k: &str| r[k].as_str().map(String::from);
    (f("subject"), f("role"), f("harness"), f("model"))
}

/// Each session's served rows, from the newest reached capture of it, and
/// the harness and capture evidence of each whose newest capture held it
/// unrecorded. §DF-unrecorded-session-is-kept-for-its-work
#[derive(Default)]
pub struct Served(
    BTreeMap<String, Vec<Transcript>>,
    BTreeMap<String, (Value, Value)>,
);

impl Served {
    /// Reads a reached record's held session items, a newer capture of a
    /// session replacing an older one's rows. §FS-trace.9 item 3
    pub fn read(&mut self, w: &Walk<'_>, l: &Loaded<'_>) {
        for item in l.details("items") {
            let Some(t) = item["target"].as_str() else {
                continue;
            };
            if !t.starts_with("session:") || item["status"] != "held" || !w.component.contains(t) {
                continue;
            }
            let rows = item["served"].as_array().into_iter().flatten();
            let rows = rows.filter_map(|r| {
                let path = r["transcript"].as_str()?;
                let models = r["models"].as_array()?.iter();
                let at = json!({"record": null, "object": null, "locator": path});
                Some(Transcript {
                    path: path.to_string(),
                    models: models
                        .filter_map(|m| m.as_str().map(String::from))
                        .collect(),
                    evidence: l.fill(Some(&at)),
                })
            });
            self.0.insert(t.to_string(), rows.collect());
            let capture = json!({"record": null, "object": null, "locator": null});
            match item["unrecorded"] == true {
                true => self
                    .1
                    .insert(t.into(), (item["harness"].clone(), l.fill(Some(&capture)))),
                false => self.1.remove(t),
            };
        }
    }

    /// Joins the served models to the invocation rows: a row names the model
    /// it requested when that model served its sessions' own transcripts or
    /// they name none, and otherwise the first that served them, keeping the
    /// requested one; each other model that served a transcript of its
    /// sessions, and that no invocation row of its subject, role and harness
    /// names, adds a `transcript` row for its request with no spend of its
    /// own. §FS-sources.8 items 2 to 4
    /// §FS-coverage.6 §DF-served-models
    pub fn apply(&self, models: &mut Vec<Value>) {
        let invoked: BTreeSet<String> = models
            .iter()
            .filter(|r| r["source_unit"] == "invocation")
            .flat_map(|r| r["transcripts"].as_array().into_iter().flatten())
            .filter_map(|s| s.as_str().map(String::from))
            .collect();
        let mut further: BTreeMap<(Named, Option<String>), _> = BTreeMap::new();
        for row in models.iter_mut() {
            if row["source_unit"] != "invocation" {
                continue;
            }
            let sessions = row["transcripts"].as_array().into_iter().flatten();
            let mut own: BTreeSet<&str> = BTreeSet::new();
            let mut by_model: BTreeMap<&str, (u64, BTreeSet<String>, &Value)> = BTreeMap::new();
            for s in sessions.filter_map(Value::as_str) {
                for t in self.0.get(s).into_iter().flatten() {
                    let is_own = t.path.matches('/').count() == 1;
                    for m in &t.models {
                        if is_own {
                            own.insert(m);
                        }
                        let e = by_model
                            .entry(m)
                            .or_insert((0, BTreeSet::new(), &t.evidence));
                        e.0 += 1;
                        e.1.insert(s.to_string());
                    }
                }
            }
            let requested = row["model"].clone();
            let kept = requested.as_str().is_some_and(|r| own.contains(r));
            if let Some(first) = own.first().filter(|_| !kept) {
                row["model"] = json!(first);
                row["requested"] = requested.clone();
            }
            let asked = requested.as_str().map(String::from);
            for (m, (n, sessions, evidence)) in by_model {
                let (subject, role, harness, _) = named(row);
                let key = ((subject, role, harness, Some(m.to_string())), asked.clone());
                let slot = further
                    .entry(key)
                    .or_insert((0, BTreeSet::new(), evidence.clone()));
                slot.0 += n;
                slot.1.extend(sessions);
            }
        }
        // Only an invocation row naming the model stops one; the rows of
        // different requests stay apart. §FS-sources.8 item 3
        let seen: BTreeSet<Named> = models.iter().map(named).collect();
        for f in further.into_iter().filter(|f| !seen.contains(&f.0 .0)) {
            models.push(row(f));
        }
        // A session no invocation row names. §FS-sources.8 item 5
        for (s, (harness, capture)) in self.1.iter().filter(|(s, _)| !invoked.contains(*s)) {
            models.extend(self.unrecorded(s, harness, capture));
        }
    }

    /// An unrecorded session's rows: one per model its transcripts served,
    /// else one naming none. §FS-sources.8 item 5
    /// §DF-unrecorded-session-is-kept-for-its-work
    fn unrecorded(&self, s: &str, harness: &Value, capture: &Value) -> Vec<Value> {
        let mut by_model: BTreeMap<Option<&str>, (u64, &Value)> = BTreeMap::new();
        for t in self.0.get(s).into_iter().flatten() {
            for m in &t.models {
                by_model.entry(Some(m)).or_insert((0, &t.evidence)).0 += 1;
            }
        }
        if by_model.is_empty() {
            by_model.insert(None, (1, capture));
        }
        let row = |(m, (n, ev)): (Option<&str>, (u64, &Value))| {
            json!({"subject": s, "model": m, "harness": harness, "role": "unrecorded",
                   "invocations": n.to_string(), "source_unit": "transcript",
                   "known_micro_usd": null, "unknown_count": n.to_string(), "prompts": [],
                   "transcripts": [s], "evidence": ev})
        };
        by_model.into_iter().map(row).collect()
    }
}

/// A further served model's `transcript` row: no spend of its own, since its
/// invocations' row counts it, and `requested` only when it differs.
/// §FS-sources.8 items 3 and 4 §FS-coverage.6 item 4
fn row(f: Further) -> Value {
    let (((subject, role, harness, model), requested), (n, sessions, evidence)) = f;
    let mut r = json!({
        "subject": subject, "model": model, "harness": harness, "role": role,
        "invocations": n.to_string(), "source_unit": "transcript",
        "known_micro_usd": null, "unknown_count": "0", "prompts": [],
        "transcripts": sessions, "evidence": evidence,
    });
    if requested != model {
        r["requested"] = json!(requested);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unrecorded_session_answers_until_an_invocation_row_names_it() {
        let ev = json!({"record": "r"});
        let mut s = Served::default();
        for id in ["s:1", "s:2"] {
            s.1.insert(id.into(), (json!("claude-code"), ev.clone()));
        }
        let named = json!({"source_unit": "invocation", "transcripts": ["s:1"],
                           "model": "m", "role": "implement"});
        let mut models = vec![named];
        s.apply(&mut models);
        assert_eq!(models.len(), 2, "{models:?}");
        let r = &models[1];
        assert_eq!(
            (r["subject"].as_str(), r["role"].as_str()),
            (Some("s:2"), Some("unrecorded"))
        );
        assert_eq!(
            (&r["model"], &r["invocations"], &r["evidence"]),
            (&Value::Null, &json!("1"), &ev)
        );
    }
}
