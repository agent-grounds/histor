//! Git revisions as keep parts: the full oid, the role and review, the
//! custodian base under `bundle = "thin"`, and the bundle job the append
//! runs only for a new observation. The source repository is only read.
//! §FS-revisions §FS-keep.3 §AR-sources

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::capture::{coverage, evidence, merge_attributes, relation, BundleJob, Dep, Hold, Part};
use super::scope::Declarations;
use crate::git::{bundle, revision};
use crate::model::ids::{decode_component, encode_component, WorkId};
use crate::store::Error;

/// The commit trailer that carries a work. §FS-hook.1 §FS-revisions.8
pub const TRAILER: &str = "Histor-Work";

/// A repository's restore key: its id with `:` as `-`, one safe path
/// component. §FS-keep.9 item 3
pub fn repo_key(repository: &str) -> String {
    repository.replace(':', "-")
}

/// What a caller asks of one revision.
#[derive(Clone, Debug)]
pub struct Ask {
    pub repo: PathBuf,
    /// The enrolled repository's `local:<32hex>` id.
    pub repository: String,
    pub format: String,
    pub role: &'static str,
    /// The review identity `<origin>/<root-id>/<task-id>/<attempt>`.
    pub review: Option<String>,
    /// The predecessor's canonical selector, for `--supersedes`.
    pub supersedes: Option<String>,
}

/// A revision part, or why its bytes cannot be held.
#[derive(Clone, Debug)]
pub enum Revision {
    Part(Box<Part>),
    Missing { target: String, detail: String },
}

/// `rhei:<origin>/<root-id>/review/<task-id>/<attempt>` from a review
/// identity, or `None` when it is not four valid components.
/// §FS-identifiers.1
pub fn review_selector(review: &str) -> Option<String> {
    let c: Vec<&str> = review.split('/').collect();
    if c.len() != 4 || c.iter().any(|x| decode_component(x).is_err()) {
        return None;
    }
    Some(format!("rhei:{}/{}/review/{}/{}", c[0], c[1], c[2], c[3]))
}

/// The canonical selector of a full oid. §FS-identifiers.1
pub fn selector(format: &str, oid: &str) -> String {
    format!("git:{format}:{oid}")
}

/// A label for a revision that does not resolve.
pub fn label(format: &str, spec: &str) -> String {
    if revision::is_full_oid(spec) {
        selector(format, spec)
    } else {
        format!("git:{format}:{}", encode_component(spec))
    }
}

fn base_choice(
    decl: &Declarations,
    ask: &Ask,
    oid: &str,
) -> Result<(Option<bundle::Base>, Vec<Value>), Error> {
    let custodians: Vec<bundle::Custodian> = decl
        .custodians
        .iter()
        .filter(|c| c.repository == ask.repository)
        .map(|c| (c.name.clone(), c.locator.clone(), c.refs.clone()))
        .collect();
    if !decl.thin || custodians.is_empty() {
        return Ok((None, Vec::new()));
    }
    let tips = bundle::tips(&ask.repo, &custodians).map_err(|d| Error::new("io_failed", d))?;
    let observed = tips
        .iter()
        .map(|t| json!({"custodian": t.custodian, "ref": t.refname, "tip": t.oid}))
        .collect();
    let candidates =
        bundle::candidates(&ask.repo, oid, &tips).map_err(|d| Error::new("io_failed", d))?;
    Ok((bundle::choose(candidates), observed))
}

/// Builds the part for `spec` in the asked repository. §FS-revisions.4-6
pub fn revision(decl: &Declarations, ask: &Ask, spec: &str) -> Result<Revision, Error> {
    let Some(oid) = revision::resolve(&ask.repo, spec).map_err(|d| Error::new("usage", d))? else {
        return Ok(Revision::Missing {
            target: label(&ask.format, spec),
            detail: format!("the repository does not have {spec}"),
        });
    };
    build(decl, ask, spec, oid, true)
}

/// Builds the part for a remote head a push replaces or deletes: the object
/// `oid` names, whatever its type. One that does not peel to a commit is
/// held self-contained, as git bundles it. §FS-hook.2 item 1
/// §DF-push-any-object
pub fn head(decl: &Declarations, ask: &Ask, oid: &str) -> Result<Revision, Error> {
    let commit = revision::resolve(&ask.repo, oid).map_err(|d| Error::new("usage", d))?;
    if commit.is_none() && !revision::has(&ask.repo, oid) {
        return Ok(Revision::Missing {
            target: label(&ask.format, oid),
            detail: format!("the repository does not have {oid}"),
        });
    }
    build(decl, ask, oid, oid.to_string(), commit.is_some())
}

fn build(
    decl: &Declarations,
    ask: &Ask,
    spec: &str,
    oid: String,
    commit: bool,
) -> Result<Revision, Error> {
    let target = selector(&ask.format, &oid);
    // Only a commit has a merge base with a custodian's tip. §FS-revisions.5
    let (base, observed) = match commit {
        true => base_choice(decl, ask, &oid)?,
        false => (None, Vec::new()),
    };
    let not = base.as_ref().map(|b| b.base.as_str());
    if !revision::has_closure(&ask.repo, &oid, not) {
        return Ok(Revision::Missing {
            target,
            detail: format!("objects of {oid} are missing locally"),
        });
    }
    // Below a shallow clone's cut, history is missing though git hides it.
    // §FS-revisions.4 item 6 §DF-shallow-history-is-missing
    if let Some(cut) = revision::shallow_cut(&ask.repo, &oid, not) {
        return Ok(Revision::Missing {
            target,
            detail: format!(
                "objects of {oid} are missing locally: the clone is shallow at {cut} \
                 and lacks the history below it; `git fetch --unshallow` fetches it"
            ),
        });
    }
    let hold = if base.is_some() {
        Hold::Dependent
    } else {
        Hold::Held
    };
    let mut p = Part::new(target.clone(), hold);
    if let Some(b) = &base {
        p.dependencies.push(Dep {
            custodian: b.tip.custodian.clone(),
            repository: ask.repository.clone(),
            base: selector(&ask.format, &b.base),
        });
    }
    // At zero distance the delta is omitted, except for a tag, whose object
    // is the delta; its bundle is cut at the base's parents. §FS-revisions.5
    let tag = !revision::is_commit(&ask.repo, &oid);
    if tag || base.as_ref().is_none_or(|b| b.distance > 0) {
        p.bundle = Some(BundleJob {
            repo: ask.repo.clone(),
            key: repo_key(&ask.repository),
            oid: oid.clone(),
            base: base.as_ref().map(|b| match b.distance {
                0 => format!("{}^@", b.base),
                _ => b.base.clone(),
            }),
            format: ask.format.clone(),
        });
    }
    let base_sel = base.as_ref().map(|b| selector(&ask.format, &b.base));
    p.inventory = json!({
        "repository": ask.repository, "format": ask.format, "oid": oid,
        "role": ask.role, "review": ask.review, "base": base_sel,
        "custodian": base.as_ref().map(|b| b.tip.custodian.clone()),
    });
    observe(&mut p, revision::full_ref(&ask.repo, spec));
    describe(&mut p, ask, Some(&oid));
    join_trailers(&mut p, ask, &oid)?;
    if let Some(job) = &p.bundle {
        let not = job.base.clone();
        carry(&mut p, ask, &oid, not.as_deref())?;
    }
    p.details.insert("base".into(), json!(base_sel));
    p.details.insert(
        "distance".into(),
        json!(base.as_ref().map(|b| b.distance.to_string())),
    );
    p.details
        .insert("custodian_tips".into(), Value::Array(observed));
    p.coverage.push(coverage(
        &target,
        &format!("{}-code", ask.role),
        "present",
        "",
    ));
    Ok(Revision::Part(Box::new(p)))
}

/// Records the ref names the revision was observed under as its node's
/// `observed_on`, sorted and without duplicates, and in its identity, so the
/// same oid observed under another ref appends. Nothing observed adds
/// nothing. §FS-revisions.7 item 2 §DF-observed-refs
pub fn observe(p: &mut Part, refs: impl IntoIterator<Item = String>) {
    let refs: Map<String, Value> = [(
        "observed_on".to_string(),
        Value::Array(refs.into_iter().map(Value::String).collect()),
    )]
    .into_iter()
    .collect();
    if refs["observed_on"].as_array().is_some_and(Vec::is_empty) {
        return;
    }
    merge_attributes(&mut p.attributes, &refs);
    if let Value::Object(inv) = &mut p.inventory {
        inv.insert("observed_on".into(), p.attributes["observed_on"].clone());
    }
}

/// The role, review and supersedes facts every revision part carries.
fn describe(p: &mut Part, ask: &Ask, oid: Option<&str>) {
    p.details.insert("kind".into(), json!("git"));
    p.details.insert("role".into(), json!(ask.role));
    p.details.insert("review".into(), json!(ask.review));
    p.details.insert("repository".into(), json!(ask.repository));
    p.details.insert("format".into(), json!(ask.format));
    p.details.insert("oid".into(), json!(oid));
    let none = || evidence(None, None);
    // A review with no verdict: the role says a review happened, never how
    // it ended. §FS-revisions.1 item 2 §DF-role-is-not-a-verdict
    if let Some(r) = ask.review.as_deref().and_then(review_selector) {
        p.relations
            .push(relation(&r, "reviews", &p.target, "declared", none()));
        p.reviews.push(json!({
            "review_id": r, "reviewed_oid": p.target, "verdict": null,
            "landed_oid": null, "evidence": none(),
        }));
    }
    if let Some(b) = &ask.supersedes {
        p.relations
            .push(relation(&p.target, "supersedes", b, "declared", none()));
    }
}

/// The held commit's `Histor-Work:` trailers: the revision is `part-of` each
/// well-formed work, basis `recorded`; a malformed value joins nothing.
/// §FS-revisions.8 item 4 §FS-sources.1 §DF-trailer-joins
fn join_trailers(p: &mut Part, ask: &Ask, oid: &str) -> Result<(), Error> {
    let values =
        revision::trailers(&ask.repo, oid, TRAILER).map_err(|d| Error::new("io_failed", d))?;
    let works: BTreeSet<String> = values
        .iter()
        .filter_map(|v| WorkId::parse(v))
        .map(|w| w.to_string())
        .collect();
    for w in works {
        let ev = evidence(None, Some(TRAILER));
        p.relations
            .push(relation(&p.target, "part-of", &w, "recorded", ev));
    }
    Ok(())
}

/// The commits the bundle carries besides its target, as the item's sorted
/// `carries`, absent when none; each is `part-of` the well-formed works its
/// own trailers name, basis `recorded`. §FS-revisions.4 item 5
/// §FS-revisions.8 item 4 §DF-bundle-carries
fn carry(p: &mut Part, ask: &Ask, oid: &str, not: Option<&str>) -> Result<(), Error> {
    let commits =
        revision::carried(&ask.repo, oid, not, TRAILER).map_err(|d| Error::new("io_failed", d))?;
    let mut carries = BTreeSet::new();
    for (c, values) in commits.into_iter().filter(|(c, _)| c != oid) {
        let sel = selector(&ask.format, &c);
        let works: BTreeSet<String> = values
            .iter()
            .filter_map(|v| WorkId::parse(v))
            .map(|w| w.to_string())
            .collect();
        for w in works {
            let ev = evidence(None, Some(TRAILER));
            p.relations
                .push(relation(&sel, "part-of", &w, "recorded", ev));
        }
        carries.insert(sel);
    }
    if !carries.is_empty() {
        p.details.insert("carries".into(), json!(carries));
    }
    Ok(())
}

/// The durable unheld observation of a revision whose bytes cannot be held,
/// under `on_failure = "warn"`. §FS-keep.5
pub fn unheld(ask: &Ask, target: &str, detail: &str) -> Part {
    let mut p = Part::new(target, Hold::Unheld);
    p.inventory = json!({
        "repository": ask.repository, "format": ask.format,
        "role": ask.role, "review": ask.review, "unheld": detail,
    });
    describe(&mut p, ask, None);
    p.details.insert("unheld".into(), json!(detail));
    p.coverage.push(coverage(
        target,
        &format!("{}-code", ask.role),
        "gap",
        detail,
    ));
    p
}

/// The repository a checkout belongs to, by its common git directory.
pub fn enrolled(decl: &Declarations, repo: &Path) -> Option<String> {
    super::workspace::owning_repository(decl, repo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_review_identity_names_a_review_selector() {
        assert_eq!(
            review_selector("plans/abc/plan.3/2").as_deref(),
            Some("rhei:plans/abc/review/plan.3/2")
        );
        assert_eq!(review_selector("plans/abc/plan.3"), None);
        assert_eq!(review_selector("a/b/c/d:e"), None);
    }

    #[test]
    fn unresolved_revisions_are_labeled() {
        assert_eq!(
            label("sha1", &"a".repeat(40)),
            format!("git:sha1:{}", "a".repeat(40))
        );
        assert_eq!(label("sha1", "feat/x"), "git:sha1:feat%2Fx");
    }
}
