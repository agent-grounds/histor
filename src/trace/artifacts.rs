//! The artifact rows of a trace answer: every path a reached record names
//! under the walk, held or not. §FS-trace.5 §DF-artifact-paths

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::{names_entity, top_level, Body, Loaded, Walk};
use crate::git::bundle_header;
use crate::model::trees::{base64_decode, path_field};
use crate::sources::capture::top;
use crate::store::canonical;

/// Artifact rows keyed by (path, kind, object, state), first seen kept.
#[derive(Default)]
pub struct Artifacts(BTreeMap<(String, String, String, String), Value>);

impl Artifacts {
    /// Adds one reached record's rows: its tree entries under the walk with
    /// their objects' states, then the paths its capture names without
    /// holding them, each with its reason as the state. §FS-trace.5
    pub fn add(&mut self, w: &Walk<'_>, l: &Loaded<'_>) {
        for e in w.entries(l) {
            let Some(o) = &e.object else { continue };
            let state = w.state(o);
            let deps: Vec<String> = if e.kind == "bundle" && state == "present" {
                w.store
                    .and_then(|s| s.object(o).ok())
                    .and_then(|b| bundle_header::parse(&b))
                    .map(|h| h.dependencies())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let row = json!({"object": o.to_string(), "kind": e.kind,
                             "bytes": canonical::decimal(e.bytes), "state": state,
                             "dependencies": deps});
            self.put(&e.path, row);
        }
        for (path, reason) in unheld(l) {
            let named = match top_level(&path) {
                Some(t) if names_entity(&t) => w.component.contains(&t),
                _ => true,
            };
            if named {
                let row = json!({"object": null, "kind": null, "bytes": null,
                                 "state": reason, "dependencies": []});
                self.put(&path, row);
            }
        }
    }

    fn put(&mut self, path: &[u8], mut row: Value) {
        let (key, value) = path_field(path);
        let at = |k: &str| row[k].as_str().unwrap_or_default().to_string();
        let id = (
            format!("{key}:{value}"),
            at("kind"),
            at("object"),
            at("state"),
        );
        if let Some(m) = row.as_object_mut() {
            m.insert(key.into(), json!(value));
        }
        self.0.entry(id).or_insert(row);
    }

    pub fn rows(self) -> Vec<Value> {
        self.0.into_values().collect()
    }
}

/// A record's paths named but not held, as tree paths: its omissions with
/// their reasons, and what its workspace items deleted from their `head`,
/// under each item's top-level directory. §FS-objects.3 §FS-workspace.2 item 1
fn unheld(l: &Loaded<'_>) -> Vec<(Vec<u8>, String)> {
    let Body::Ok(b) = &l.body else {
        return Vec::new();
    };
    let decode = |r: &Value| match (r["path"].as_str(), r["path_b64"].as_str()) {
        (Some(p), _) => Some(p.as_bytes().to_vec()),
        (None, Some(s)) => base64_decode(s),
        _ => None,
    };
    let rows = b.get("omitted").and_then(Value::as_array);
    let mut out: Vec<(Vec<u8>, String)> = rows
        .into_iter()
        .flatten()
        .filter_map(|r| Some((decode(r)?, r["reason"].as_str()?.to_string())))
        .collect();
    for item in l.details("items") {
        let Some(target) = item["target"].as_str() else {
            continue;
        };
        for d in item["deleted"].as_array().into_iter().flatten() {
            if let Some(p) = decode(d) {
                let mut path = format!("{}/", top(target)).into_bytes();
                path.extend(p);
                out.push((path, "deleted".to_string()));
            }
        }
    }
    out
}
