//! The text and PR renderings, both read from the one `histor.trace.v1`
//! projection. §FS-trace.4 §FS-trace.7

use serde_json::Value;

use super::{Answer, PROJECTION};
use crate::store::canonical;

fn line(v: &Value) -> String {
    match v {
        Value::String(s) if !s.chars().any(char::is_control) => s.clone(),
        other => canonical::to_line(other).unwrap_or_default(),
    }
}

fn rows<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v[k].as_array().into_iter().flatten()
}

/// Text in the section order selector, status, coverage, provenance,
/// reviews, models, artifacts, candidates, gaps. The selector section prints
/// the resolved full revision; `--models` expands the model rows. Full ids,
/// no ANSI, no wrapping. §FS-trace.4 §FS-output.1
pub fn text(a: &Answer, models: bool) -> Vec<u8> {
    let v = &a.value;
    let q = &v["query"];
    let mut out = String::new();
    let mut put = |k: &str, val: String| {
        out.push_str(k);
        out.push(' ');
        out.push_str(&val);
        out.push('\n');
    };
    put("selector", line(&q["id"]));
    put("kind", line(&q["kind"]));
    for k in ["repository", "revision", "path"] {
        if !q[k].is_null() {
            put(k, line(&q[k]));
        }
    }
    if let (Some(s), Some(e)) = (q["lines"]["start"].as_u64(), q["lines"]["end"].as_u64()) {
        put("lines", format!("{s}-{e}"));
    }
    put("projection", PROJECTION.to_string());
    put("scope", line(&v["scope"]));
    put("head", line(&v["head"]));
    put("erasure_head", line(&v["erasure_head"]));
    put("status", line(&v["status"]));
    for r in rows(v, "coverage") {
        put("coverage", line(r));
    }
    for r in rows(v, "nodes") {
        put("node", line(r));
    }
    for r in rows(v, "relations") {
        put("relation", line(r));
    }
    for r in rows(v, "reviews") {
        put("review", line(r));
    }
    let n = rows(v, "models").count();
    if models {
        for r in rows(v, "models") {
            put("model", line(r));
        }
    } else if n > 0 {
        put("models", format!("{n} rows; --models lists them"));
    }
    for r in rows(v, "artifacts") {
        put("artifact", line(r));
    }
    for r in rows(v, "candidates") {
        put("candidate", line(r));
    }
    for r in rows(v, "gaps") {
        put("gap", line(r));
    }
    out.into_bytes()
}

/// An entity's `{node, relations}` as trace text prints those rows.
/// §FS-show item 4
pub fn entity(v: &Value) -> Vec<u8> {
    let mut out = format!("node {}\n", line(&v["node"]));
    for r in rows(v, "relations") {
        out.push_str(&format!("relation {}\n", line(r)));
    }
    out.into_bytes()
}

/// A token safe for a public block: short, and only `[A-Za-z0-9._:@+-]`.
/// Anything else, a path or free text included, prints as `unknown`.
fn token(v: &Value) -> String {
    match v.as_str() {
        Some(s)
            if !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._:@+-".contains(&b)) =>
        {
            s.to_string()
        }
        _ => "unknown".to_string(),
    }
}

/// The bounded PR block: the opaque `Histor-Work:` lines by default; model,
/// review and exact-cost lines only under the retained `[links]` policy; an
/// empty block with `pr_description = false`. No path, title or transcript
/// text ever enters it. §FS-trace.7 §FS-privacy.4
pub fn pr(a: &Answer) -> Vec<u8> {
    let v = &a.value;
    let mut out = String::from("<!-- histor:v1:start -->\n");
    if a.links.pr_description {
        for w in &a.works {
            out.push_str(&format!("Histor-Work: {w}\n"));
        }
        if a.links.pr_models {
            for r in rows(v, "models") {
                out.push_str(&format!(
                    "Histor-Model: {} {} {} {}\n",
                    token(&r["role"]),
                    token(&r["model"]),
                    token(&r["harness"]),
                    token(&r["invocations"])
                ));
            }
            for r in rows(v, "reviews") {
                out.push_str(&format!("Histor-Reviewed: {}\n", token(&r["reviewed_oid"])));
                if !r["landed_oid"].is_null() {
                    out.push_str(&format!("Histor-Landed: {}\n", token(&r["landed_oid"])));
                }
            }
        }
        if a.links.pr_cost {
            let mut known: u64 = 0;
            let mut unknown: u64 = 0;
            for r in rows(v, "models") {
                match r["known_micro_usd"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    Some(n) => known = known.saturating_add(n),
                    None => unknown += 1,
                }
                let more = r["unknown_count"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok());
                unknown = unknown.saturating_add(more.unwrap_or(0));
            }
            out.push_str(&format!(
                "Histor-Cost: {known} micro-USD exactly as recorded; {unknown} of unknown cost\n"
            ));
        }
    }
    out.push_str("<!-- histor:v1:end -->\n");
    out.into_bytes()
}
