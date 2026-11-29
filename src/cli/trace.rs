//! `histor trace SELECTOR [--repo DIR|REPO-ID] [--rev GIT-ID] [--at RECORD]
//! [--models] [--require-complete] [--format text|json|pr]`. §FS-trace
//!
//! The reader flags `--line`, `--work`, `--pr` and `--message` select one
//! entity as the positional selector would; two of them, or one with a
//! positional selector, is exit 2. §FS-identifiers.6

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::{ambiguous_in, cut, parse_selector, resolve_read, ErrorEnv, Format, Global, Outcome};
use crate::git::blame::{self, Refused, RESOLVER};
use crate::model::ids::{match_prefix, Match, ObjectId, RecordId};
use crate::model::selectors::{ForgeKind, HexRef, Selector};
use crate::store::{canonical, Store};
use crate::trace::{self, render, Query, Walk};

const OP: &str = "trace";

#[derive(clap::Args, Debug)]
#[command(group = clap::ArgGroup::new("entity").required(true).multiple(false)
    .args(["selector", "line", "work", "pr", "message"]))]
pub struct Args {
    #[arg(value_name = "SELECTOR")]
    pub selector: Option<String>,
    /// A readable checkout or a logical repository id.
    #[arg(long, value_name = "DIR|REPO-ID")]
    pub repo: Option<String>,
    /// The revision a line or path query resolves at.
    #[arg(long, value_name = "GIT-ID")]
    pub rev: Option<String>,
    /// Answer from the chain prefix through this record.
    #[arg(long, value_name = "RECORD")]
    pub at: Option<String>,
    /// Expand the model rows in text.
    #[arg(long)]
    pub models: bool,
    /// Exit 3 for a partial answer and 4 for no record.
    #[arg(long)]
    pub require_complete: bool,
    #[arg(long, value_name = "PATH:START[-END]")]
    pub line: Option<String>,
    #[arg(long, value_name = "W")]
    pub work: Option<String>,
    #[arg(long, value_name = "PR")]
    pub pr: Option<String>,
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
}

/// A line query blames in a readable checkout at `--rev` or its `HEAD`.
/// §FS-trace.10 item 3 §FS-trace.8 item 3
fn line_query(
    repo: Option<&str>,
    rev: Option<&str>,
    sel: &Selector,
    q: &mut Query,
) -> Result<Option<PathBuf>, ErrorEnv> {
    let Selector::Line { path, start, end } = sel else {
        return Ok(None);
    };
    let path = path.join("/");
    q.lines = Some((*start, *end));
    q.path = Some(path.clone());
    let co = checkout(repo);
    if co.is_none() {
        q.repository = repo.map(str::to_string);
    }
    let rev =
        match rev {
            Some(r) => Some(git_parts(&parse_selector(OP, r)?).ok_or_else(|| {
                ErrorEnv::new(OP, "selector_invalid", "--rev takes a git revision")
            })?),
            None => None,
        };
    let unsupported = |q: &mut Query, revision: Option<String>| {
        q.revision = revision;
        q.coverage.push(json!({
            "subject": q.id, "profile": null, "source": RESOLVER, "state": "unsupported",
            "reason": "no readable checkout resolves the line", "evidence": null,
        }));
        q.gaps.push(trace::gap(
            &q.id,
            "unsupported",
            "the git-blame-v1 resolver could not answer",
            Value::Null,
        ));
    };
    let Some(dir) = co else {
        // A logical repository id never invents a HEAD. §FS-identifiers.5
        let Some((format, hex)) = rev else {
            return Err(ErrorEnv::new(
                OP,
                "usage",
                "a line query without a readable checkout needs --rev",
            ));
        };
        let format = format.or(match hex.len() {
            40 => Some("sha1"),
            64 => Some("sha256"),
            _ => None,
        });
        let full = format.filter(|f| hex.len() == if *f == "sha1" { 40 } else { 64 });
        unsupported(q, full.map(|f| format!("git:{f}:{hex}")));
        return Ok(None);
    };
    let spec = rev.map_or_else(|| "HEAD".to_string(), |(_, h)| h);
    let refused = |r: Refused| match r {
        Refused::Path(d) => ErrorEnv::new(OP, "path_missing", d),
        Refused::Range(d) | Refused::Revision(d) => ErrorEnv::new(OP, "selector_invalid", d),
        Refused::Unsupported(d) => ErrorEnv::new(OP, "source_unavailable", d),
    };
    let (oid, format) = match blame::resolve(&dir, &spec) {
        Ok(r) => r,
        Err(Refused::Unsupported(_)) => {
            unsupported(q, None);
            return Ok(Some(dir));
        }
        Err(e) => return Err(refused(e)),
    };
    q.revision = Some(format!("git:{format}:{oid}"));
    match blame::blame(&dir, &oid, &path, *start, *end) {
        Ok(commits) => {
            q.blamed = commits
                .iter()
                .map(|c| format!("git:{format}:{c}"))
                .collect();
            q.seeds = q.blamed.clone();
        }
        Err(Refused::Unsupported(_)) => unsupported(q, q.revision.clone()),
        Err(e) => return Err(refused(e)),
    }
    Ok(Some(dir))
}

/// Parses and resolves what needs no scope: the selector and, for a line
/// query, the blame. `restore` resolves its selector the same way.
pub(super) fn prepare(text: &str, repo: Option<&str>, rev: Option<&str>) -> Result<Pre, ErrorEnv> {
    let sel = parse_selector(OP, text)?;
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
    let mut co = line_query(repo, rev, &sel, &mut query)?;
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
    })
}

/// Resolves what depends on the chain: abbreviations, host-less forge ids,
/// and the seeds of record and object queries. §FS-trace.10
pub(super) fn resolve(pre: &Pre, w: &Walk<'_>) -> Result<Query, ErrorEnv> {
    let mut q = pre.query.clone();
    let ns = w.namespace();
    let pick = |want: &dyn Fn(&str) -> bool| -> Result<Option<String>, ErrorEnv> {
        let hits: Vec<String> = ns.iter().filter(|s| want(s)).cloned().collect();
        match hits.len() {
            0 => Ok(None),
            1 => Ok(hits.into_iter().next()),
            _ => Err(ErrorEnv::new(
                OP,
                "selector_ambiguous",
                "the selector matches several retained ids",
            )
            .with_candidates(hits)),
        }
    };
    match &pre.sel {
        Selector::Line { .. } => {}
        Selector::Record(h) => {
            let ids = w.records.iter().map(|l| l.id.hex());
            if let Some(l) = one(h, ids)?.and_then(|hex| {
                let id = RecordId::from_hex(&hex)?;
                w.records.iter().find(|l| *l.id == id)
            }) {
                q.id = l.id.to_string();
                q.seeds = w.named_by(l);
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
                    if let Selector::BareHex(_) = sel {
                        return Err(ErrorEnv::new(
                            OP,
                            "selector_invalid",
                            "bare hex names a git revision only in a repository context",
                        ));
                    }
                    pick(&|s: &str| {
                        let Some(rest) = s.strip_prefix("git:") else {
                            return false;
                        };
                        let Some((f, h)) = rest.split_once(':') else {
                            return false;
                        };
                        format.is_none_or(|want| want == f) && h.starts_with(&hex)
                    })?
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
            if let Some(hit) = pick(&|s: &str| {
                s.strip_prefix(prefix).is_some_and(|rest| {
                    rest.ends_with(&tail) && (repo.is_some() || rest.matches('/').count() == 2)
                })
            })? {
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

/// The repository an enrolled checkout is, by the scope file's paths.
fn repository_of(file: Option<&crate::model::policy::ScopeFile>, dir: &Path) -> Option<String> {
    let dir = dir.canonicalize().ok()?;
    file?
        .repositories
        .iter()
        .find(|r| {
            r.paths
                .iter()
                .any(|p| Path::new(p).canonicalize().ok().as_deref() == Some(dir.as_path()))
        })
        .map(|r| r.id.clone())
}

fn trace(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    let pre = prepare(&selector_text(&a)?, a.repo.as_deref(), a.rev.as_deref())?;
    let qualified = g.scope.is_some() || g.store.is_some();
    let probe = |s: &Store| {
        let Ok((_, chain)) = cut(OP, s, a.at.as_deref()) else {
            return false;
        };
        let mut w = Walk::new(Some(s), &chain);
        match resolve(&pre, &w) {
            Ok(q) => {
                w.start(&q.seeds);
                w.reached_any()
            }
            Err(e) => ambiguous_in(&e),
        }
    };
    let target = resolve_read(g, OP, Some(&probe))?;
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
    let mut q = resolve(&pre, &w)?;
    if let (Some(dir), None) = (&pre.checkout, &q.repository) {
        q.repository = repository_of(target.as_ref().and_then(|t| t.file.as_ref()), dir);
    }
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
        error: None,
    })
}
