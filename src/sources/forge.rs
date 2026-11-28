//! Pull-request observations, from `keep pr:… --from-json FILE` or from `gh`
//! when online. The forge's JSON is held byte-for-byte; histor never writes
//! the forge. §FS-sources.6 §FS-revisions.7 §AR-sources

use std::process::{Command, Stdio};

use serde_json::{json, Value};

use super::capture::{evidence, relation, File, Hold, Part};
use crate::model::trees::Mode;
use crate::store::Error;

/// The fields asked of `gh pr view`.
pub const FIELDS: &str = "number,url,state,body,baseRefName,baseRefOid,headRefName,headRefOid,\
headRepository,headRepositoryOwner,mergeCommit,mergedAt,isCrossRepository";

/// Asks `gh` for the pull request. Refused under `--offline` by the caller.
pub fn fetch(host: &str, owner: &str, repo: &str, number: u64) -> Result<Vec<u8>, Error> {
    let out = Command::new("gh")
        .args(["pr", "view", &number.to_string(), "--repo"])
        .arg(format!("{host}/{owner}/{repo}"))
        .args(["--json", FIELDS])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::new("source_unavailable", format!("gh: {e}")))?;
    if !out.status.success() {
        return Err(Error::new(
            "source_unavailable",
            format!(
                "gh pr view failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        ));
    }
    Ok(out.stdout)
}

fn text(v: &Value, path: &[&str]) -> Value {
    let mut cur = v;
    for k in path {
        cur = &cur[*k];
    }
    match cur {
        Value::String(s) => json!(s),
        Value::Number(n) => json!(n.to_string()),
        Value::Bool(b) => json!(b.to_string()),
        _ => Value::Null,
    }
}

/// The works a description names, by their `histor:v1:` ids.
fn works(body: &str) -> Vec<String> {
    let mut out: Vec<String> = body
        .match_indices("histor:v1:")
        .filter_map(|(i, _)| body.get(i..i + 42))
        .filter(|w| crate::model::ids::WorkId::parse(w).is_some())
        .map(String::from)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The part for one pull-request observation: the JSON byte-for-byte as
/// `pull.json`, and its facts in the item row. §FS-revisions.7
pub fn part(target: &str, bytes: Vec<u8>) -> Result<Part, Error> {
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| {
        Error::new(
            "custody_refused",
            format!("{target}: the JSON is invalid: {e}"),
        )
    })?;
    let mut p = Part::new(target, Hold::Held);
    p.details.insert("kind".into(), json!("forge"));
    for (key, path) in [
        ("state", &["state"][..]),
        ("base_ref", &["baseRefName"]),
        ("base_oid", &["baseRefOid"]),
        ("head_ref", &["headRefName"]),
        ("head_oid", &["headRefOid"]),
        ("head_repository", &["headRepository", "name"]),
        ("head_owner", &["headRepositoryOwner", "login"]),
        ("merge_oid", &["mergeCommit", "oid"]),
        ("merged_at", &["mergedAt"]),
    ] {
        p.details.insert(key.into(), text(&v, path));
    }
    let named: Vec<Value> = works(v["body"].as_str().unwrap_or_default())
        .into_iter()
        .map(Value::String)
        .collect();
    p.details.insert("works".into(), Value::Array(named));
    // The node's state in the trace's lowercase vocabulary, and the merge
    // commit observed to land the pull request. §FS-revisions.7 §FS-trace.9
    let state = v["state"].as_str().map(str::to_ascii_lowercase);
    p.attributes.insert("state".into(), json!(state));
    for key in ["base_ref", "head_ref", "merge_oid"] {
        p.attributes.insert(key.into(), p.details[key].clone());
    }
    let merge = v["mergeCommit"]["oid"]
        .as_str()
        .filter(|o| crate::git::revision::is_full_oid(o) && state.as_deref() == Some("merged"));
    if let Some(oid) = merge {
        let format = if oid.len() == 64 { "sha256" } else { "sha1" };
        let ev = evidence(None, Some("pull.json"));
        p.relations.push(relation(
            &format!("git:{format}:{oid}"),
            "lands",
            target,
            "observed",
            ev,
        ));
    }
    p.files.push(File {
        path: b"pull.json".to_vec(),
        kind: "forge",
        mode: Mode::File,
        bytes,
    });
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_names_its_facts_and_works() {
        let w = format!("histor:v1:{}", "a".repeat(32));
        let json = format!(
            r#"{{"state":"MERGED","baseRefName":"main","headRefOid":"{}","body":"x {w} y {w}","mergeCommit":{{"oid":"{}"}}}}"#,
            "b".repeat(40),
            "c".repeat(40)
        );
        let p = part("pr:forge.example/acme/app#7", json.into_bytes()).unwrap();
        assert_eq!(p.details["state"], "MERGED");
        assert_eq!(p.details["merge_oid"], json!("c".repeat(40)));
        assert_eq!(p.details["works"], json!([w]));
        assert_eq!(p.attributes["state"], "merged");
        let lands = &p.relations[0];
        assert_eq!(lands["from"], json!(format!("git:sha1:{}", "c".repeat(40))));
        assert_eq!(
            (lands["type"].as_str(), lands["to"].as_str()),
            (Some("lands"), Some("pr:forge.example/acme/app#7"))
        );
        assert!(part("pr:x/y/z#1", b"{".to_vec()).is_err());
    }
}
