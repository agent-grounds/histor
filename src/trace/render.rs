//! The text and PR renderings, both read from the one `histor.trace.v1`
//! projection. §FS-trace.4 §FS-trace.7

use serde_json::Value;

use super::{Answer, PROJECTION};
use crate::model::ids::MIN_PREFIX;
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

/// A record, object or git id cut to its shortest accepted abbreviation;
/// any other string unchanged. Work ids never abbreviate. §FS-identifiers.3
fn short(s: &str) -> &str {
    for prefix in ["record:", "object:", "git:sha1:", "git:sha256:", "git:", ""] {
        if let Some(hex) = s.strip_prefix(prefix) {
            let full = matches!(hex.len(), 40 | 64);
            if full
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return &s[..prefix.len() + MIN_PREFIX];
            }
        }
    }
    s
}

/// Whether a string prints bare: non-empty, with no space, control or quote.
fn plain(s: &str) -> bool {
    !s.is_empty()
        && !s
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"')
}

/// One field of a row line: a string as its short form, quoted as canonical
/// JSON unless it is one plain word; an array of strings as their short
/// forms joined by `,`, or as a JSON array when one is empty of words or
/// holds a comma; any other array as its length; anything else as canonical
/// JSON. §FS-trace.4 §DF-text-string-lists
fn word(v: &Value) -> String {
    match v {
        Value::String(s) if plain(short(s)) => short(s).to_string(),
        Value::String(s) => {
            canonical::to_line(&Value::String(short(s).to_string())).unwrap_or_default()
        }
        Value::Array(a) if a.iter().all(Value::is_string) => {
            let s: Vec<&str> = a.iter().filter_map(Value::as_str).map(short).collect();
            if !s.is_empty() && s.iter().all(|e| plain(e) && !e.contains(',')) {
                s.join(",")
            } else {
                canonical::to_line(&Value::from(s)).unwrap_or_default()
            }
        }
        Value::Array(a) => a.len().to_string(),
        other => canonical::to_line(other).unwrap_or_default(),
    }
}

/// A trace row's readable fields, as its line prints them after the row's
/// name: in the order §FS-trace.4 gives, optional fields only when set, and
/// no evidence, which JSON carries. A node adds each attribute as
/// `<key> <value>`.
fn fields(name: &str, r: &Value) -> String {
    let mut f: Vec<String> = Vec::new();
    let mut put = |keys: &[&str]| f.extend(keys.iter().map(|k| word(&r[*k])));
    match name {
        "coverage" => put(&["source", "subject", "state"]),
        "node" => put(&["kind", "id"]),
        "relation" => put(&["from", "type", "to", "basis"]),
        "review" => put(&["review_id", "verdict", "reviewed_oid"]),
        "model" => put(&["role", "model", "harness", "subject"]),
        // The path first, then the state; a null kind or object is left
        // out, and a non-UTF-8 path names its key. §FS-trace.4 §DF-artifact-paths
        "artifact" => {
            match r["path"].as_str() {
                Some(_) => put(&["path"]),
                None => f.extend(["path_b64".to_string(), word(&r["path_b64"])]),
            }
            f.push(word(&r["state"]));
            for k in ["kind", "object"].into_iter().filter(|k| !r[*k].is_null()) {
                f.push(word(&r[k]));
            }
        }
        "candidate" => put(&["kind", "id"]),
        "gap" => put(&["code", "subject"]),
        _ => {}
    }
    let tail: &[(&str, Option<&str>)] = match name {
        "coverage" | "candidate" => &[("reason", None)],
        "gap" => &[("detail", None)],
        "review" => &[("landed_oid", Some("landed"))],
        "model" => &[
            ("requested", Some("requested")),
            ("invocations", Some("invocations")),
            ("known_micro_usd", Some("known_micro_usd")),
            ("unknown_count", Some("unknown_count")),
        ],
        "artifact" => &[("bytes", Some("bytes"))],
        _ => &[],
    };
    for (k, label) in tail {
        // A model row's `requested` prints even when it is `null`. §FS-trace.4
        if r.get(*k).is_some_and(|x| !x.is_null() || *k == "requested") {
            f.extend(label.map(str::to_string));
            f.push(word(&r[*k]));
        }
        // A row of another unit says so before its count. §FS-trace.4 §DF-served-models
        if let (true, Some(u)) = (*k == "requested", unit(r)) {
            f.extend(["source_unit".to_string(), u.to_string()]);
        }
    }
    // A model row's lists print as names, an empty one left out.
    // §FS-trace.4 §DF-session-names-its-tasks
    for k in ["prompts", "transcripts"]
        .into_iter()
        .filter(|_| name == "model")
    {
        if r[k].as_array().is_some_and(|a| !a.is_empty()) {
            f.extend([k.to_string(), word(&r[k])]);
        }
    }
    // An artifact's dependencies print as their count. §FS-trace.4
    let deps = r["dependencies"]
        .as_array()
        .filter(|d| name == "artifact" && !d.is_empty());
    if let Some(d) = deps {
        f.extend(["dependencies".to_string(), d.len().to_string()]);
    }
    if let (true, Some(m)) = (name == "node", r["attributes"].as_object()) {
        let mut keys: Vec<&String> = m.keys().collect();
        keys.sort();
        for k in keys
            .into_iter()
            .filter(|k| !m[*k].is_null() && !m[*k].is_object())
        {
            f.extend([k.clone(), word(&m[k])]);
        }
    }
    f.join(" ")
}

/// Text in the section order selector, status, coverage, provenance,
/// reviews, models, artifacts, candidates, gaps. The selector section prints
/// the resolved full revision and each blame run; `--models` expands the
/// model rows. Each row
/// is one readable line in JSON order; JSON stays the byte-stable
/// projection. No ANSI, no wrapping. §FS-trace.4 §FS-output.1
/// §DF-readable-trace-text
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
    // Each run of the blame, its revision abbreviated as a row's. §FS-trace.4
    for r in rows(&q["lines"], "blame") {
        let (s, e) = (&r["start"], &r["end"]);
        put("blame", format!("{s}-{e} {}", word(&r["revision"])));
    }
    put("projection", PROJECTION.to_string());
    put("scope", line(&v["scope"]));
    put("head", line(&v["head"]));
    put("erasure_head", line(&v["erasure_head"]));
    put("status", line(&v["status"]));
    for r in rows(v, "coverage") {
        put("coverage", fields("coverage", r));
    }
    for r in rows(v, "nodes") {
        put("node", fields("node", r));
    }
    for r in rows(v, "relations") {
        put("relation", fields("relation", r));
    }
    for r in rows(v, "reviews") {
        put("review", fields("review", r));
    }
    let n = rows(v, "models").count();
    if models {
        for r in rows(v, "models") {
            put("model", fields("model", r));
        }
    } else if n > 0 {
        put("models", format!("{n} rows; --models lists them"));
    }
    for r in rows(v, "artifacts") {
        put("artifact", fields("artifact", r));
    }
    for r in rows(v, "candidates") {
        put("candidate", fields("candidate", r));
    }
    for r in rows(v, "gaps") {
        put("gap", fields("gap", r));
    }
    out.into_bytes()
}

/// An entity's `{node, relations}` as trace text prints those rows.
/// §FS-show item 4
pub fn entity(v: &Value) -> Vec<u8> {
    let mut out = format!("node {}\n", fields("node", &v["node"]));
    for r in rows(v, "relations") {
        out.push_str(&format!("relation {}\n", fields("relation", r)));
    }
    out.into_bytes()
}

/// A model row's `source_unit` when it is not `invocation`, the unit its
/// count is in. §FS-trace.4 §FS-trace.7 item 2 §DF-served-models
fn unit(r: &Value) -> Option<&str> {
    r["source_unit"].as_str().filter(|u| *u != "invocation")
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
                    "Histor-Model: {} {} {} {}",
                    token(&r["role"]),
                    token(&r["model"]),
                    token(&r["harness"]),
                    token(&r["invocations"])
                ));
                // Another unit, and the model requested where another
                // served. §FS-trace.7 item 2 §DF-served-models
                if let Some(u) = unit(r) {
                    out.push_str(&format!(" {}", token(&Value::from(u))));
                }
                if let Some(req) = r.get("requested") {
                    out.push_str(&format!(" requested {}", token(req)));
                }
                out.push('\n');
            }
            let mut named: Vec<&str> = Vec::new();
            for r in rows(v, "reviews") {
                out.push_str(&format!("Histor-Reviewed: {}\n", token(&r["reviewed_oid"])));
                if !r["landed_oid"].is_null() {
                    out.push_str(&format!("Histor-Landed: {}\n", token(&r["landed_oid"])));
                    named.extend(r["landed_oid"].as_str());
                }
            }
            // Every landed revision no review row pairs, as a rebase's
            // copies. §FS-trace.7 item 2 §DF-every-landed-revision-is-named
            for l in a.landed.iter().filter(|l| !named.contains(&l.as_str())) {
                out.push_str(&format!(
                    "Histor-Landed: {}\n",
                    token(&Value::from(l.as_str()))
                ));
            }
        }
        if a.links.pr_cost {
            let mut known: u64 = 0;
            let mut unknown: u64 = 0;
            // `unknown_count` counts a row's units of unknown cost; a row
            // with neither figure is one unknown. §FS-coverage.6 item 2
            for r in rows(v, "models") {
                let num = |k: &str| r[k].as_str().and_then(|s| s.parse::<u64>().ok());
                let (k, u) = (num("known_micro_usd"), num("unknown_count"));
                known = known.saturating_add(k.unwrap_or(0));
                let more = u.unwrap_or(u64::from(k.is_none()));
                unknown = unknown.saturating_add(more);
            }
            out.push_str(&format!(
                "Histor-Cost: {known} micro-USD exactly as recorded; {unknown} of unknown cost\n"
            ));
        }
    }
    out.push_str("<!-- histor:v1:end -->\n");
    out.into_bytes()
}
