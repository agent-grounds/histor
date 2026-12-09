//! Pull-request observations, from `keep pr:… --from-json FILE` or from `gh`
//! when online. The forge's JSON is held byte-for-byte; histor never writes
//! the forge. §FS-sources.6 §FS-revisions.7 §AR-sources

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use super::capture::{evidence, relation, Body, File, Hold, Part};
use super::pull::{self, selector};
use crate::git::{landing, revision};
use crate::model::trees::Mode;
use crate::store::Error;

/// The pull request asked of the forge's GraphQL API: the fields the
/// observation keeps, by the names `gh pr view --json` uses, so a
/// `--from-json` file reads the same. §FS-sources.6 item 1 §DF-forge-query
pub const QUERY: &str = "query($owner:String!,$repo:String!,$number:Int!){\
repository(owner:$owner,name:$repo){pullRequest(number:$number){number url state title body \
baseRefName baseRefOid headRefName headRefOid headRepository{name} headRepositoryOwner{login} \
mergeCommit{oid} mergedAt isCrossRepository}}}";

/// Asks `gh api graphql` for the pull request, whatever fields the installed
/// gh's `pr view` knows. Refused under `--offline` by the caller.
/// §FS-sources.6 item 1 §DF-forge-query
pub fn fetch(host: &str, owner: &str, repo: &str, number: u64) -> Result<Vec<u8>, Error> {
    let out = Command::new("gh")
        .args(["api", "graphql", "--hostname", host, "-f"])
        .arg(format!("owner={owner}"))
        .arg("-f")
        .arg(format!("repo={repo}"))
        .arg("-F")
        .arg(format!("number={number}"))
        .arg("-f")
        .arg(format!("query={QUERY}"))
        .args(["--jq", ".data.repository.pullRequest"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::new("source_unavailable", format!("gh: {e}")))?;
    if !out.status.success() {
        return Err(Error::new(
            "source_unavailable",
            format!(
                "gh api graphql failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        ));
    }
    if out.stdout.trim_ascii() == b"null" {
        return Err(Error::new(
            "source_unavailable",
            format!("{host}/{owner}/{repo}#{number}: the forge has no such pull request"),
        ));
    }
    Ok(out.stdout)
}

/// Refuses an object that describes another pull request than the target:
/// its `number`, where present, must be `number`, and its `url`, where present,
/// `https://HOST/OWNER/REPO/pull/N` with `HOST/OWNER/REPO` one of `aliases`,
/// without regard to case. Invalid JSON is left to [`part`].
/// §FS-sources.6 item 3 §DF-pr-json-names-its-target
pub fn check_identity(
    target: &str,
    bytes: &[u8],
    number: u64,
    aliases: &[String],
) -> Result<(), Error> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
        return Ok(());
    };
    let conflict = |what: String| {
        Error::new(
            "identity_conflict",
            format!("the pull-request object describes {what}, not {target}"),
        )
    };
    match &v["number"] {
        Value::Null => {}
        n if n.as_u64() == Some(number) => {}
        n => return Err(conflict(format!("#{n}"))),
    }
    match &v["url"] {
        Value::Null => Ok(()),
        Value::String(url) if url_names(url, number, aliases) => Ok(()),
        url => Err(conflict(url.to_string())),
    }
}

/// Whether `url` is `https://HOST/OWNER/REPO/pull/N` for one of `aliases`.
fn url_names(url: &str, number: u64, aliases: &[String]) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    let [host, owner, repo, "pull", n] = parts[..] else {
        return false;
    };
    let full = format!("{host}/{owner}/{repo}");
    n.parse::<u64>() == Ok(number) && aliases.iter().any(|a| a.eq_ignore_ascii_case(&full))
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

/// The works a description's block names: its `Histor-Work:` lines between
/// the `histor:v1` markers, well-formed ids only, sorted. An id elsewhere in
/// the description names nothing. §FS-revisions.8 item 5 §FS-trace.7
fn works(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in body.lines().map(str::trim) {
        match line {
            "<!-- histor:v1:start -->" => inside = true,
            "<!-- histor:v1:end -->" => inside = false,
            _ if inside => {
                if let Some(w) = line
                    .strip_prefix("Histor-Work:")
                    .and_then(|v| crate::model::ids::WorkId::parse(v.trim()))
                {
                    out.push(w.to_string());
                }
            }
            _ => {}
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The part for one pull-request observation: the JSON byte-for-byte as
/// `pull.json`, and its facts in the item row. With `repo`, a checkout of the
/// repository the pull request belongs to, a merged one's landing is computed
/// there. §FS-revisions.7
pub fn part(target: &str, bytes: Vec<u8>, repo: Option<&Path>) -> Result<Part, Error> {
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
        ("title", &["title"]),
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
    let named = works(v["body"].as_str().unwrap_or_default());
    // The block joins the pull request to each work it names, whatever its
    // state. §FS-revisions.8 item 5 §DF-pr-joins
    for w in &named {
        let ev = evidence(None, Some("pull.json"));
        p.relations
            .push(relation(target, "part-of", w, "observed", ev));
    }
    let named = named.into_iter().map(Value::String).collect();
    p.details.insert("works".into(), Value::Array(named));
    // The node's state in the trace's lowercase vocabulary, its title, its
    // refs, the head it merged from, and the merge commit and time.
    // §FS-revisions.7 item 3 §DF-pr-title
    let state = v["state"].as_str().map(str::to_ascii_lowercase);
    p.attributes.insert("state".into(), json!(state));
    for key in [
        "title",
        "base_ref",
        "head_ref",
        "head_oid",
        "merge_oid",
        "merged_at",
    ] {
        p.attributes.insert(key.into(), p.details[key].clone());
    }
    let merge = v["mergeCommit"]["oid"]
        .as_str()
        .filter(|o| revision::is_full_oid(o) && state.as_deref() == Some("merged"));
    // Every commit the merge landed lands the pull request, as the
    // repository's history shows it; without the merge commit there, only
    // the oid the forge names. §FS-revisions.7 item 1 §DF-merge-styles
    let landing = match (merge, repo) {
        (Some(oid), Some(dir)) => {
            let head = v["headRefOid"].as_str();
            let base = v["baseRefOid"].as_str();
            landing::landing(dir, oid, head, base)
                .map_err(|e| Error::new("source_unavailable", format!("{target}: {e}")))?
        }
        _ => None,
    };
    // A merged pull request whose landing stays undetermined says what the
    // forge or the checkout lacked, so the keep that would complete it is
    // one step away. §FS-revisions.7 item 1 §DF-landing-names-the-lack
    let style = landing.as_ref().and_then(|l| l.style);
    if state.as_deref() == Some("merged") && style.is_none() {
        let why = undetermined(target, &v, merge, repo, landing.as_ref())
            .map_err(|e| Error::new("source_unavailable", format!("{target}: {e}")))?;
        p.findings
            .push(("no_landing_observed", format!("{target}: {why}")));
    }
    let landed = match landing {
        Some(l) => l.commits,
        None => merge.map(str::to_string).into_iter().collect(),
    };
    pull::commits(&mut p, &v, merge, repo)?;
    // The node says how it merged; `null` is a landing trace reports as
    // undetermined. §FS-revisions.7 item 3 §DF-landing-without-base
    p.details.insert("merge_style".into(), json!(style));
    p.attributes.insert("merge_style".into(), json!(style));
    // Each landed commit was observed on the base branch. §FS-revisions.7
    // item 2 §DF-observed-refs
    let base = v["baseRefName"].as_str().filter(|b| !b.is_empty());
    let on = base.map(|b| json!({"observed_on": [format!("refs/heads/{b}")]}));
    for oid in landed {
        let sel = selector(&oid);
        if let Some(Value::Object(a)) = &on {
            p.nodes.insert(sel.clone(), Value::Object(a.clone()));
        }
        let ev = evidence(None, Some("pull.json"));
        p.relations
            .push(relation(&sel, "lands", target, "observed", ev));
    }
    p.files.push(File {
        path: b"pull.json".to_vec(),
        kind: "forge",
        mode: Mode::File,
        body: Body::Bytes(bytes),
    });
    Ok(p)
}

/// Why a merged pull request's landing beyond its merge commit is
/// undetermined: the merge commit the forge or the checkout lacks, the head
/// the checkout lacks with the forge ref to fetch it from, or a head its
/// merge commit already contains with no base oid to bound it, each with the
/// step that completes the landing; or, with all of them there, the cause
/// the landing names. §FS-revisions.7 item 1 §DF-landing-names-the-lack
/// §DF-rebase-copies
fn undetermined(
    target: &str,
    v: &Value,
    merge: Option<&str>,
    repo: Option<&Path>,
    landing: Option<&landing::Landing>,
) -> Result<String, String> {
    let rest = "so the landing of commits other than the merge commit is undetermined";
    if let Some(why) = landing.and_then(|l| l.why.as_deref()) {
        return Ok(format!("{why}, {rest}"));
    }
    let has_merge = landing.is_some();
    let Some(merge) = merge else {
        return Ok("the forge names no merge commit, so no landing is observed".into());
    };
    let Some(dir) = repo else {
        return Ok(format!(
            "no checkout of its repository is enrolled under its alias, {rest}; \
             enroll one and keep it again"
        ));
    };
    let dir_shown = dir.display();
    if !has_merge {
        return Ok(format!(
            "the checkout {dir_shown} lacks its merge commit {merge}, {rest}; \
             fetch its base branch there and keep it again"
        ));
    }
    let Some(head) = v["headRefOid"]
        .as_str()
        .filter(|o| revision::is_full_oid(o))
    else {
        return Ok(format!("the forge names no head oid, {rest}"));
    };
    if revision::resolve(dir, head)?.as_deref() != Some(head) {
        let n = target.rsplit_once('#').map_or("<N>", |(_, n)| n);
        return Ok(format!(
            "the checkout {dir_shown} lacks its head {head}, {rest}; \
             fetch it there with `git fetch <remote> refs/pull/{n}/head` and keep it again"
        ));
    }
    Ok(format!(
        "its merge commit already contains its head {head} and the checkout \
         {dir_shown} has no base oid of it, {rest}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_names_its_facts_and_works() {
        let w = format!("histor:v1:{}", "a".repeat(32));
        let json = format!(
            r#"{{"state":"MERGED","baseRefName":"main","headRefOid":"{}","body":"x histor:v1:{} y\r\n<!-- histor:v1:start -->\r\nHistor-Work: {w}\r\nHistor-Work: {w}\r\nHistor-Work: histor:v1:zz\r\n<!-- histor:v1:end -->","mergeCommit":{{"oid":"{}"}}}}"#,
            "b".repeat(40),
            "d".repeat(32),
            "c".repeat(40)
        );
        let p = part("pr:forge.example/acme/app#7", json.into_bytes(), None).unwrap();
        assert_eq!(p.details["state"], "MERGED");
        assert_eq!(p.details["merge_oid"], json!("c".repeat(40)));
        assert_eq!(p.details["works"], json!([w]));
        assert_eq!(p.attributes["state"], "merged");
        // §FS-revisions.8 item 5: one join per block work, none from prose;
        // item 6: the head is part of the pull request.
        let (joins, own): (Vec<_>, Vec<_>) = p
            .relations
            .iter()
            .filter(|r| r["type"] == "part-of")
            .partition(|r| r["to"] == w.as_str());
        assert_eq!(joins.len(), 1);
        let head = format!("git:sha1:{}", "b".repeat(40));
        assert_eq!(
            (own.len(), own[0]["from"].as_str()),
            (1, Some(head.as_str()))
        );
        assert_eq!(
            (
                joins[0]["from"].as_str(),
                joins[0]["to"].as_str(),
                joins[0]["basis"].as_str()
            ),
            (
                Some("pr:forge.example/acme/app#7"),
                Some(w.as_str()),
                Some("observed")
            )
        );
        let lands = p.relations.iter().find(|r| r["type"] == "lands").unwrap();
        assert_eq!(lands["from"], json!(format!("git:sha1:{}", "c".repeat(40))));
        assert_eq!(
            (lands["type"].as_str(), lands["to"].as_str()),
            (Some("lands"), Some("pr:forge.example/acme/app#7"))
        );
        assert_eq!(p.details["merge_style"], Value::Null);
        assert!(part("pr:x/y/z#1", b"{".to_vec(), None).is_err());
    }
}
