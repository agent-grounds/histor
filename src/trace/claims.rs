//! A pull request's observed relations, read from its newest observation: an
//! older observation's block joins and commits stand only while the newest
//! repeats them, and a block line nothing else ties to the pull request is a
//! claim, not a join. An observation that could not list the commits leaves
//! the last listing standing and is a gap. §FS-revisions.8 item 7
//! §DF-pr-works-follow-the-newest-observation §DF-unlisted-commits-are-a-gap

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{node_kind, Body, Loaded, Rel};
use crate::model::ids::{ObjectId, RecordId};

/// A gap of a pull request's newest observation: a block line that joins
/// nothing, or commits it could not list.
pub struct Claim {
    pub pr: String,
    pub code: &'static str,
    pub detail: String,
    pub record: RecordId,
    pub object: Option<ObjectId>,
}

const UNRECORDED: &str = "the scope has recorded no such work";
const UNTIED: &str = "nothing besides the block ties it to the pull request";

/// What an observation says of a pull request: its head as a revision
/// selector, and why its commits are undetermined when they are.
struct Seen {
    head: Option<String>,
    unlisted: Option<String>,
}

/// The pull requests a record observes.
fn observed(l: &Loaded<'_>) -> BTreeMap<String, Seen> {
    let Body::Ok(b) = &l.body else {
        return BTreeMap::new();
    };
    let items = b.pointer("/details/items").and_then(Value::as_array);
    let forge = items.into_iter().flatten().filter(|i| i["kind"] == "forge");
    forge
        .filter_map(|i| {
            let pr = i["target"]
                .as_str()
                .filter(|t| node_kind(t) == Some("pr"))?;
            let head = i["head_oid"].as_str().filter(|o| !o.is_empty());
            let head = head.map(crate::sources::pull::selector);
            let unlisted = i["commits_undetermined"].as_str().map(str::to_string);
            Some((pr.to_string(), Seen { head, unlisted }))
        })
        .collect()
}

/// Whether `r` is a `part-of` an observation of a pull request records.
fn by_pull(r: &Rel) -> bool {
    r.basis == "observed"
        && r.ty == "part-of"
        && r.written.get("locator").and_then(Value::as_str) == Some("pull.json")
}

/// Whether `r` relates a commit to a pull request an observation names it in,
/// a relation the walk enters only from the pull request. §FS-revisions.8
/// item 6 §FS-trace.9 item 1 §DF-pr-commit-is-entered-from-the-pr
pub fn is_commit(r: &Rel) -> bool {
    by_pull(r) && node_kind(&r.from) == Some("revision") && node_kind(&r.to) == Some("pr")
}

/// Whether the walk must not follow `r` from `near`: a relation an
/// observation of a pull request records, a commit of it or a join its block
/// makes, is followed only from the pull request, so a commit never leads
/// into a pull request that carries it and a work never into one whose block
/// names it. §FS-trace.9 item 1 §DF-pr-commit-is-entered-from-the-pr
/// §DF-a-block-join-is-entered-from-the-pr
pub fn only_from_pr(r: &Rel, near: &str) -> bool {
    by_pull(r) && node_kind(near) != Some("pr")
}

/// Whether `r` is one of the relations an observation of `pr` records: a
/// block join or a commit of it. §FS-revisions.8 items 5-6
fn of_observation(r: &Rel, pr: &str) -> bool {
    let joins = r.from == pr && node_kind(&r.to) == Some("work") && by_pull(r);
    joins || (r.to == pr && is_commit(r))
}

/// Leaves in `records`, oldest first, each pull request's observed relations
/// that its newest observation records, with the commits of the newest that
/// listed them when it could not, less the block joins nothing else ties to
/// it, and returns those and each unlisted newest observation as claims.
pub fn settle(records: &mut [Loaded<'_>]) -> Vec<Claim> {
    let obs: Vec<BTreeMap<String, Seen>> = records.iter().map(observed).collect();
    let (mut newest, mut listed) = (BTreeMap::new(), BTreeMap::new());
    for (i, o) in obs.iter().enumerate() {
        for (pr, seen) in o {
            newest.insert(pr.clone(), i);
            if seen.unlisted.is_none() {
                listed.insert(pr.clone(), i);
            }
        }
    }
    let ids = |pr: &str, l: &Loaded<'_>, commits: bool| -> BTreeSet<String> {
        let own = l.relations.iter().filter(|r| of_observation(r, pr));
        let own = own.filter(|r| !commits || is_commit(r));
        own.map(|r| r.id.clone()).collect()
    };
    let kept: BTreeMap<String, BTreeSet<String>> = newest
        .iter()
        .map(|(pr, &i)| {
            let mut kept = ids(pr, &records[i], false);
            // An unlisted observation keeps the last listing standing.
            // §FS-revisions.8 item 7 §DF-unlisted-commits-are-a-gap
            if let (Some(_), Some(&j)) = (&obs[i][pr].unlisted, listed.get(pr)) {
                kept.extend(ids(pr, &records[j], true));
            }
            (pr.clone(), kept)
        })
        .collect();
    for (l, o) in records.iter_mut().zip(&obs) {
        let older = |r: &Rel| {
            o.keys()
                .any(|pr| of_observation(r, pr) && !kept[pr].contains(&r.id))
        };
        l.relations.retain(|r| !older(r));
    }
    // A bind, capture or loss records a work; a declare's work array does
    // not. §DF-a-work-is-recorded-by-a-policy
    let recorded: BTreeSet<String> = records
        .iter()
        .filter(|l| l.rec.policy.is_some())
        .flat_map(|l| l.rec.work.iter().map(ToString::to_string))
        .collect();
    let all: Vec<&Rel> = records.iter().flat_map(|l| &l.relations).collect();
    let mut claims = Vec::new();
    let mut void = BTreeSet::new();
    for (pr, &i) in &newest {
        let l = &records[i];
        let claim = |code, detail| Claim {
            pr: pr.clone(),
            code,
            detail,
            record: l.id.clone(),
            object: l.rec.body.clone(),
        };
        if let Some(why) = &obs[i][pr].unlisted {
            claims.push(claim("commits_undetermined", why.clone()));
        }
        let mut commits: BTreeSet<&str> = all
            .iter()
            .filter(|r| r.to == *pr && matches!(r.ty.as_str(), "lands" | "part-of"))
            .filter(|r| node_kind(&r.from) == Some("revision"))
            .map(|r| r.from.as_str())
            .collect();
        commits.extend(obs[i][pr].head.as_deref());
        for r in l
            .relations
            .iter()
            .filter(|r| of_observation(r, pr) && r.from == *pr)
        {
            let w = r.to.as_str();
            let declared = all
                .iter()
                .any(|x| x.from == *pr && x.to == w && x.ty == "part-of" && x.basis == "declared");
            let tied = all
                .iter()
                .any(|x| x.ty == "part-of" && x.to == w && commits.contains(x.from.as_str()));
            let why = match (recorded.contains(w), declared || tied) {
                (false, _) => UNRECORDED,
                (true, false) => UNTIED,
                (true, true) => continue,
            };
            void.insert(r.id.clone());
            let detail = format!("the block names {w}, but {why}");
            claims.push(claim("claim_unrecognized", detail));
        }
    }
    for l in records.iter_mut() {
        l.relations.retain(|r| !void.contains(&r.id));
    }
    claims
}
