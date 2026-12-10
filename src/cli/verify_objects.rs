//! Verify's object and erasure checks: presence and hash, trees, bundle
//! dependencies, native archives and erasures. Only an object whose presence
//! and hash check passed is read on, as `verify_reads.rs` reads it, so what
//! verify parses or stages is what it checked. An archive or a bundle is
//! never held; a tree or a body is, as the JSON every reader of it parses
//! whole. §FS-verify.2 items 3-4 §FS-append.1 step 4

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

use super::verify_reads::{decoded, header, json, tree, unread, Sound};
use crate::git::bundle_header;
use crate::git::cli as git;
use crate::model::ids::{ObjectId, RecordId};
use crate::model::trees::Tree;
use crate::sources::native::{self, Native};
use crate::store::chain::Erasures;
use crate::store::records::Record;
use crate::store::vault::Vault;
use crate::store::{canonical, checked, objects, Error, Finding};

/// The name an archive's private copy is staged under: never one a tree
/// entry chose, so no name keeps a copy from being staged. §FS-verify.2 item 3
const STAGED: &str = "archive.tar";

/// Objects: presence and hash, each record's policy and body canonical, and
/// each tree's entries inside its record's `objects`. Erased objects are
/// informational. Returns the objects whose check passed. §FS-verify.2 item 3
pub fn check_objects(
    vault: &Vault,
    cut: &[(RecordId, Record)],
    closure: &BTreeMap<ObjectId, RecordId>,
    erasures: &Erasures,
    findings: &mut Vec<Finding>,
) -> Result<Sound, Error> {
    let mut sound = Sound::new();
    for (o, rec) in closure {
        if erasures.targets.contains(o) {
            continue;
        }
        match objects::check(vault, o) {
            Ok(()) => {
                sound.insert(o.clone());
            }
            Err((code, detail)) => findings.push(Finding::new(code, Some(rec), Some(o), detail)),
        }
    }
    for (id, r) in cut {
        // Its policy and body are JSON histor reads as its own, so canonical.
        // §FS-canonical-json.5 §FS-verify.2 item 3
        for (what, o) in [("policy", &r.policy), ("body", &r.body)] {
            let Some(o) = o.as_ref() else {
                continue;
            };
            let Some(bytes) = decoded(vault, &sound, o)? else {
                continue;
            };
            if let Err(d) = canonical::parse(&bytes) {
                let detail = format!("{what}: {d}");
                findings.push(Finding::new(
                    "record_noncanonical",
                    Some(id),
                    Some(o),
                    detail,
                ));
            }
        }
        let Some(tree) = r.tree.as_ref() else {
            continue;
        };
        let Some(bytes) = decoded(vault, &sound, tree)? else {
            continue;
        };
        let parsed = canonical::parse(&bytes).and_then(|v| Tree::from_value(&v));
        match parsed {
            Err(d) => findings.push(Finding::new(
                "record_invalid",
                Some(id),
                Some(tree),
                format!("tree: {d}"),
            )),
            Ok(t) => {
                for o in t
                    .objects()
                    .iter()
                    .filter(|o| r.objects.binary_search(o).is_err())
                {
                    findings.push(Finding::new(
                        "record_invalid",
                        Some(id),
                        Some(o),
                        "a tree entry is missing from objects",
                    ));
                }
            }
        }
    }
    Ok(sound)
}

/// Bundle prerequisites, and commits held at zero distance, whose own oid is
/// the prerequisite of their repository as restore reads it: supplied by
/// another retained bundle, as its tip or a commit its item lists in
/// `carries` below that tip, or by a commit in a supplied `--code-base`;
/// without one they are unchecked. A bundle's header is read without its
/// pack, and a bundle entry with none within the bound restore reads one by
/// is invalid, since restore could not place it. §FS-verify.2 item 3
/// §FS-verify.3 §FS-restore.5 §FS-revisions.5 §DF-bundle-carries
pub fn check_bundles(
    vault: &Vault,
    cut: &[(RecordId, Record)],
    sound: &Sound,
    code_bases: &[PathBuf],
    findings: &mut Vec<Finding>,
) -> Result<(), Error> {
    let mut bundles = Vec::new();
    let mut zero = Vec::new();
    let mut carried: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (id, r) in cut {
        let body = json(vault, sound, r.body.as_ref())?;
        zero.extend(
            held_at_zero(body.as_ref())
                .into_iter()
                .map(|dep| (id.clone(), dep)),
        );
        for (tip, below) in item_carries(body.as_ref()) {
            carried.entry(tip).or_default().extend(below);
        }
        let Some(t) = tree(vault, sound, r.tree.as_ref())? else {
            continue;
        };
        for e in t.entries.iter().filter(|e| e.kind == "bundle") {
            let Some(o) = e.object.as_ref().filter(|o| sound.contains(o)) else {
                continue;
            };
            match header(vault, o)? {
                Some(h) => bundles.push((id.clone(), o.clone(), h)),
                None => findings.push(Finding::new(
                    "record_invalid",
                    Some(id),
                    Some(o),
                    format!(
                        "a bundle entry with no git bundle header within {} bytes",
                        bundle_header::MAX_HEADER
                    ),
                )),
            }
        }
    }
    // A held bundle supplies its tips and what its keep listed as carried
    // below them. §DF-bundle-carries
    let tips: BTreeSet<String> = bundles
        .iter()
        .flat_map(|(_, _, h)| h.refs.iter().map(|(o, _)| o))
        .flat_map(|o| std::iter::once(o).chain(carried.get(o).into_iter().flatten()))
        .cloned()
        .collect();
    let prerequisites = bundles
        .iter()
        .flat_map(|(id, o, h)| {
            h.prerequisites
                .iter()
                .map(move |p| (id, Some(o), (h.format.to_string(), p.clone()), ""))
        })
        .chain(
            zero.iter()
                .map(|(id, dep)| (id, None, dep.clone(), " (held at zero distance)")),
        );
    for (id, o, (format, p), how) in prerequisites.filter(|(_, _, (_, p), _)| !tips.contains(p)) {
        let dep = format!("git:{format}:{p}{how}");
        if code_bases.is_empty() {
            findings.push(Finding::new(
                "external_dependency_unchecked",
                Some(id),
                o,
                format!("{dep}: no --code-base"),
            ));
            continue;
        }
        let spec = format!("{p}^{{commit}}");
        if !code_bases
            .iter()
            .any(|cb| git::run(cb, &["cat-file", "-e", &spec]).is_ok())
        {
            findings.push(Finding::new(
                "dependency_missing",
                Some(id),
                o,
                format!("{dep} is in no --code-base"),
            ));
        }
    }
    Ok(())
}

/// The commits a record holds at zero distance, as `(format, oid)`: a git
/// item whose base is its own target has no bundle, so its commit is a
/// prerequisite like a bundle base. Read from the record's body when its
/// check passed. §FS-revisions.5 §FS-restore.5
fn held_at_zero(body: Option<&Value>) -> Vec<(String, String)> {
    git_items(body)
        .filter(|i| i["target"].is_string() && i["base"] == i["target"])
        .filter_map(|i| {
            Some((
                i["format"].as_str()?.to_string(),
                i["oid"].as_str()?.to_string(),
            ))
        })
        .collect()
}

/// Each git item's tip oid and the oids its `carries` lists below it, from a
/// record's body when its check passed. §FS-revisions.4 item 5
/// §DF-bundle-carries
fn item_carries(body: Option<&Value>) -> Vec<(String, Vec<String>)> {
    git_items(body)
        .filter_map(|i| {
            let below = i["carries"].as_array()?.iter().filter_map(|c| {
                let oid = c.as_str()?.rsplit(':').next()?;
                Some(oid.to_string())
            });
            Some((i["oid"].as_str()?.to_string(), below.collect()))
        })
        .collect()
}

/// The git items of a body's `details.items`.
fn git_items(body: Option<&Value>) -> impl Iterator<Item = &Value> {
    body.and_then(|b| b["details"]["items"].as_array())
        .into_iter()
        .flatten()
        .filter(|i| i["kind"] == "git")
}

/// Archives: the installed native verifier, run as keep runs it on a private
/// copy staged outside the vault, with the digest the record carries, once
/// per archive and digest. It is looked up first: with none installed nothing
/// is staged and each archive is unchecked, as is one whose copy cannot be
/// staged or for which no verifier found starts. A rejection fails; evidence
/// the verifier does not support adds nothing. §FS-verify.2 item 3 §FS-keep.6
pub fn check_archives(
    vault: &Vault,
    cut: &[(RecordId, Record)],
    sound: &Sound,
    erasures: &Erasures,
    findings: &mut Vec<Finding>,
) -> Result<(), Error> {
    let program = native::installed();
    let mut seen = BTreeSet::new();
    for (id, r) in cut {
        let Some(t) = tree(vault, sound, r.tree.as_ref())? else {
            continue;
        };
        let body = json(vault, sound, r.body.as_ref())?;
        let items = body.as_ref().and_then(|b| b["details"]["items"].as_array());
        let digest = |o: &ObjectId| {
            items?
                .iter()
                .find(|i| i["kind"] == "archive" && i["target"] == o.to_string().as_str())?
                ["digest"]
                .as_str()
        };
        for e in t.entries.iter().filter(|e| e.kind == "archive") {
            let Some(o) = e.object.as_ref().filter(|o| !erasures.targets.contains(o)) else {
                continue;
            };
            let Some(d) = digest(o).filter(|d| seen.insert((o.clone(), d.to_string()))) else {
                continue;
            };
            let mut unchecked = |detail: &str| {
                findings.push(Finding::new(
                    "external_dependency_unchecked",
                    Some(id),
                    Some(o),
                    format!("native verification: {detail}"),
                ));
            };
            let Some(program) = &program else {
                unchecked(native::NOT_INSTALLED);
                continue;
            };
            // Missing or mismatched bytes are already an object finding.
            if !sound.contains(o) {
                continue;
            }
            let mut bytes = checked::open(vault, o).map_err(|(_, d)| unread(o, d))?;
            let parent = std::env::temp_dir();
            let verdict = native::verify_copy(program, &parent, OsStr::new(STAGED), &mut bytes, d);
            // A copy cut short by the vault's side is no staging failure.
            if let Some(why) = bytes.failure() {
                return Err(unread(o, why));
            }
            match verdict {
                Ok(Native::Failed(detail)) => findings.push(Finding::new(
                    "native_verify_failed",
                    Some(id),
                    Some(o),
                    detail,
                )),
                Ok(Native::Unsupported(u)) if u == native::NOT_INSTALLED => unchecked(&u),
                Ok(Native::NotStarted(why)) => unchecked(&why),
                Ok(_) => {}
                Err(e) => unchecked(&format!("its copy could not be staged: {}", e.detail)),
            }
        }
    }
    Ok(())
}

/// Erasures: an intent no completion names is pending and fails; a
/// completed erasure informs, and so do the bytes of its targets still
/// held, as at a home until the owner's decision. §FS-verify.2 item 4
/// §FS-verify.3 §FS-replica.10
pub fn check_erasures(vault: &Vault, erasures: &Erasures, findings: &mut Vec<Finding>) {
    for (intent, targets) in erasures.pending() {
        for t in targets {
            findings.push(Finding::new(
                "erase_pending",
                Some(intent),
                Some(t),
                "erase-intent without erase-complete",
            ));
        }
    }
    let intents: BTreeMap<&RecordId, &Vec<ObjectId>> =
        erasures.intents.iter().map(|(i, t)| (i, t)).collect();
    for (complete, intent) in &erasures.completions {
        for t in intents.get(intent).into_iter().copied().flatten() {
            findings.push(Finding::new("erased", Some(complete), Some(t), "erased"));
            if fs::symlink_metadata(objects::path(vault, t)).is_ok() {
                findings.push(Finding::new(
                    "erased_present",
                    Some(complete),
                    Some(t),
                    "the vault still holds the bytes of an erased target",
                ));
            }
        }
    }
}

/// The epoch's carried targets: each that a record of the chain names is
/// informational `erased`, with the newest record naming it, per the
/// epoch's control record; one the chain's own intent erases is reported
/// with that erasure. §FS-verify.2 item 5 §FS-replica.11 item 5
pub fn check_carried(
    full: &[(RecordId, Record)],
    erasures: &Erasures,
    findings: &mut Vec<Finding>,
) {
    for t in erasures.withheld.iter().filter(|t| !erasures.own(t)) {
        if let Some((id, _)) = full.iter().find(|(_, r)| r.objects.contains(t)) {
            let detail = "erased, per the epoch's control record";
            findings.push(Finding::new("erased", Some(id), Some(t), detail));
        }
    }
}
