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

/// Each session's served rows, from the newest reached capture of it.
#[derive(Default)]
pub struct Served(BTreeMap<String, Vec<Transcript>>);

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
        }
    }

    /// Joins the served models to the invocation rows: a row names the model
    /// it requested when that model served its sessions' own transcripts or
    /// they name none, and otherwise the first that served them, keeping the
    /// requested one; each other model that served a transcript of its
    /// sessions, and that no row of its subject, role and harness names, adds
    /// a `transcript` row with no spend of its own. §FS-sources.8 items 2 to 4
    /// §FS-coverage.6 §DF-served-models
    pub fn apply(&self, models: &mut Vec<Value>) {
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
        let mut seen: BTreeSet<Named> = models.iter().map(named).collect();
        for f in further {
            if seen.insert(f.0 .0.clone()) {
                models.push(row(f));
            }
        }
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
