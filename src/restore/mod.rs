//! Recovery trees and scope images. A recovery tree is planned in full,
//! every name and byte, before anything is staged; a refusal is found before
//! staging, and staging is published with one no-replace rename.
//! §AR-restore §FS-restore

pub mod image;
mod links;
mod names;
pub mod publish;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use crate::git::bundle_header::{self, Header};
use crate::git::cli::{run as git, run_input as git_input};
use crate::model::ids::ObjectId;
use crate::model::trees::{base64_decode, omission, path_field, Entry, Mode};
use crate::sources::revisions::repo_key;
use crate::store::{canonical, Error};
use crate::trace::{gap, node_kind, top_level, Answer, Body, Loaded, Walk};
use links::Links;

/// One step of materializing a repository: a code base and the commits to
/// fetch from it, or a staged bundle with no commits.
type Step = (PathBuf, Vec<String>);

/// What restore was asked for besides the selector.
pub struct Options<'a> {
    pub code_bases: &'a [PathBuf],
    pub allow_partial: bool,
}

/// What a published recovery tree holds.
pub struct Exported {
    pub gaps: Vec<Value>,
    /// Some bundle needed a supplied code base.
    pub dependent: bool,
}

enum Content {
    Object(ObjectId),
    Link(Vec<u8>),
    Dir,
}

struct Planned {
    content: Content,
    exec: bool,
}

/// A safe single path component for a harness or repo-key, else `unknown`.
fn key(path: &[u8]) -> String {
    let second = path.split(|b| *b == b'/').nth(1).unwrap_or_default();
    match std::str::from_utf8(second) {
        Ok(s)
            if !s.is_empty()
                && s.len() <= 64
                && s != "."
                && s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) =>
        {
            s.to_string()
        }
        _ => "unknown".to_string(),
    }
}

/// Every component fits a file name. An observation's directory always does
/// (§FS-restore.2 item 7), so one that does not is a name the capture held.
/// §FS-restore.3
fn representable(path: &Path) -> bool {
    path.components()
        .all(|c| c.as_os_str().len() <= names::NAME_MAX)
}

fn rel(prefix: &str, path: &[u8]) -> PathBuf {
    PathBuf::from(prefix).join(OsStr::from_bytes(path))
}

/// What a record's items (`details.items`) deleted from their `head`: each
/// workspace item's target and the deleted path under it.
/// §FS-workspace.2 item 1 §DF-dispose-records-deletions
fn deletions(items: &[&Value]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for item in items {
        let Some(target) = item["target"].as_str() else {
            continue;
        };
        for d in item["deleted"].as_array().into_iter().flatten() {
            let path = match (d["path"].as_str(), d["path_b64"].as_str()) {
                (Some(p), _) => Some(p.as_bytes().to_vec()),
                (None, Some(b)) => base64_decode(b),
                _ => None,
            };
            out.extend(path.map(|p| (target.to_string(), p)));
        }
    }
    out
}

/// The `workspaces` rows of a record's disposals, keyed by path: the commit
/// and the prefix in its tree each workspace item's uncommitted files and
/// deleted paths apply to, named for the recovery-tree directory `dir` gives
/// its target, and the target itself, whole whatever that directory's name.
/// §FS-restore.2 items 2, 5 and 7 §FS-workspace.2 item 3 §DF-restore-workspace-base
fn bases(l: &Loaded<'_>, dir: impl Fn(&str) -> String) -> Vec<(String, Value)> {
    let items = l.details("items");
    let disposals = items.into_iter().filter(|i| i["kind"] == "workspace");
    disposals
        .filter_map(|i| {
            let target = i["target"].as_str()?;
            let path = dir(target);
            let mut row = json!({
                "path": path,
                "record": l.id.to_string(),
                "target": target,
                "repo_key": i["repository"].as_str().map(repo_key),
                "head": i["head"],
            });
            // Where the boundary sits in `head`. §DF-dispose-records-prefix
            let (key, prefix) = match i.get("prefix_b64") {
                Some(b) => ("prefix_b64", b.clone()),
                None => ("prefix", i["prefix"].clone()),
            };
            row[key] = prefix;
            Some((path, row))
        })
        .collect()
}

/// The targets of a record's disposals, its `workspace` items: each observes
/// its boundary whether or not it holds a file of its own.
/// §FS-restore.2 item 2 §DF-disposal-latest
fn disposals(l: &Loaded<'_>) -> Vec<String> {
    let items = l.details("items");
    let disposals = items.into_iter().filter(|i| i["kind"] == "workspace");
    disposals
        .filter_map(|i| Some(i["target"].as_str()?.to_string()))
        .collect()
}

/// The omitted row of a deleted path where it would have been exported.
/// §FS-restore.2 item 5
fn deleted_row(p: &Path) -> Value {
    omission(p.as_os_str().as_bytes(), "deleted")
}

/// The run the evidence ties an entry to: the `run` its capture item records
/// (an archive kept with `--run`), else the run its item's target is
/// `part-of` in the record's relations (a session its accounting names under
/// a run), else null: a root's own files, a workspace or a bundle are no
/// run's. §FS-restore.2 item 5 §DF-restore-run-from-evidence
fn run_of(l: &Loaded<'_>, e: &Entry) -> Value {
    let Some(target) = top_level(&e.path) else {
        return Value::Null;
    };
    let items = l.details("items");
    let recorded = items
        .iter()
        .find(|i| i["target"] == target.as_str())
        .and_then(|i| i["run"].as_str());
    if let Some(run) = recorded {
        return json!(run);
    }
    l.relations
        .iter()
        .filter(|r| r.from == target && r.ty == "part-of" && node_kind(&r.to) == Some("run"))
        .map(|r| &r.to)
        .min()
        .map_or(Value::Null, |r| json!(r))
}

/// Plans, stages and fills the recovery tree in `staged`, an empty directory
/// this restore holds locked. Returns a refusal, with nothing written that
/// survives, when a required object or base is missing and `--allow-partial`
/// is not given. §FS-restore.2 §FS-restore.5 §DF-restore-staging-reclaimed
pub fn tree(
    w: &Walk<'_>,
    answer: &Answer,
    opts: &Options<'_>,
    staged: &Path,
) -> Result<Exported, Error> {
    let mut plan: BTreeMap<PathBuf, Planned> = BTreeMap::new();
    // Keyed by raw path bytes, one row per exported file. §DF-restore-path-b64
    let mut rows: BTreeMap<Vec<u8>, Value> = BTreeMap::new();
    let mut gaps: Vec<Value> = Vec::new();
    let mut omitted: Vec<Value> = Vec::new();
    let mut workspaces: BTreeMap<String, Value> = BTreeMap::new();
    let mut bundles: BTreeMap<String, Vec<(ObjectId, Header, PathBuf)>> = BTreeMap::new();
    let mut at_base: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    // By repo-key, each held tip's oid and the commits its keep listed as
    // carried below it: all present once a bundle with that tip resolves.
    // §FS-restore.5 §DF-bundle-carries
    let mut carried: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
    type Observation<'l, 'r> = (&'l Loaded<'r>, Vec<&'l Entry>, Vec<(String, Vec<u8>)>);
    let mut observations: Vec<Observation<'_, '_>> = Vec::new();
    let mut add = |p: PathBuf, planned: Planned| -> Result<(), Error> {
        if !representable(&p) {
            return Err(Error::new(
                "io_failed",
                format!("unrepresentable name {}", p.display()),
            ));
        }
        let same = match (plan.get(&p).map(|x| &x.content), &planned.content) {
            (None, _) => None,
            (Some(Content::Object(a)), Content::Object(b)) => Some(a == b),
            (Some(Content::Dir), Content::Dir) => Some(true),
            _ => Some(false),
        };
        match same {
            Some(false) => Err(Error::new(
                "io_failed",
                format!("collision at {}", p.display()),
            )),
            Some(true) => Ok(()),
            None => {
                plan.insert(p, planned);
                Ok(())
            }
        }
    };

    for l in w.reached() {
        for (k, format, oid) in l.details("items").into_iter().filter_map(|i| zero(w, i)) {
            at_base
                .entry(k)
                .or_insert((format, BTreeSet::new()))
                .1
                .insert(oid);
        }
        for i in l
            .details("items")
            .into_iter()
            .filter(|i| i["kind"] == "git")
        {
            let (Some(r), Some(oid), Some(cs)) = (
                i["repository"].as_str(),
                i["oid"].as_str(),
                i["carries"].as_array(),
            ) else {
                continue;
            };
            carried
                .entry(repo_key(r))
                .or_default()
                .entry(oid.to_string())
                .or_default()
                .extend(
                    cs.iter()
                        .filter_map(|c| Some(c.as_str()?.rsplit(':').next()?.to_string())),
                );
        }
        // The record's own objects are required like its entries' bytes.
        // §FS-restore.5 §FS-erase.3 item 1 §DF-queried-record-is-reached
        gaps.extend(Walk::own_objects(l).filter_map(|o| w.object_gap(l, o)));
        let mut workspace = Vec::new();
        for e in w.entries(l) {
            if let Some(g) = e.object.as_ref().and_then(|o| w.object_gap(l, o)) {
                gaps.push(g);
                continue;
            }
            let hex = e
                .object
                .as_ref()
                .map(|o| o.hex().to_string())
                .unwrap_or_default();
            // Every kind of §FS-objects.2 item 4 has a place, so no held
            // entry is dropped. §FS-restore.2 item 4 §DF-restore-forge
            let target = match e.kind.as_str() {
                "archive" => Some(PathBuf::from(format!("archives/{hex}.tar"))),
                "forge" => Some(PathBuf::from(format!("forge/{hex}.json"))),
                "prompt" => Some(PathBuf::from(format!("prompts/{hex}.md"))),
                "config" => Some(PathBuf::from(format!("configs/{hex}.json"))),
                "transcript" => Some(PathBuf::from(format!("transcripts/{}/{hex}", key(&e.path)))),
                "bundle" => {
                    let k = key(&e.path);
                    let p = PathBuf::from(format!("bundles/{k}/{hex}.bundle"));
                    let o = e.object.clone().expect("a bundle entry has an object");
                    let h = match w.store {
                        Some(s) => bundle_header::read(s.open_object(&o)?),
                        None => None,
                    };
                    let h = h.ok_or_else(|| {
                        Error::new("io_failed", format!("{o} is not a git bundle"))
                    })?;
                    let list = bundles.entry(k).or_default();
                    if !list.iter().any(|(x, _, _)| *x == o) {
                        list.push((o, h, p.clone()));
                    }
                    Some(p)
                }
                "file" | "symlink" | "directory" => {
                    workspace.push(e);
                    None
                }
                k => unreachable!("a validated tree has no entry kind {k}"),
            };
            if let (Some(p), Some(o)) = (target, &e.object) {
                add(
                    p.clone(),
                    Planned {
                        content: Content::Object(o.clone()),
                        exec: false,
                    },
                )?;
                let row = file_row(&p, o, e, l, &e.path);
                rows.insert(p.into_os_string().into_vec(), row);
            }
        }
        // Each target under its encoded name, or the fallback past 255 bytes.
        // §FS-restore.2 item 7 §DF-restore-long-names
        let prefix = format!("workspace/observations/{}", l.id.hex());
        let under = |t: &str| format!("{prefix}/{}", names::dir(t));
        workspaces.extend(bases(l, under));
        // The directory each `workspaces` row names, empty for a disposal
        // that holds no file of its own. §FS-restore.2 item 2 §DF-disposal-latest
        let disposed = disposals(l);
        for t in &disposed {
            let dir = PathBuf::from(under(t));
            add(
                dir,
                Planned {
                    content: Content::Dir,
                    exec: false,
                },
            )?;
        }
        let links = Links::new(w, &workspace, contained(l))?;
        for e in &workspace {
            let p = names::observed(&prefix, &e.path);
            place(&mut add, &mut rows, &mut omitted, w, l, &links, e, &p)?;
        }
        for (path, reason) in omissions(l) {
            omitted.push(omission(
                names::observed(&prefix, &path).as_os_str().as_bytes(),
                &reason,
            ));
        }
        let gone = deletions(&l.details("items"));
        for (t, d) in &gone {
            omitted.push(deleted_row(
                &PathBuf::from(under(t)).join(OsStr::from_bytes(d)),
            ));
        }
        if !workspace.is_empty() || !gone.is_empty() || !disposed.is_empty() {
            observations.push((l, workspace, gone));
        }
    }

    // workspace/latest only when one latest exists: a disposal is one root with
    // each root it contains, wherever kept. §FS-restore.2 item 2 §DF-disposal-latest
    let folded: BTreeMap<String, String> = observations
        .iter()
        .flat_map(|(l, _, _)| contained(l).into_iter().map(|(r, (ws, _))| (r, ws)))
        .collect();
    let roots: BTreeSet<String> = observations
        .iter()
        .flat_map(|(l, es, gone)| {
            es.iter()
                .filter_map(|e| top_level(&e.path))
                .chain(gone.iter().map(|(t, _)| t.clone()))
                .chain(disposals(l))
        })
        .map(|t| folded.get(&t).cloned().unwrap_or(t))
        .collect();
    match (roots.len(), observations.last()) {
        (0, _) | (_, None) => {
            omitted.push(json!({"path": "workspace/latest", "reason": "no workspace observation"}))
        }
        (1, Some((l, es, gone))) => {
            let fold = contained(l);
            let at = |path: &[u8]| -> Option<PathBuf> {
                let rest = path.splitn(2, |b| *b == b'/').nth(1)?;
                let base = match top_level(path).and_then(|t| fold.get(&t)) {
                    Some((_, under)) => rel("workspace/latest", under),
                    None => PathBuf::from("workspace/latest"),
                };
                Some(base.join(OsStr::from_bytes(rest)))
            };
            // Written even when the latest holds nothing, as a clean
            // worktree's disposal. §FS-restore.2 item 2 §DF-disposal-latest
            let latest = PathBuf::from("workspace/latest");
            add(
                latest,
                Planned {
                    content: Content::Dir,
                    exec: false,
                },
            )?;
            let links = Links::new(w, es, contained(l))?;
            for e in es {
                if let Some(p) = at(&e.path) {
                    place(&mut add, &mut rows, &mut omitted, w, l, &links, e, &p)?;
                }
            }
            // Only the omissions of a target laid out here: a session kept in
            // the same record is none of the latest's. §FS-restore.2 item 5
            let laid: BTreeSet<String> = es
                .iter()
                .filter_map(|e| top_level(&e.path))
                .chain(gone.iter().map(|(t, _)| t.clone()))
                .chain(disposals(l))
                .chain(fold.keys().cloned())
                .collect();
            for (path, reason) in omissions(l) {
                if !top_level(&path).is_some_and(|t| laid.contains(&t)) {
                    continue;
                }
                if let Some(p) = at(&path) {
                    omitted.push(omission(p.as_os_str().as_bytes(), &reason));
                }
            }
            for (_, d) in gone {
                omitted.push(deleted_row(&rel("workspace/latest", d)));
            }
            workspaces.extend(bases(l, |_| "workspace/latest".to_string()));
        }
        _ => omitted.push(json!({"path": "workspace/latest",
                                 "reason": "the latest is ambiguous across roots"})),
    }
    gaps.extend(unheld_query(w, answer));

    // Bundle prerequisites, and commits held at zero distance: in a code base,
    // or carried by another resolving bundle of the repository; a missing base
    // keeps out only what needs it. §FS-restore.5 §DF-bundle-carries
    let mut repos: Vec<Value> = Vec::new();
    let mut materialize: Vec<(String, String, Vec<Step>)> = Vec::new();
    let mut dependent = false;
    let keys: BTreeSet<&String> = bundles.keys().chain(at_base.keys()).collect();
    for k in keys {
        let list = bundles.get(k).map_or(&[][..], Vec::as_slice);
        let held = at_base.get(k);
        let prereqs: BTreeSet<String> = list
            .iter()
            .flat_map(|(_, h, _)| h.prerequisites.iter().cloned())
            .chain(held.into_iter().flat_map(|(_, o)| o.iter().cloned()))
            .collect();
        let mut found: BTreeMap<String, Option<PathBuf>> = BTreeMap::new();
        let mut locate = |p: &str| -> Option<PathBuf> {
            found
                .entry(p.to_string())
                .or_insert_with(|| {
                    let spec = format!("{p}^{{commit}}");
                    opts.code_bases
                        .iter()
                        .find(|cb| git(cb, &["cat-file", "-e", &spec]).is_ok())
                        .cloned()
                })
                .clone()
        };
        // The bundles that resolve, to a fixed point: each prerequisite in a
        // code base or carried by a bundle already resolved, as its tip or
        // listed in `carries` below that tip.
        let below = carried.get(k.as_str());
        let mut usable = vec![false; list.len()];
        let mut tips: BTreeSet<&str> = BTreeSet::new();
        let mut grew = true;
        while grew {
            grew = false;
            for (i, (_, h, _)) in list.iter().enumerate() {
                if !usable[i]
                    && h.prerequisites
                        .iter()
                        .all(|p| tips.contains(p.as_str()) || locate(p).is_some())
                {
                    usable[i] = true;
                    for (o, _) in &h.refs {
                        tips.insert(o.as_str());
                        let under = below.and_then(|b| b.get(o.as_str()));
                        tips.extend(under.into_iter().flatten().map(String::as_str));
                    }
                    grew = true;
                }
            }
        }
        // Fetched: the bases of resolved bundles and the zero-distance commits
        // a code base holds. Missing: whatever else no resolved tip supplies.
        let needed = list
            .iter()
            .zip(&usable)
            .flat_map(|((_, h, _), u)| h.prerequisites.iter().map(move |p| (p, *u)))
            .chain(
                held.into_iter()
                    .flat_map(|(_, o)| o.iter().map(|p| (p, true))),
            );
        let mut fetch: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
        let mut missing = BTreeSet::new();
        for (p, fetched) in needed.filter(|(p, _)| !tips.contains(p.as_str())) {
            match (locate(p), fetched) {
                (Some(cb), true) => {
                    fetch.entry(cb).or_default().insert(p.clone());
                }
                (Some(_), false) => {}
                (None, _) => {
                    missing.insert(p.clone());
                }
            }
        }
        let format = list
            .first()
            .map(|(_, h, _)| h.format)
            .or(held.map(|(f, _)| f.as_str()))
            .unwrap_or("sha1");
        for p in &missing {
            let detail = format!("prerequisite git:{format}:{p} is in no supplied --code-base");
            let needs = list
                .iter()
                .zip(&usable)
                .filter(|((_, h, _), u)| !**u && h.prerequisites.contains(p))
                .map(|((o, _, _), _)| o.to_string())
                .chain(
                    held.filter(|(_, o)| o.contains(p))
                        .map(|_| format!("git:{format}:{p}")),
                );
            for subject in needs {
                gaps.push(gap(&subject, "missing_required", &detail, Value::Null));
            }
        }
        dependent |= !fetch.is_empty();
        let mut bases: Vec<Step> = fetch
            .into_iter()
            .map(|(cb, o)| (cb, o.into_iter().collect()))
            .collect();
        bases.extend(
            list.iter()
                .zip(&usable)
                .filter(|(_, u)| **u)
                .map(|((_, _, p), _)| (p.clone(), Vec::new())),
        );
        let ok = !bases.is_empty();
        repos.push(json!({
            "repo_key": k,
            "bundles": list.iter().map(|(o, _, _)| o.to_string()).collect::<Vec<_>>(),
            "prerequisites": prereqs.iter().map(|p| format!("git:{format}:{p}")).collect::<Vec<_>>(),
            "materialized": ok,
        }));
        if ok {
            materialize.push((k.clone(), format.to_string(), bases));
        }
    }

    // A corrupt object refuses as the corruption it is. §FS-restore.5
    if let (false, Some(first)) = (opts.allow_partial, gaps.first()) {
        let code = match first["code"].as_str() {
            Some("object_mismatch") => "object_mismatch",
            _ => "bytes_missing",
        };
        return Err(Error::new(
            code,
            format!(
                "{}: {} (--allow-partial exports the rest)",
                first["subject"].as_str().unwrap_or_default(),
                first["detail"].as_str().unwrap_or_default()
            ),
        ));
    }

    // Stage: every planned file, then the repositories, then the manifests.
    for (p, planned) in &plan {
        write_one(w, staged, p, planned)?;
    }
    for (k, format, steps) in &materialize {
        materialize_repo(staged, k, format, steps)?;
    }
    let scope = answer.value["scope"].clone();
    let head = answer.value["head"].clone();
    gaps.sort_by_key(|g| canonical::to_bytes(g).unwrap_or_default());
    gaps.dedup();
    let restored: Vec<PathBuf> = materialize
        .iter()
        .map(|(k, _, _)| staged.join("repo").join(k))
        .collect();
    let mut listed = gaps.clone();
    listed.extend(code_unheld(w, answer, &gaps, &restored));
    listed.sort_by_key(|g| canonical::to_bytes(g).unwrap_or_default());
    let manifest = json!({
        "schema": "histor.restore.v1",
        "scope": scope,
        "head": head,
        "query": answer.value["query"],
        "files": rows.into_values().collect::<Vec<_>>(),
        "omitted": omitted,
        "gaps": listed,
        "repositories": repos,
        "workspaces": workspaces.into_values().collect::<Vec<_>>(),
    });
    write_doc(staged, "manifest.json", &manifest)?;
    write_doc(staged, "BUILD.json", &build(w, answer))?;
    Ok(Exported { gaps, dependent })
}

/// Whether a reached record lists `target` as a `held` or `held_dependent`
/// item, or as a commit such an item's bundle carries. §FS-restore.5
/// §FS-restore.1 item 3 §DF-bundle-carries
fn held(w: &Walk<'_>, target: &str) -> bool {
    let holds = |i: &&Value| {
        let names = i["target"] == target
            || i["carries"]
                .as_array()
                .is_some_and(|cs| cs.iter().any(|c| c == target));
        names && crate::trace::is_held(i)
    };
    w.reached().any(|l| l.details("items").iter().any(holds))
}

/// The gap for a revision the query names that no reached record holds as
/// a `held` or `held_dependent` item, such as one that was only linked: its
/// bytes are missing. §FS-restore.5 §DF-unheld-revision-restore
fn unheld_query(w: &Walk<'_>, answer: &Answer) -> Option<Value> {
    let target = answer.value["query"]["id"].as_str()?;
    if node_kind(target) != Some("revision") {
        return None;
    }
    (!held(w, target)).then(|| {
        gap(
            target,
            "missing_required",
            "no record holds its bytes",
            Value::Null,
        )
    })
}

/// The `code_unheld` gaps: each code id `BUILD.json` lists that no reached
/// record holds, no restored repository contains and no other gap names, such
/// as a landed commit a pull request only names. They never refuse.
/// §FS-restore.5 §DF-restore-code-gaps
fn code_unheld(w: &Walk<'_>, answer: &Answer, gaps: &[Value], restored: &[PathBuf]) -> Vec<Value> {
    let named: BTreeSet<&str> = gaps.iter().filter_map(|g| g["subject"].as_str()).collect();
    let open: Vec<(&str, &str)> = code(answer)
        .into_iter()
        .filter_map(Value::as_str)
        .filter(|id| !named.contains(id) && !held(w, id))
        .filter_map(|id| Some((id, id.strip_prefix("git:")?.split_once(':')?.1)))
        .collect();
    if open.is_empty() {
        return Vec::new();
    }
    let input: String = open.iter().map(|(_, o)| format!("{o}\n")).collect();
    let found: BTreeSet<String> = restored
        .iter()
        .filter_map(|d| {
            git_input(
                d,
                &["cat-file", "--batch-check=%(objectname)"],
                input.as_bytes(),
            )
            .ok()
        })
        .flat_map(|out| {
            let text = String::from_utf8_lossy(&out).into_owned();
            text.lines()
                .filter(|l| !l.ends_with(" missing"))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    open.into_iter()
        .filter(|(_, o)| !found.contains(*o))
        .map(|(id, _)| {
            let detail = "no reached record holds it and no restored repository contains it";
            gap(id, "code_unheld", detail, Value::Null)
        })
        .collect()
}

/// A git item of the answer held at zero distance, whose base is its own
/// target, as `(repo-key, format, oid)`: it holds no bundle, so its commit
/// is a prerequisite of its repo-key. A tag's base is its commit, never
/// itself, and its bundle is its delta. §FS-revisions.5 §FS-restore.5
fn zero(w: &Walk<'_>, item: &Value) -> Option<(String, String, String)> {
    let target = item["target"].as_str()?;
    if item["kind"] != "git" || item["base"].as_str() != Some(target) {
        return None;
    }
    w.component.contains(target).then_some((
        repo_key(item["repository"].as_str()?),
        item["format"].as_str()?.to_string(),
        item["oid"].as_str()?.to_string(),
    ))
}

/// The roots a disposal contains, by target: the disposal's workspace target
/// and the root's path under its boundary. The `workspace` item names its
/// boundary and roots, each root item its path. §FS-keep.9 item 4
/// §FS-restore.2 item 2 §DF-disposal-latest
fn contained(l: &Loaded<'_>) -> BTreeMap<String, (String, Vec<u8>)> {
    let items = l.details("items");
    let mut out = BTreeMap::new();
    for ws in items.iter().filter(|i| i["kind"] == "workspace") {
        let (Some(target), Some(boundary)) = (ws["target"].as_str(), ws["boundary"].as_str())
        else {
            continue;
        };
        for root in ws["roots"].as_array().into_iter().flatten() {
            let Some(path) = items
                .iter()
                .find(|i| i["target"] == *root)
                .and_then(|i| i["path"].as_str())
            else {
                continue;
            };
            let Ok(under) = Path::new(path).strip_prefix(boundary) else {
                continue;
            };
            let normal = under
                .components()
                .all(|c| matches!(c, Component::Normal(_)));
            if let (true, false, Some(r)) = (normal, under.as_os_str().is_empty(), root.as_str()) {
                out.insert(
                    r.to_string(),
                    (target.to_string(), under.as_os_str().as_bytes().to_vec()),
                );
            }
        }
    }
    out
}

/// A capture's own omissions, `{path|path_b64, reason}` in its event body,
/// as tree paths. §FS-objects.3
fn omissions(l: &Loaded<'_>) -> Vec<(Vec<u8>, String)> {
    let Body::Ok(b) = &l.body else {
        return Vec::new();
    };
    let rows = b.get("omitted").and_then(Value::as_array);
    rows.into_iter()
        .flatten()
        .filter_map(|r| {
            let path = match (r["path"].as_str(), r["path_b64"].as_str()) {
                (Some(p), _) => p.as_bytes().to_vec(),
                (None, Some(b)) => base64_decode(b)?,
                _ => return None,
            };
            Some((path, r["reason"].as_str()?.to_string()))
        })
        .collect()
}

/// Places one workspace entry: a directory, a symlink or a file. An unsafe
/// symlink is never written: it becomes an omitted row `{path|path_b64,
/// reason: "unsafe_symlink", link|link_b64}` and the export continues;
/// `links` judges it. §FS-restore.3 §DF-restore-unsafe-symlinks
#[allow(clippy::too_many_arguments)]
fn place(
    add: &mut impl FnMut(PathBuf, Planned) -> Result<(), Error>,
    rows: &mut BTreeMap<Vec<u8>, Value>,
    omitted: &mut Vec<Value>,
    w: &Walk<'_>,
    l: &Loaded<'_>,
    links: &Links,
    e: &Entry,
    p: &Path,
) -> Result<(), Error> {
    let Some(o) = &e.object else {
        return add(
            p.to_path_buf(),
            Planned {
                content: Content::Dir,
                exec: false,
            },
        );
    };
    if e.mode == Mode::Symlink {
        let target = w
            .store
            .map(|s| s.object(o))
            .transpose()?
            .unwrap_or_default();
        if !links.safe(&e.path, &target) {
            let mut row = omission(p.as_os_str().as_bytes(), "unsafe_symlink");
            let (k, v) = path_field(&target);
            let k = if k == "path" { "link" } else { "link_b64" };
            row[k] = json!(v);
            omitted.push(row);
            return Ok(());
        }
        add(
            p.to_path_buf(),
            Planned {
                content: Content::Link(target),
                exec: false,
            },
        )?;
    } else {
        let exec = e.mode == Mode::Executable;
        add(
            p.to_path_buf(),
            Planned {
                content: Content::Object(o.clone()),
                exec,
            },
        )?;
    }
    rows.insert(
        p.as_os_str().as_bytes().to_vec(),
        file_row(p, o, e, l, &e.path),
    );
    Ok(())
}

/// A manifest row: file, source identity, run, harness, original path; the
/// recovery-tree path in `path`, or `path_b64` when it is not valid UTF-8.
/// §FS-restore.2 item 5 §DF-restore-path-b64
fn file_row(p: &Path, o: &ObjectId, e: &Entry, l: &Loaded<'_>, original: &[u8]) -> Value {
    let (pk, pv) = path_field(p.as_os_str().as_bytes());
    let (k, v) = path_field(original);
    let harness = if e.kind == "transcript" {
        json!(key(&e.path))
    } else {
        Value::Null
    };
    let mut row = json!({
        "object": o.to_string(),
        "bytes": canonical::decimal(e.bytes),
        "kind": e.kind,
        "mode": e.mode.as_str(),
        "record": l.id.to_string(),
        "source": l.source(),
        "run": run_of(l, e),
        "harness": harness,
        "original_path": {k: v},
    });
    row[pk] = json!(pv);
    row
}

fn write_one(w: &Walk<'_>, staged: &Path, p: &Path, planned: &Planned) -> Result<(), Error> {
    let full = staged.join(p);
    let parent = full.parent().unwrap_or(staged);
    fs::create_dir_all(parent).map_err(|e| Error::io("stage", e))?;
    match &planned.content {
        Content::Dir => fs::create_dir_all(&full).map_err(|e| Error::io("stage", e)),
        Content::Link(target) => std::os::unix::fs::symlink(OsStr::from_bytes(target), &full)
            .map_err(|e| Error::io("stage symlink", e)),
        Content::Object(o) => {
            let store = w
                .store
                .ok_or_else(|| Error::new("bytes_missing", "no store"))?;
            // Checked, then decoded through one fixed buffer. §FS-append.1 step 4
            let mut bytes = store.open_object(o)?;
            // As git checks a file out: 0666 or 0777 under the umask. §DF-git-modes
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(if planned.exec { 0o777 } else { 0o666 })
                .open(&full)
                .map_err(|e| Error::io("stage", e))?;
            io::copy(&mut bytes, &mut f).map_err(|e| Error::io("stage", e))?;
            f.sync_all().map_err(|e| Error::io("fsync", e))
        }
    }
}

fn write_doc(staged: &Path, name: &str, v: &Value) -> Result<(), Error> {
    let bytes = canonical::to_bytes(v).map_err(|d| Error::new("io_failed", d))?;
    let mut f = fs::File::create(staged.join(name)).map_err(|e| Error::io("stage", e))?;
    f.write_all(&bytes).map_err(|e| Error::io("stage", e))?;
    f.sync_all().map_err(|e| Error::io("fsync", e))
}

/// `repo/<repo-key>/`: a fresh repository of the key's object format holding
/// the commits fetched from the code bases, each named `refs/bases/<oid>`,
/// then every bundle of the key unbundled, until no bundle is left or none
/// can proceed. §FS-restore.5
/// A shallow code base supplies each base it holds: `--update-shallow` lets
/// git write the ref and mark the new repository shallow at that base, where
/// a plain fetch drops the ref and leaves the base unconnected.
/// §DF-shallow-code-base
fn materialize_repo(staged: &Path, k: &str, format: &str, steps: &[Step]) -> Result<(), Error> {
    let fail = |d: String| Error::new("io_failed", format!("repo/{k}: {d}"));
    // Git runs inside the new repository, so a bundle's path must not be
    // relative to the caller's directory, as `--to out` makes it.
    let staged = &std::path::absolute(staged).map_err(|e| Error::io("stage", e))?;
    let dir = staged.join("repo").join(k);
    fs::create_dir_all(&dir).map_err(|e| Error::io("stage", e))?;
    let bundles: Vec<&PathBuf> = steps
        .iter()
        .filter(|(_, o)| o.is_empty())
        .map(|(p, _)| p)
        .collect();
    git(&dir, &["init", "-q", &format!("--object-format={format}")]).map_err(fail)?;
    for (cb, oids) in steps.iter().filter(|(_, o)| !o.is_empty()) {
        let cb = cb.canonicalize().map_err(|e| fail(e.to_string()))?;
        let mut args = vec![
            "fetch",
            "-q",
            "--update-shallow",
            "--no-tags",
            "--no-write-fetch-head",
        ];
        let cb = cb.to_string_lossy().into_owned();
        args.push(&cb);
        let specs: Vec<String> = oids.iter().map(|o| format!("{o}:refs/bases/{o}")).collect();
        args.extend(specs.iter().map(String::as_str));
        git(&dir, &args).map_err(fail)?;
    }
    let mut left: Vec<PathBuf> = bundles.iter().map(|p| staged.join(p)).collect();
    while !left.is_empty() {
        let before = left.len();
        let mut rest = Vec::new();
        for b in left {
            let path = b.to_string_lossy().into_owned();
            if git(&dir, &["bundle", "verify", "-q", &path]).is_err() {
                rest.push(b);
                continue;
            }
            let out = git(&dir, &["bundle", "unbundle", &path]).map_err(fail)?;
            let tag: String = b
                .file_stem()
                .map(|s| s.to_string_lossy().chars().take(12).collect())
                .unwrap_or_default();
            for line in String::from_utf8_lossy(&out).lines() {
                let Some((oid, name)) = line.split_once(' ') else {
                    continue;
                };
                let name = name.strip_prefix("refs/").unwrap_or(name);
                let r = format!("refs/bundles/{tag}/{name}");
                git(&dir, &["update-ref", &r, oid]).map_err(fail)?;
            }
        }
        if rest.len() == before {
            return Err(fail("a bundle's prerequisites are missing".into()));
        }
        left = rest;
    }
    Ok(())
}

/// The code ids `BUILD.json` lists: the id of every revision node.
/// §FS-restore.2 item 6
fn code(answer: &Answer) -> Vec<&Value> {
    answer.value["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["kind"] == "revision")
        .map(|n| &n["id"])
        .collect()
}

/// `BUILD.json`: build and source ids, adapters, models, code ids and the
/// instruction-file observations. §FS-restore.2 items 3 and 6
fn build(w: &Walk<'_>, answer: &Answer) -> Value {
    let mut sources: BTreeMap<Vec<u8>, Value> = BTreeMap::new();
    let mut adapters: BTreeSet<String> = BTreeSet::new();
    let mut instructions: BTreeMap<Vec<u8>, Value> = BTreeMap::new();
    for l in w.reached() {
        let s = l.source();
        if !s.is_null() {
            if let Some(a) = s.get("adapter_version").and_then(Value::as_str) {
                adapters.insert(a.to_string());
            }
            sources.insert(canonical::to_bytes(&s).unwrap_or_default(), s);
        }
        for i in l.details("instruction_files") {
            instructions.insert(canonical::to_bytes(i).unwrap_or_default(), i.clone());
        }
    }
    let code = code(answer);
    json!({
        "schema": "histor.build.v1",
        "histor": env!("CARGO_PKG_VERSION"),
        "scope": answer.value["scope"],
        "head": answer.value["head"],
        "sources": sources.into_values().collect::<Vec<_>>(),
        "adapters": adapters,
        "models": answer.value["models"],
        "code": code,
        "instruction_files": instructions.into_values().collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// §FS-restore.2 item 5: a deleted path is omitted where it would be exported.
    fn deletions_name_their_workspace_and_path() {
        let item = json!({"target": "workspace:%2Fw", "deleted": [{"path": "x.txt"}, {"path_b64": "Yf8"}]});
        let got = deletions(&[&item, &json!({"target": "git:sha1:00"})]);
        let ws = "workspace:%2Fw".to_string();
        assert_eq!(
            got,
            vec![(ws.clone(), b"x.txt".to_vec()), (ws, b"a\xff".to_vec())]
        );
        let row = deleted_row(&rel("workspace/latest", b"a\xff"));
        assert_eq!(
            row,
            json!({"path_b64": "d29ya3NwYWNlL2xhdGVzdC9h/w", "reason": "deleted"})
        );
    }

    #[test]
    fn keys_are_safe_components() {
        assert_eq!(key(b"rhei:o%2Fr/claude-code/x"), "claude-code");
        assert_eq!(key(b"t/../x"), "unknown");
        assert_eq!(key(b"t"), "unknown");
    }
}
