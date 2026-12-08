//! Verify's object and erasure checks: presence and hash, trees, bundle
//! dependencies, native archives and erasures. Every object is read through
//! `objects::open`'s one buffer: an archive or a bundle is never held, and a
//! tree or a body only as its decoded JSON. §FS-verify.2 items 3-4
//! §FS-append.1 step 4

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use serde_json::Value;

use crate::git::{bundle_header, cli as git};
use crate::model::ids::{ObjectId, RecordId};
use crate::model::trees::Tree;
use crate::sources::native::{self, Native};
use crate::store::chain::Erasures;
use crate::store::records::Record;
use crate::store::vault::Vault;
use crate::store::{canonical, objects, Finding};

/// An object's checked bytes, decoded through one fixed buffer rather than
/// read as a whole frame and then a whole copy. §FS-append.1 step 4
fn decoded(vault: &Vault, id: &ObjectId) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    objects::open(vault, id).ok()?.read_to_end(&mut out).ok()?;
    Some(out)
}

/// An object's checked bytes as canonical JSON.
fn json(vault: &Vault, id: &ObjectId) -> Option<Value> {
    decoded(vault, id).and_then(|b| canonical::parse(&b).ok())
}

/// Objects: presence and hash, and each tree's entries inside its record's
/// `objects`. Erased objects are informational. §FS-verify.2 item 3
pub fn check_objects(
    vault: &Vault,
    cut: &[(RecordId, Record)],
    closure: &BTreeMap<ObjectId, RecordId>,
    erasures: &Erasures,
    findings: &mut Vec<Finding>,
) {
    for (o, rec) in closure {
        if erasures.targets.contains(o) {
            continue;
        }
        if let Err((code, detail)) = objects::check(vault, o) {
            findings.push(Finding::new(code, Some(rec), Some(o), detail));
        }
    }
    for (id, r) in cut {
        let Some(tree) = r
            .tree
            .as_ref()
            .filter(|t| closure.contains_key(t) && !erasures.targets.contains(t))
        else {
            continue;
        };
        let Some(bytes) = decoded(vault, tree) else {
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
}

/// Bundle prerequisites, and commits held at zero distance, whose own oid is
/// the prerequisite of their repository as restore reads it: a tip of another
/// retained bundle, or a commit in a supplied `--code-base`; without one they
/// are unchecked. A bundle's header is read without its pack.
/// §FS-verify.2 item 3 §FS-verify.3 §FS-restore.5 §FS-revisions.5
pub fn check_bundles(
    vault: &Vault,
    cut: &[(RecordId, Record)],
    closure: &BTreeMap<ObjectId, RecordId>,
    erasures: &Erasures,
    code_bases: &[PathBuf],
    findings: &mut Vec<Finding>,
) {
    let mut bundles = Vec::new();
    let mut zero = Vec::new();
    for (id, r) in cut {
        zero.extend(
            held_at_zero(vault, r, closure, erasures)
                .into_iter()
                .map(|dep| (id.clone(), dep)),
        );
        let Some(t) = r
            .tree
            .as_ref()
            .filter(|t| closure.contains_key(t))
            .and_then(|t| json(vault, t))
            .and_then(|v| Tree::from_value(&v).ok())
        else {
            continue;
        };
        for e in t.entries.iter().filter(|e| e.kind == "bundle") {
            let Some(o) = e.object.as_ref().filter(|o| !erasures.targets.contains(o)) else {
                continue;
            };
            if let Some(h) = objects::open(vault, o).ok().and_then(bundle_header::read) {
                bundles.push((id.clone(), o.clone(), h));
            }
        }
    }
    let tips: BTreeSet<String> = bundles
        .iter()
        .flat_map(|(_, _, h)| h.refs.iter().map(|(o, _)| o.clone()))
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
}

/// The commits a record holds at zero distance, as `(format, oid)`: a git
/// item whose base is its own target has no bundle, so its commit is a
/// prerequisite like a bundle base. Read from the record's body when the
/// closure covers it. §FS-revisions.5 §FS-restore.5
fn held_at_zero(
    vault: &Vault,
    r: &Record,
    closure: &BTreeMap<ObjectId, RecordId>,
    erasures: &Erasures,
) -> Vec<(String, String)> {
    let Some(body) = r
        .body
        .as_ref()
        .filter(|b| closure.contains_key(b) && !erasures.targets.contains(b))
        .and_then(|b| json(vault, b))
    else {
        return Vec::new();
    };
    body["details"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["kind"] == "git" && i["target"].is_string() && i["base"] == i["target"])
        .filter_map(|i| {
            Some((
                i["format"].as_str()?.to_string(),
                i["oid"].as_str()?.to_string(),
            ))
        })
        .collect()
}

/// Archives: the installed native verifier, run as keep runs it on a private
/// copy staged outside the vault, with the digest the record carries, once
/// per archive and digest. It is looked up first: with none installed nothing
/// is staged and each archive is unchecked. A rejection fails; evidence the
/// verifier does not support adds nothing. §FS-verify.2 item 3 §FS-keep.6
pub fn check_archives(
    vault: &Vault,
    cut: &[(RecordId, Record)],
    closure: &BTreeMap<ObjectId, RecordId>,
    erasures: &Erasures,
    findings: &mut Vec<Finding>,
) {
    let program = native::installed();
    let mut seen = BTreeSet::new();
    for (id, r) in cut {
        let Some(t) = r
            .tree
            .as_ref()
            .filter(|t| closure.contains_key(t))
            .and_then(|t| json(vault, t))
            .and_then(|v| Tree::from_value(&v).ok())
        else {
            continue;
        };
        let body = r.body.as_ref().and_then(|b| json(vault, b));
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
            let Some(program) = &program else {
                findings.push(Finding::new(
                    "external_dependency_unchecked",
                    Some(id),
                    Some(o),
                    format!("native verification: {}", native::NOT_INSTALLED),
                ));
                continue;
            };
            // Missing or mismatched bytes are already an object finding.
            let Ok(mut bytes) = objects::open(vault, o) else {
                continue;
            };
            let name = e.path.rsplit(|&b| b == b'/').next().unwrap_or_default();
            let name = OsStr::from_bytes(name);
            let parent = std::env::temp_dir();
            if let Ok(Native::Failed(detail)) =
                native::verify_copy(program, &parent, name, &mut bytes, d)
            {
                findings.push(Finding::new(
                    "native_verify_failed",
                    Some(id),
                    Some(o),
                    detail,
                ));
            }
        }
    }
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
