//! A pull request's commits, as one observation of it names them: each is
//! `part-of` the pull request, so a query of the pull request reaches every
//! work they belong to. §FS-revisions.8 item 6 §DF-pr-commits-are-part-of-it

use std::path::Path;

use serde_json::Value;

use super::capture::{evidence, relation, Part};
use crate::git::{landing, revision};
use crate::store::Error;

/// A full oid's revision selector: 64 hex digits are SHA-256's, else SHA-1's.
pub fn selector(oid: &str) -> String {
    let format = if oid.len() == 64 { "sha256" } else { "sha1" };
    format!("git:{format}:{oid}")
}

/// Relates to the observation's pull request, `part-of` it with basis
/// `observed` and locator `pull.json`, the head its JSON `v` names and, in
/// `repo` when it has that head, the commits between the base, or without it
/// the merge commit `merge`, and the head. §FS-revisions.8 item 6
pub fn commits(
    p: &mut Part,
    v: &Value,
    merge: Option<&str>,
    repo: Option<&Path>,
) -> Result<(), Error> {
    let head = v["headRefOid"]
        .as_str()
        .filter(|o| revision::is_full_oid(o));
    let mut own = match repo {
        Some(dir) => landing::commits(dir, head, v["baseRefOid"].as_str(), merge)
            .map_err(|e| Error::new("source_unavailable", format!("{}: {e}", p.target)))?,
        None => Vec::new(),
    };
    own.extend(head.map(str::to_string));
    own.sort();
    own.dedup();
    for oid in own {
        let ev = evidence(None, Some("pull.json"));
        let r = relation(&selector(&oid), "part-of", &p.target, "observed", ev);
        p.relations.push(r);
    }
    Ok(())
}
