//! A pull request's commits, as one observation of it names them: each is
//! `part-of` the pull request, so a query of the pull request reaches every
//! work they belong to. §FS-revisions.8 item 6 §DF-pr-commits-are-part-of-it

use std::path::Path;

use serde_json::{json, Value};

use super::capture::{evidence, relation, Part};
use crate::git::{landing, revision};
use crate::store::Error;

/// A full oid's revision selector: 64 hex digits are SHA-256's, else SHA-1's.
pub fn selector(oid: &str) -> String {
    let format = if oid.len() == 64 { "sha256" } else { "sha1" };
    format!("git:{format}:{oid}")
}

/// The commits of pull request `target` besides its head that the checkout
/// `repo` lists, or why they are undetermined, with the step that lists them.
/// §FS-revisions.8 item 6 §DF-unlisted-commits-are-a-gap
fn listed(
    target: &str,
    repo: Option<&Path>,
    [head, base, merge]: [Option<&str>; 3],
) -> Result<Result<Vec<String>, String>, String> {
    let rest = "so its commits other than its head are undetermined";
    let Some(dir) = repo else {
        let why = "no checkout of its repository is enrolled under its alias";
        return Ok(Err(format!("{why}, {rest}; enroll one and keep it again")));
    };
    let Some(head) = head else {
        return Ok(Err(
            "the forge names no head oid, so its commits are undetermined".into(),
        ));
    };
    let has =
        |o: &str| -> Result<bool, String> { Ok(revision::resolve(dir, o)?.as_deref() == Some(o)) };
    let shown = dir.display();
    if !has(head)? {
        let n = target.rsplit_once('#').map_or("<N>", |(_, n)| n);
        return Ok(Err(format!(
            "the checkout {shown} lacks its head {head}, {rest}; fetch it there \
             with `git fetch <remote> refs/pull/{n}/head` and keep it again"
        )));
    }
    let mut lacks = Vec::new();
    for (what, o) in [("its base", base), ("its merge commit", merge)] {
        match o {
            Some(o) if has(o)? => return landing::commits(dir, head, o).map(Ok),
            Some(o) => lacks.push(format!("{what} {o}")),
            None => {}
        }
    }
    if lacks.is_empty() {
        return Ok(Err(format!("the forge names no base oid, {rest}")));
    }
    Ok(Err(format!(
        "the checkout {shown} lacks {}, {rest}; fetch its base branch there and keep it again",
        lacks.join(" and ")
    )))
}

/// Relates to the observation's pull request, `part-of` it with basis
/// `observed` and locator `pull.json`, the head its JSON `v` names and the
/// commits `repo` lists between the base, or without it the merge commit
/// `merge`, and the head. When `repo` cannot list them, the item and the
/// part's identity record why as `commits_undetermined`, and keep reports
/// it. §FS-revisions.8 item 6 §DF-unlisted-commits-are-a-gap
pub fn commits(
    p: &mut Part,
    v: &Value,
    merge: Option<&str>,
    repo: Option<&Path>,
) -> Result<(), Error> {
    let oid = |k: &str| v[k].as_str().filter(|o| revision::is_full_oid(o));
    let head = oid("headRefOid");
    let bounds = [head, oid("baseRefOid"), merge];
    let mut own = match listed(&p.target, repo, bounds)
        .map_err(|e| Error::new("source_unavailable", format!("{}: {e}", p.target)))?
    {
        Ok(own) => own,
        Err(why) => {
            p.details.insert("commits_undetermined".into(), json!(why));
            p.inventory = json!({ "commits_undetermined": why });
            let finding = format!("{}: {why}", p.target);
            p.findings.push(("commits_undetermined", finding));
            Vec::new()
        }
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
