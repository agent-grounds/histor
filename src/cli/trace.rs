//! `histor trace SELECTOR [--repo DIR|REPO-ID] [--rev GIT-ID]
//! [--code-base REPO]... [--at RECORD] [--models] [--require-complete]
//! [--format text|json|pr]`. §FS-trace
//!
//! The reader flags `--line`, `--work`, `--pr` and `--message` select one
//! entity as the positional selector would; two of them, or one with a
//! positional selector, is exit 2. §FS-identifiers.6

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::{
    ambiguous_in, at_record, code_bases, cut, option_value, parse_selector, resolve_read, ErrorEnv,
    Format, Global, Outcome, Target,
};
use crate::git::blame::{self, Refused, RESOLVER};
use crate::git::bundle_header;
use crate::git::cli::run as git;
use crate::model::ids::{match_prefix, Match, ObjectId, RecordId};
use crate::model::policy::ScopeFile;
use crate::model::selectors::{self, ForgeKind, HexRef, Selector};
use crate::sources::revisions::repo_key;
use crate::store::{canonical, Store};
use crate::trace::{self, render, Query, Walk};

const OP: &str = "trace";

#[derive(clap::Args, Debug)]
#[command(group = clap::ArgGroup::new("entity").required(true).multiple(false)
    .args(["selector", "line", "work", "pr", "message"]))]
pub struct Args {
    /// What to trace: a git id, work, pull request, rhei root, session or other selector.
    // §FS-cli.8 item 2
    #[arg(value_name = "SELECTOR")]
    pub selector: Option<String>,
    /// A readable checkout or a logical repository id.
    #[arg(long, value_name = "DIR|REPO-ID")]
    pub repo: Option<String>,
    /// The revision a line or path query resolves at.
    #[arg(long, value_name = "GIT-ID")]
    pub rev: Option<String>,
    /// A repository holding the base of a thin held bundle.
    #[arg(long, value_name = "REPO")]
    pub code_base: Vec<PathBuf>,
    /// Answer from the chain prefix through this record.
    #[arg(long, value_name = "RECORD")]
    pub at: Option<String>,
    /// Expand the model rows in text.
    #[arg(long)]
    pub models: bool,
    /// Exit 3 for a partial answer and 4 for no record.
    #[arg(long)]
    pub require_complete: bool,
    /// Lines to blame in the checkout and trace, as `line:` names them.
    #[arg(long, value_name = "PATH:START[-END]")]
    pub line: Option<String>,
    /// A work to trace, `histor:v1:<32 hex>`.
    #[arg(long, value_name = "W")]
    pub work: Option<String>,
    /// A pull request to trace, as `pr:` names it, with or without the prefix.
    #[arg(long, value_name = "PR")]
    pub pr: Option<String>,
    /// A sent message to trace, `mail:<account>/<message-id>`.
    #[arg(long, value_name = "MESSAGE-ID")]
    pub message: Option<String>,
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match trace(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

/// The one selector text, from the positional or a reader flag.
fn selector_text(a: &Args) -> Result<String, ErrorEnv> {
    let prefixed = |s: &str, p: &str| {
        if s.starts_with(p) {
            s.to_string()
        } else {
            format!("{p}{s}")
        }
    };
    Ok(match (&a.selector, &a.line, &a.work, &a.pr, &a.message) {
        (Some(s), ..) => s.clone(),
        (_, Some(l), ..) => prefixed(l, "line:"),
        (_, _, Some(w), ..) => w.clone(),
        (_, _, _, Some(p), _) => prefixed(p, "pr:"),
        (.., Some(m)) if m.starts_with("mail:") => m.clone(),
        _ => {
            return Err(ErrorEnv::new(
                OP,
                "selector_invalid",
                "--message takes mail:<account>/<message-id>",
            ))
        }
    })
}

/// A readable checkout: `--repo DIR`, or the current directory's.
fn checkout(repo: Option<&str>) -> Option<PathBuf> {
    let dir = match repo {
        Some(r) => PathBuf::from(r),
        None => PathBuf::from("."),
    };
    if !dir.is_dir() {
        return None;
    }
    let top = crate::git::cli::run(&dir, &["rev-parse", "--show-toplevel"]).ok()?;
    Some(PathBuf::from(String::from_utf8_lossy(&top).trim()))
}

/// The hex digits and format a git selector names.
fn git_parts(sel: &Selector) -> Option<(Option<&'static str>, String)> {
    match sel {
        Selector::Git { format, hex } => Some((format.map(|f| f.name()), hex.clone())),
        Selector::BareHex(h) => Some((None, h.clone())),
        _ => None,
    }
}

/// What the query resolves to before any scope is chosen: the parsed
/// selector and, for a line query, the blamed revisions.
pub(super) struct Pre {
    sel: Selector,
    query: Query,
    checkout: Option<PathBuf>,
    /// A line query by logical repository id: the `--rev` to blame in the
    /// held bytes once a vault is chosen. §FS-trace.10 item 3
    held: Option<(Option<&'static str>, String)>,
    code_bases: Vec<PathBuf>,
    /// The stderr note of a line blamed at the checkout's `HEAD` whose file
    /// differs from it; never part of the answer. §FS-trace.10 item 3
    note: Option<String>,
}

/// The resolver could not answer: a coverage row and a gap. The revision the
/// line resolves at seeds the walk, so a held revision is still an answer.
/// §FS-trace.5 §FS-trace.10 item 3 §FS-trace.2 item 2 §DF-held-blame
fn unsupported(q: &mut Query, revision: Option<String>, reason: &str) {
    q.seeds = revision.iter().cloned().collect();
    q.revision = revision;
    q.coverage.push(json!({
        "subject": q.id, "profile": null, "source": RESOLVER, "state": "unsupported",
        "reason": reason, "evidence": null,
    }));
    q.gaps.push(trace::gap(
        &q.id,
        "unsupported",
        "the git-blame-v1 resolver could not answer",
        Value::Null,
    ));
}

fn refused(r: Refused) -> ErrorEnv {
    match r {
        Refused::Path(d) => ErrorEnv::new(OP, "path_missing", d),
        Refused::Range(d) | Refused::Revision(d) => ErrorEnv::new(OP, "selector_invalid", d),
        Refused::Unsupported(d) => ErrorEnv::new(OP, "source_unavailable", d),
    }
}

/// Blame runs as `(start, end, revision)` in canonical selector form.
/// §FS-trace.5 §DF-line-blame-runs
fn blame_runs(format: &str, runs: Vec<blame::Run>) -> Vec<(u32, u32, String)> {
    runs.into_iter()
        .map(|r| (r.start, r.end, format!("git:{format}:{}", r.commit)))
        .collect()
}

/// What a line query resolved before a vault is chosen: the checkout it
/// blamed in, or the revision to blame in the held bytes.
type Line = (Option<PathBuf>, Option<(Option<&'static str>, String)>);

/// A line query blames in a readable checkout at `--rev` or its `HEAD`; a
/// logical repository id defers the blame to the held bytes.
/// §FS-trace.10 item 3 §FS-trace.8 item 3
fn line_query(
    repo: Option<&str>,
    rev: Option<&str>,
    sel: &Selector,
    q: &mut Query,
) -> Result<Line, ErrorEnv> {
    let Selector::Line { path, start, end } = sel else {
        return Ok((None, None));
    };
    let path = path.join("/");
    q.lines = Some((*start, *end));
    q.path = Some(path.clone());
    let co = checkout(repo);
    if co.is_none() {
        // Only a logical repository id names the repository. §FS-trace.10 item 3
        q.repository = repo.map(str::to_string);
    }
    // `--rev` takes a git id, never a ref name. §FS-identifiers.2 item 4
    let rev = rev
        .map(|r| {
            let typed = r.starts_with("git:") || selectors::bare_hex(r);
            let form = "git:<12-64 lowercase hex>";
            option_value(OP, "--rev", form, r, typed, |s| git_parts(&s))
        })
        .transpose()?;
    let no_checkout = "no readable checkout resolves the line";
    let Some(dir) = co else {
        // A logical repository id never invents a HEAD, and a --rev alone
        // names no repository. §FS-identifiers.5 item 3 §DF-line-needs-repository
        let (Some((format, hex)), Some(_)) = (rev, repo) else {
            return Err(ErrorEnv::new(
                OP,
                "usage",
                "a line query without a readable checkout needs --repo <REPO-ID|alias> --rev <git-id>",
            ));
        };
        let format = format.or(match hex.len() {
            40 => Some("sha1"),
            64 => Some("sha256"),
            _ => None,
        });
        let full = format.filter(|f| hex.len() == if *f == "sha1" { 40 } else { 64 });
        q.revision = full.map(|f| format!("git:{f}:{hex}"));
        return Ok((None, Some((format, hex))));
    };
    let spec = rev.map_or_else(|| "HEAD".to_string(), |(_, h)| h);
    let (oid, format) = match blame::resolve(&dir, &spec) {
        Ok(r) => r,
        Err(Refused::Unsupported(_)) => {
            unsupported(q, None, no_checkout);
            return Ok((Some(dir), None));
        }
        Err(e) => return Err(refused(e)),
    };
    q.revision = Some(format!("git:{format}:{oid}"));
    match blame::blame(&dir, &oid, &path, *start, *end) {
        Ok(runs) => q.set_blame(blame_runs(&format, runs)),
        Err(Refused::Unsupported(_)) => unsupported(q, q.revision.clone(), no_checkout),
        Err(e) => return Err(refused(e)),
    }
    Ok((Some(dir), None))
}

/// The held bytes of one logical repository in the cut: its present bundles
/// and the commits they need from a code base, the prerequisites no other
/// bundle carries and the custodian bases of its held items.
fn held_bytes(w: &Walk<'_>, repo: &str) -> (Vec<ObjectId>, BTreeSet<String>) {
    let key = repo_key(repo);
    let mut bundles: Vec<ObjectId> = Vec::new();
    let mut needs = BTreeSet::new();
    for l in &w.records {
        for e in l.tree.iter().flat_map(|t| t.entries.iter()) {
            let ours = e.path.split(|b| *b == b'/').nth(1) == Some(key.as_bytes());
            if let (true, "bundle", Some(o)) = (ours, e.kind.as_str(), &e.object) {
                if w.state(o) == "present" && !bundles.contains(o) {
                    bundles.push(o.clone());
                }
            }
        }
        for item in l
            .details("items")
            .into_iter()
            .filter(|i| i["repository"] == repo)
        {
            let deps = item["dependencies"].as_array().into_iter().flatten();
            needs.extend(deps.filter_map(|d| d["base"].as_str()).filter_map(|b| {
                b.strip_prefix("git:")
                    .and_then(|r| r.split_once(':'))
                    .map(|(_, h)| h.to_string())
            }));
        }
    }
    (bundles, needs)
}

/// A line query by logical repository id blames the held revision: every
/// held bundle of the repository is unbundled into a scratch repository
/// under the vault's `tmp/`, after the commits it needs are fetched from the
/// code bases that have them; the scratch repository is then removed.
/// §FS-trace.10 item 3 §DF-held-blame
fn held_blame(pre: &Pre, w: &Walk<'_>, q: &mut Query) -> Result<(), ErrorEnv> {
    let Some((format, hex)) = &pre.held else {
        return Ok(());
    };
    let (Some(store), Some(repo), Some(path), Some((start, end))) =
        (w.store, q.repository.clone(), q.path.clone(), q.lines)
    else {
        unsupported(q, q.revision.clone(), "no vault holds the repository");
        return Ok(());
    };
    let (bundles, mut needs) = held_bytes(w, &repo);
    let mut headers = Vec::new();
    for o in &bundles {
        let bytes = store.object(o).map_err(|e| ErrorEnv::from_store(OP, e))?;
        if let Some(h) = bundle_header::parse(&bytes) {
            headers.push((o, h, bytes));
        }
    }
    let tips: BTreeSet<&str> = headers
        .iter()
        .flat_map(|(_, h, _)| h.refs.iter().map(|(t, _)| t.as_str()))
        .collect();
    needs.extend(
        headers
            .iter()
            .flat_map(|(_, h, _)| h.prerequisites.iter())
            .filter(|p| !tips.contains(p.as_str()))
            .cloned(),
    );
    let format = headers
        .first()
        .map(|(_, h, _)| h.format)
        .or(*format)
        .unwrap_or(if hex.len() == 64 { "sha256" } else { "sha1" });
    let scratch = store.vault.tmp().join(format!(
        "blame-{}",
        crate::store::random_hex(8).map_err(|e| ErrorEnv::from_store(OP, e))?
    ));
    let made = materialize(&scratch, format, &headers, &needs, &pre.code_bases);
    let blamed = match &made {
        Ok((dir, _)) => match blame::resolve(dir, hex) {
            Ok((oid, f)) => Some(blame::blame(dir, &oid, &path, start, end).map(|c| (oid, f, c))),
            Err(_) => None,
        },
        Err(()) => None,
    };
    let _ = fs::remove_dir_all(&scratch);
    match blamed {
        Some(Ok((oid, f, commits))) => {
            q.revision = Some(format!("git:{f}:{oid}"));
            q.set_blame(blame_runs(&f, commits));
        }
        Some(Err(Refused::Unsupported(_))) => unsupported(
            q,
            q.revision.clone(),
            "git could not blame the held revision",
        ),
        Some(Err(e)) => return Err(refused(e)),
        None if made.is_err() => unsupported(
            q,
            q.revision.clone(),
            "no scratch repository could be made under the vault's tmp/",
        ),
        None if matches!(made, Ok((_, true))) => unsupported(
            q,
            q.revision.clone(),
            "the held bytes need commits no --code-base has",
        ),
        None => unsupported(
            q,
            q.revision.clone(),
            "the held bytes do not materialize the revision",
        ),
    }
    Ok(())
}

/// `scratch/repo`: a fresh repository holding the commits fetched from the
/// code bases, then every bundle that verifies, until none can proceed; and
/// whether some needed commit is in no code base.
fn materialize(
    scratch: &Path,
    format: &str,
    headers: &[(&ObjectId, bundle_header::Header, Vec<u8>)],
    needs: &BTreeSet<String>,
    code_bases: &[PathBuf],
) -> Result<(PathBuf, bool), ()> {
    let dir = scratch.join("repo");
    fs::create_dir_all(&dir).map_err(drop)?;
    git(&dir, &["init", "-q", &format!("--object-format={format}")]).map_err(drop)?;
    let mut unmet = false;
    for oid in needs {
        let spec = format!("{oid}^{{commit}}");
        let Some(cb) = code_bases
            .iter()
            .find(|cb| git(cb, &["cat-file", "-e", &spec]).is_ok())
            .and_then(|cb| std::path::absolute(cb).ok())
        else {
            unmet = true;
            continue;
        };
        let cb = cb.to_string_lossy().into_owned();
        let args = [
            "fetch",
            "-q",
            "--no-tags",
            "--no-write-fetch-head",
            &cb,
            oid,
        ];
        git(&dir, &args).map_err(drop)?;
    }
    let mut left = Vec::new();
    for (o, _, bytes) in headers {
        let p = scratch.join(format!("{}.bundle", o.hex()));
        fs::write(&p, bytes).map_err(drop)?;
        left.push(p.to_string_lossy().into_owned());
    }
    loop {
        let before = left.len();
        left.retain(|p| {
            git(&dir, &["bundle", "verify", "-q", p]).is_err()
                || git(&dir, &["bundle", "unbundle", p]).is_err()
        });
        if left.is_empty() || left.len() == before {
            return Ok((dir, unmet));
        }
    }
}

/// A colon-less word refused as lines that the `--repo` checkout resolves as
/// a revision, such as a branch, is refused as a revision instead; the cwd
/// never decides. §FS-identifiers.2 item 3 §FS-trace.10 item 1
fn named_revision(e: ErrorEnv, text: &str, repo: Option<&str>) -> ErrorEnv {
    let word = !text.contains(':') && !selectors::bare_hex(text);
    match repo.and_then(|r| checkout(Some(r))) {
        Some(dir) if word && matches!(crate::git::revision::resolve(&dir, text), Ok(Some(_))) => {
            ErrorEnv::new(
                OP,
                "selector_invalid",
                selectors::not_a_revision_id(text).detail,
            )
        }
        _ => e,
    }
}

/// Parses and resolves what needs no scope: the selector and, for a line
/// query, the blame. `restore` resolves its selector the same way.
pub(super) fn prepare(text: &str, repo: Option<&str>, rev: Option<&str>) -> Result<Pre, ErrorEnv> {
    let sel = parse_selector(OP, text).map_err(|e| named_revision(e, text, repo))?;
    let kind = match &sel {
        Selector::Git { .. } | Selector::BareHex(_) => "revision",
        Selector::Rhei { sub: None, .. } => "root",
        other => other.kind(),
    };
    let mut query = Query {
        id: sel.to_string(),
        kind: kind.to_string(),
        ..Query::default()
    };
    let (mut co, held) = line_query(repo, rev, &sel, &mut query)?;
    let note = match (&co, rev, &query.revision, &query.path) {
        (Some(dir), None, Some(revision), Some(path)) if !query.blame.is_empty() => {
            let oid = revision.rsplit(':').next().unwrap_or_default();
            blame::differs(dir, oid, path).then(|| {
                format!(
                    "histor: note: {path} differs in the checkout from {revision}; \
                     the lines are that revision's"
                )
            })
        }
        _ => None,
    };
    if git_parts(&sel).is_some() {
        // Only `--repo` resolves a git id, never the cwd. §FS-trace.10 item 1 §FS-trace.8 item 2
        co = repo.and_then(|r| checkout(Some(r)));
        if co.is_none() {
            query.repository = repo.map(str::to_string);
        }
    }
    if let Selector::Mail { .. } = sel {
        // Akoe is enrolled only after confinement. §FS-sources.7
        query.coverage.push(json!({
            "subject": query.id, "profile": null, "source": "akoe", "state": "not_enrolled",
            "reason": "akoe is enrolled only after confinement", "evidence": null,
        }));
    }
    Ok(Pre {
        sel,
        query,
        checkout: co,
        held,
        code_bases: Vec::new(),
        note,
    })
}

/// `--repo REPO-ID` names a logical repository by its `local:` id or an alias
/// the scope file declares for it; only the id enters the answer, so every
/// spelling answers the same bytes. §FS-identifiers.5 item 1 §FS-trace.10 item 3
fn repository_id(repo: &str, file: Option<&ScopeFile>) -> Result<String, ErrorEnv> {
    if repo.starts_with("local:") {
        return Ok(repo.to_string());
    }
    let ids: Vec<String> = file
        .into_iter()
        .flat_map(|f| f.repositories.iter())
        .filter(|r| r.aliases.iter().any(|a| a == repo))
        .map(|r| r.id.clone())
        .collect();
    match ids.len() {
        1 => Ok(ids.into_iter().next().unwrap_or_default()),
        0 => Err(ErrorEnv::new(
            OP,
            "selector_invalid",
            "--repo names no readable checkout, local: id or alias of the scope file",
        )),
        _ => Err(ErrorEnv::new(
            OP,
            "selector_ambiguous",
            "the alias names several repositories",
        )
        .with_candidates(ids)),
    }
}

/// Resolves what depends on the chain and the scope file: the repository an
/// alias names, abbreviations, host-less forge ids, and the seeds of record
/// and object queries. §FS-trace.10
pub(super) fn resolve(
    pre: &Pre,
    w: &Walk<'_>,
    file: Option<&ScopeFile>,
) -> Result<Query, ErrorEnv> {
    let mut q = pre.query.clone();
    // With no vault chosen nothing matched, and the answer discloses nothing more.
    // §FS-identifiers.7 item 2
    if let (Some(repo), Some(_)) = (&pre.query.repository, w.store) {
        q.repository = Some(repository_id(repo, file)?);
    }
    match &pre.sel {
        Selector::Line { .. } => held_blame(pre, w, &mut q)?,
        Selector::Record(h) => {
            let ids = w.records.iter().map(|l| l.id.hex());
            if let Some(l) = one(h, ids)?.and_then(|hex| {
                let id = RecordId::from_hex(&hex)?;
                w.records.iter().find(|l| *l.id == id)
            }) {
                // The record itself is a seed, so it is reached even when its
                // tree is erased. §FS-trace.10 item 4 §DF-queried-record-is-reached
                q.id = l.id.to_string();
                q.seeds = w.named_by(l);
                q.seeds.push(q.id.clone());
            }
        }
        Selector::Object(h) => {
            let refs: std::collections::BTreeSet<&ObjectId> = w
                .records
                .iter()
                .flat_map(|l| l.rec.objects.iter())
                .collect();
            let hit = one(h, refs.iter().map(|o| o.hex()))?;
            if let Some(o) = hit.and_then(|x| ObjectId::from_hex(&x)) {
                q.id = o.to_string();
                q.seeds.push(q.id.clone());
                for l in w.records.iter().filter(|l| l.rec.objects.contains(&o)) {
                    q.seeds.extend(w.named_by(l));
                    q.seeds.push(l.id.to_string());
                }
                q.seeds.sort();
                q.seeds.dedup();
            }
        }
        // A workspace resolves to its captures and what they name.
        // §FS-identifiers.1 §FS-keep.9 item 4
        Selector::Workspace(_) => {
            for l in w.records.iter().filter(|l| l.targets.contains(&q.id)) {
                q.seeds.extend(w.named_by(l));
            }
            q.seeds.sort();
            q.seeds.dedup();
        }
        sel if git_parts(sel).is_some() => {
            let (format, hex) = git_parts(sel).unwrap_or_default();
            // The object the selector names, a tag unpeeled. §FS-trace.10 item 1
            let resolved = match &pre.checkout {
                Some(dir) => match (
                    crate::git::revision::resolve(dir, &hex),
                    crate::git::cli::object_format(dir),
                ) {
                    (Ok(Some(oid)), Ok(f)) => Some(format!("git:{f}:{oid}")),
                    _ => {
                        return Err(ErrorEnv::new(
                            OP,
                            "selector_invalid",
                            "--repo names no such revision",
                        ))
                    }
                },
                None => {
                    // The retry is one edit away. §FS-identifiers.3 item 3
                    if let Selector::BareHex(h) = sel {
                        return Err(ErrorEnv::new(
                            OP,
                            "selector_invalid",
                            format!(
                                "bare hex names a git revision only with --repo; write git:{h}"
                            ),
                        ));
                    }
                    retained(OP, sel, &w.namespace())?
                }
            };
            let full = resolved.unwrap_or_else(|| match (format, hex.len()) {
                (Some(f), _) => format!("git:{f}:{hex}"),
                (None, 40) => format!("git:sha1:{hex}"),
                (None, 64) => format!("git:sha256:{hex}"),
                (None, _) => format!("git:{hex}"),
            });
            q.id = full;
        }
        sel @ Selector::Forge { host: None, .. } => {
            if let Some(hit) = retained(OP, sel, &w.namespace())? {
                q.id = hit;
            }
        }
        _ => {}
    }
    if q.seeds.is_empty() && !matches!(pre.sel, Selector::Line { .. }) {
        q.seeds = vec![q.id.clone()];
    }
    Ok(q)
}

/// The retained id a git id or a host-less forge id names among `ns`: the
/// one it matches, `None` when none does, `selector_ambiguous` with the
/// candidates when several do. `log` resolves these selectors the same way.
/// §FS-trace.10 items 1-2 §FS-identifiers.3 item 1 §FS-identifiers.4 §FS-log.1
pub(super) fn retained(
    op: &str,
    sel: &Selector,
    ns: &BTreeSet<String>,
) -> Result<Option<String>, ErrorEnv> {
    let want: Box<dyn Fn(&str) -> bool + '_> = match sel {
        Selector::Git { format, hex } => {
            let format = format.map(|f| f.name());
            Box::new(move |s: &str| {
                s.strip_prefix("git:")
                    .and_then(|rest| rest.split_once(':'))
                    .is_some_and(|(f, h)| {
                        format.is_none_or(|want| want == f) && h.starts_with(hex.as_str())
                    })
            })
        }
        Selector::Forge {
            kind,
            host: None,
            repo,
            number,
        } => {
            let prefix = match kind {
                ForgeKind::Pr => "pr:",
                ForgeKind::Issue => "issue:",
            };
            let tail = match repo {
                Some((o, r)) => format!("/{o}/{r}#{number}"),
                None => format!("#{number}"),
            };
            Box::new(move |s: &str| {
                s.strip_prefix(prefix).is_some_and(|rest| {
                    rest.ends_with(&tail) && (repo.is_some() || rest.matches('/').count() == 2)
                })
            })
        }
        _ => return Ok(None),
    };
    let hits: Vec<String> = ns.iter().filter(|s| want(s)).cloned().collect();
    match hits.len() {
        0 => Ok(None),
        1 => Ok(hits.into_iter().next()),
        _ => Err(ErrorEnv::new(
            op,
            "selector_ambiguous",
            "the selector matches several retained ids",
        )
        .with_candidates(hits)),
    }
}

/// A unique abbreviation among `ids`, or nothing.
fn one<'a, I: Iterator<Item = &'a str>>(h: &HexRef, ids: I) -> Result<Option<String>, ErrorEnv> {
    match match_prefix(h.digits(), ids) {
        Match::One(hex) => Ok(Some(hex)),
        Match::Nothing => Ok(None),
        Match::Ambiguous(all) => Err(ErrorEnv::new(
            OP,
            "selector_ambiguous",
            "the abbreviation matches several ids",
        )
        .with_candidates(all)),
    }
}

fn trace(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    // Option values are refused before any scope is probed.
    // §FS-identifiers.2 item 4 §FS-identifiers.5 item 5
    code_bases(OP, &a.code_base)?;
    a.at.as_deref().map(|at| at_record(OP, at)).transpose()?;
    let mut pre = prepare(&selector_text(&a)?, a.repo.as_deref(), a.rev.as_deref())?;
    pre.code_bases = a.code_base.clone();
    let qualified = g.scope.is_some() || g.store.is_some();
    let probe = |t: &Target, s: &Store| {
        let Ok((_, chain)) = cut(OP, s, a.at.as_deref()) else {
            return false;
        };
        let mut w = Walk::new(Some(s), &chain);
        match resolve(&pre, &w, t.file.as_ref()) {
            Ok(q) => {
                w.start(&q.seeds);
                w.reached_any()
            }
            Err(e) => ambiguous_in(&e),
        }
    };
    let target = resolve_read(g, OP, a.at.as_deref(), Some(&probe))?;
    let store = target.as_ref().map(|t| t.open(OP)).transpose()?;
    let (start, chain, full) = match &store {
        Some(s) => {
            let (start, chain) = cut(OP, s, a.at.as_deref())?;
            let full = s
                .chain(&s.head().map_err(|e| ErrorEnv::from_store(OP, e))?)
                .map_err(|e| ErrorEnv::from_store(OP, e))?;
            (Some(start), chain, full)
        }
        None => (None, Vec::new(), Vec::new()),
    };
    let mut w = Walk::new(store.as_ref(), &chain);
    // A checkout never names the repository: neither its path nor the
    // scope file enters the answer. §FS-trace.10 item 3 §FS-trace.8 item 2
    let q = resolve(&pre, &w, target.as_ref().and_then(|t| t.file.as_ref()))?;
    w.start(&q.seeds);
    let scope = chain.last().map(|(_, r)| r.scope.hex().to_string());
    let answer = trace::answer(
        &w,
        &q,
        start.as_ref(),
        trace::erasure_head(&full),
        scope.as_deref(),
        qualified,
    );
    let stdout = match g.format {
        Format::Json => canonical::to_bytes(&answer.value).expect("an answer serializes"),
        Format::Pr => render::pr(&answer),
        Format::Text => render::text(&answer, a.models),
    };
    // Exit 0 for every answer; 3 and 4 only under --require-complete.
    // §FS-trace.2 item 3
    let exit = match (a.require_complete, answer.status) {
        (true, "partial") => 3,
        (true, "no_record") => 4,
        _ => 0,
    };
    Ok(Outcome {
        exit,
        stdout,
        stream: None,
        error: None,
        note: pre.note,
    })
}
