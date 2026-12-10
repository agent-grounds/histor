//! What `keep`, `begin` and `hook` share: the one scope a write lands in, and
//! the append of a call's parts as one capture, or as one durable loss.
//! §FS-cli.3 item 3 §FS-scope-file.5 §FS-keep.4 §FS-workspace.3

use serde_json::{json, Map, Value};

use super::{authorized_scopes, named_target, scope_file_path, Global, Target};
use super::{Dependency, ErrorEnv, Item, ResultEnv, Status};
use crate::model::ids::{ObjectId, WorkId};
use crate::model::trees::{path_field, Mode};
use crate::sources::capture::{self, Committed, Hold, Part, Request};
use crate::sources::scope::{self, Declarations};
use crate::store::records::Kind;
use crate::store::{random_hex, Error, Store};

/// The scope a write lands in, opened.
pub struct Writer {
    pub decl: Declarations,
    pub store: Store,
}

fn load(g: &Global, op: &str, name: &str) -> Result<(Target, Declarations), ErrorEnv> {
    let target = named_target(g, op, name)?;
    let text = scope_file_path(name)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .ok_or_else(|| {
            ErrorEnv::new(
                op,
                "scope_unknown",
                format!("scope {name} has no scope file"),
            )
        })?;
    let decl = scope::parse(&text)
        .map_err(|d| ErrorEnv::new(op, "usage", format!("scope file {name}: {d}")))?;
    Ok((target, decl))
}

/// The authorized scopes other than `own` whose declarations satisfy `owns`,
/// sorted. §FS-scope-file.5 item 2
pub fn other_owners(
    g: &Global,
    op: &str,
    own: &str,
    owns: &dyn Fn(&Declarations) -> bool,
) -> Vec<String> {
    authorized_scopes()
        .into_iter()
        .filter(|name| name != own)
        .filter(|name| load(g, op, name).is_ok_and(|(_, d)| owns(&d)))
        .collect()
}

fn open(op: &str, (target, decl): (Target, Declarations)) -> Result<Writer, ErrorEnv> {
    Ok(Writer {
        store: target.open_write(op)?,
        decl,
    })
}

/// Resolves the one scope a write lands in. A verb that needs the scope file
/// needs `--scope` beside `--store`. With `owns`, the scope is the one whose
/// declarations own the target: an explicit scope never overrides another
/// known owner, and two implicit owners refuse. `Ok(None)` means no
/// authorized scope owns it. Without `owns`, the scope is the named one or
/// the only authorized one. §FS-cli.2 item 2 §FS-cli.3 §FS-scope-file.5
pub fn resolve(
    g: &Global,
    op: &str,
    owns: Option<&dyn Fn(&Declarations) -> bool>,
) -> Result<Option<Writer>, ErrorEnv> {
    if g.store.is_some() && g.scope.is_none() {
        return Err(ErrorEnv::new(
            op,
            "usage",
            format!("{op} with --store needs --scope"),
        ));
    }
    let Some(owns) = owns else {
        let name = match (&g.scope, authorized_scopes().as_slice()) {
            (Some(n), _) => n.clone(),
            (None, [one]) => one.clone(),
            (None, []) => {
                return Err(ErrorEnv::new(
                    op,
                    "scope_unknown",
                    "no authorized scope; run histor init",
                ))
            }
            (None, _) => {
                return Err(ErrorEnv::new(
                    op,
                    "usage",
                    "several authorized scopes: name one with --scope",
                ))
            }
        };
        return open(op, load(g, op, &name)?).map(Some);
    };
    let explicit = match &g.scope {
        Some(n) => Some(load(g, op, n)?),
        None => None,
    };
    let mut owners: Vec<(Target, Declarations)> = Vec::new();
    for name in authorized_scopes() {
        if explicit.as_ref().is_some_and(|(_, d)| d.name == name) {
            continue;
        }
        if let Ok(loaded) = load(g, op, &name) {
            if owns(&loaded.1) {
                owners.push(loaded);
            }
        }
    }
    let names = |o: &[(Target, Declarations)]| -> Vec<String> {
        o.iter().map(|(_, d)| d.name.clone()).collect()
    };
    if let Some(e) = explicit {
        if owns(&e.1) {
            return open(op, e).map(Some);
        }
        // Not a selector ambiguity, so no candidates: the detail names the
        // authorized owners. §FS-output.5 §DF-error-candidates
        if !owners.is_empty() {
            let mut by = names(&owners);
            by.sort();
            return Err(ErrorEnv::new(
                op,
                "scope_forbidden",
                format!(
                    "scope {} does not own the target; {} does",
                    e.1.name,
                    by.join(", ")
                ),
            ));
        }
        return Ok(None);
    }
    match owners.len() {
        0 => Ok(None),
        1 => open(op, owners.pop().expect("one owner")).map(Some),
        _ => Err(ErrorEnv::new(
            op,
            "identity_conflict",
            "several scopes declare the target: name one with --scope",
        )
        .with_candidates(names(&owners))),
    }
}

/// Whether a record of the scope records the work, the rule a link endpoint
/// follows: a `bind`, `capture` or `loss` names it, never a `declare` alone.
/// §FS-begin.2 §FS-link item 2 §DF-a-work-is-recorded-by-a-policy
pub fn recorded(op: &str, store: &Store, wk: &WorkId) -> Result<bool, ErrorEnv> {
    let head = store.head().map_err(|e| ErrorEnv::from_store(op, e))?;
    let chain = store
        .chain(&head)
        .map_err(|e| ErrorEnv::from_store(op, e))?;
    let wk = wk.to_string();
    Ok(chain.into_iter().any(|(_, r)| r.records(&wk)))
}

/// Whether scope `name`'s vault records `wk`, asked of one scope among the
/// several a probe weighs: a vault that does not open records nothing, a
/// replica epoch whose control fails refuses, and `--store` is the vault of
/// `--scope` alone. §FS-keep.2 item 2 §FS-replica.11 item 5 §FS-cli.2 item 2
pub fn records(g: &Global, op: &str, name: &str, wk: &WorkId) -> Result<bool, ErrorEnv> {
    if g.store.is_some() && g.scope.as_deref() != Some(name) {
        return Ok(false);
    }
    let Ok(t) = named_target(g, op, name) else {
        return Ok(false);
    };
    let opened = super::replica_epoch::probed(t.open(op))?;
    Ok(opened.is_some_and(|s| recorded(op, &s, wk) == Ok(true)))
}

/// The scope that recorded `wk`, for a worktree no authorized scope enrolls:
/// the one `--scope` names, or else the one authorized scope, whose vault
/// records the work. None or several is `None`; a replica epoch whose
/// control fails refuses. §FS-hook.1 item 1 §DF-unenrolled-trailer
/// §FS-replica.11 item 5
pub fn recording(g: &Global, op: &str, wk: &WorkId) -> Result<Option<Declarations>, ErrorEnv> {
    let names = match &g.scope {
        Some(n) => vec![n.clone()],
        None => authorized_scopes(),
    };
    let mut found = Vec::new();
    for (t, d) in names.iter().filter_map(|n| load(g, op, n).ok()) {
        let opened = super::replica_epoch::probed(t.open(op))?;
        if opened.is_some_and(|s| recorded(op, &s, wk) == Ok(true)) {
            found.push(d);
        }
    }
    Ok(found.pop().filter(|_| found.is_empty()))
}

/// The refusal for the first scope, the one `--scope` names and then each
/// authorized scope, that cannot be loaded, as a scope file that is not
/// TOML. §FS-hook.1 item 4 §DF-hook-unreadable-scope
pub fn unloadable(g: &Global, op: &str) -> Option<ErrorEnv> {
    let names = g.scope.iter().cloned().chain(authorized_scopes());
    names.into_iter().find_map(|n| load(g, op, &n).err())
}

/// The refusal for the first authorized scope whose scope file is there but
/// cannot be loaded: a scope that may enroll what no loadable one does. A
/// name with no scope file enrolls nothing. §FS-hook.2 item 5
/// §DF-push-unreadable-scope
pub fn unreadable_file(g: &Global, op: &str) -> Option<ErrorEnv> {
    let there = |n: &String| scope_file_path(n).is_some_and(|p| p.exists());
    let names = authorized_scopes().into_iter().filter(there);
    names.into_iter().find_map(|n| load(g, op, &n).err())
}

/// A `histor:v1:` work id, or exit 2.
pub fn work(op: &str, s: &str) -> Result<WorkId, ErrorEnv> {
    WorkId::parse(s)
        .ok_or_else(|| ErrorEnv::new(op, "selector_invalid", format!("{s:?} is not a work id")))
}

/// A fresh work id. §FS-begin.2
pub fn mint(op: &str) -> Result<WorkId, ErrorEnv> {
    random_hex(16)
        .ok()
        .and_then(|h| WorkId::from_hex(&h))
        .ok_or_else(|| ErrorEnv::new(op, "io_failed", "no randomness for a work id"))
}

fn status(h: Hold) -> Status {
    match h {
        Hold::Held => Status::Held,
        Hold::Dependent => Status::HeldDependent,
        Hold::Unheld => Status::Unheld,
        Hold::Loss => Status::Loss,
    }
}

/// The result of an appended or reused record. Every item names the
/// record's tree and policy; `omitted` repeats its body's. §FS-output.3
pub fn result(op: &str, c: &Committed) -> ResultEnv {
    let items = c
        .items
        .iter()
        .map(|(target, hold, deps)| Item {
            target: target.clone(),
            status: status(*hold),
            tree: c.tree.clone(),
            policy: Some(c.policy.clone()),
            dependencies: deps
                .iter()
                .map(|d| Dependency {
                    custodian: d.custodian.clone(),
                    repository: d.repository.clone(),
                    base: d.base.clone(),
                })
                .collect(),
        })
        .collect();
    let r = if c.new {
        ResultEnv::appended(op, c.record.clone(), items, Vec::new())
            .unsynced(op, c.unsynced.clone())
    } else {
        ResultEnv::noop(op, Some(c.record.clone()), items, Vec::new())
    };
    r.with_omitted(c.omitted.clone())
}

/// A target whose bytes cannot be held, and why.
#[derive(Clone, Debug)]
pub struct Failure {
    pub target: String,
    pub code: &'static str,
    pub detail: String,
    /// The one file of the target that is lost, relative to its directory;
    /// `None` when the whole target is. §FS-workspace.3
    pub path: Option<Vec<u8>>,
}

/// What one keep call asks to hold.
pub struct Batch {
    pub origin: String,
    pub observation: Option<String>,
    pub work: Vec<WorkId>,
    /// The works rewrite the items rather than contain them. §FS-hook.2 item 1
    pub rewrites: bool,
    pub parts: Vec<Part>,
    pub failures: Vec<Failure>,
    pub details: Map<String, Value>,
    pub allow_loss: Option<String>,
    pub stable: Option<Box<dyn Fn() -> Result<(), Error>>>,
}

impl Batch {
    pub fn new(origin: impl Into<String>) -> Batch {
        Batch {
            origin: origin.into(),
            observation: None,
            work: Vec::new(),
            rewrites: false,
            parts: Vec::new(),
            failures: Vec::new(),
            details: Map::new(),
            allow_loss: None,
            stable: None,
        }
    }
}

/// A file whose bytes are an erased object is never re-imported, even while
/// its live source still has them: it leaves its part and becomes a failure
/// naming it, code `erased`, so `--allow-loss` loses that file alone. The
/// append re-checks under the lock. §FS-erase.3 item 2 §FS-workspace.3
fn withhold_erased(store: &Store, b: &mut Batch) -> Result<(), Error> {
    let erased = &store.erasures()?.targets;
    if erased.is_empty() {
        return Ok(());
    }
    for p in &mut b.parts {
        for f in std::mem::take(&mut p.files) {
            // A directory names no object; a file's bytes are streamed.
            // §FS-objects.2 item 3 §FS-append.1 step 4
            let id = match f.mode {
                Mode::Directory => None,
                _ => ObjectId::from_hex(&f.body.sha256()?),
            };
            let Some(id) = id.filter(|id| erased.contains(id)) else {
                p.files.push(f);
                continue;
            };
            b.failures.push(Failure {
                target: p.target.clone(),
                code: "erased",
                detail: format!("{id} is erased and is not re-imported"),
                path: Some(f.path),
            });
        }
    }
    Ok(())
}

/// Appends the batch as one record. A failure refuses the whole call and
/// publishes nothing, unless `--allow-loss` turns it into one durable `loss`
/// record holding what could be held: a failure that names a file loses that
/// file alone. §FS-keep.4 §FS-keep.5 §FS-workspace.3
pub fn commit(op: &'static str, w: &Writer, mut b: Batch) -> Result<Committed, ErrorEnv> {
    withhold_erased(&w.store, &mut b).map_err(|e| ErrorEnv::from_store(op, e))?;
    let mut kind = Kind::Capture;
    if !b.failures.is_empty() {
        let Some(reason) = b.allow_loss.take() else {
            let f = &b.failures[0];
            // The detail names every failed target; candidates are for
            // selector ambiguity only. §FS-output.5 §DF-error-candidates
            let mut detail = format!("{}: {}", f.target, f.detail);
            if b.failures.len() > 1 {
                let rest: Vec<&str> = b.failures[1..].iter().map(|f| f.target.as_str()).collect();
                detail = format!("{detail}; and {} more: {}", rest.len(), rest.join(", "));
            }
            return Err(ErrorEnv::new(op, f.code, detail));
        };
        kind = Kind::Loss;
        b.details.insert("reason".into(), json!(reason));
        for f in &b.failures {
            let at = b.parts.iter().position(|p| p.target == f.target);
            let p = match at {
                Some(i) => &mut b.parts[i],
                None => {
                    b.parts.push(Part::new(f.target.clone(), Hold::Loss));
                    b.parts.last_mut().expect("pushed")
                }
            };
            p.hold = Hold::Loss;
            let mut lost = p
                .details
                .get("loss")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut row = json!({"code": f.code, "detail": f.detail});
            if let Some(path) = &f.path {
                // §FS-workspace.3: the file alone is lost, named in `omitted`.
                let (key, value) = path_field(path);
                row[key] = json!(value);
                p.omitted.push((path.clone(), "loss".into()));
            }
            lost.push(row);
            p.details.insert("loss".into(), Value::Array(lost.clone()));
            p.inventory = json!({"inventory": p.inventory, "loss": lost});
        }
    }
    b.parts.sort_by(|x, y| x.target.cmp(&y.target));
    let req = Request {
        kind,
        operation: op,
        origin: b.origin,
        observation: b.observation,
        work: b.work,
        rewrites: b.rewrites,
        policy: w.decl.policy.clone(),
        parts: b.parts,
        details: b.details,
        relations: Vec::new(),
        reuse: true,
        stable: b.stable,
        settled: None,
    };
    capture::commit(&w.store, req).map_err(|e| {
        if kind == Kind::Loss && !matches!(e.code, "inventory_changed" | "lock_failed") {
            ErrorEnv::new(op, "loss_write_failed", e.detail)
        } else {
            ErrorEnv::from_store(op, e)
        }
    })
}
