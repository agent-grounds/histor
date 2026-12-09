//! `histor keep`: hold targets durably, in five exclusive forms. §FS-keep.1
//!
//! - `keep TARGET... [--repo DIR] [--work W] [--as reviewed|produced|superseded]
//!   [--review ID] [--supersedes GIT-ID] [--observation ID] [--from-json FILE]
//!   [--require-held|--allow-loss REASON]`
//! - `keep --archive TAR --run RUN-ID --digest MANIFEST-SHA`
//! - `keep --all [--publish-witness] [--dry-run]`
//! - `keep --publish-witness`
//! - `keep --dispose DIR [--work W] [--require-held|--allow-loss REASON]`

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use serde_json::{json, Value};

use super::capture::{
    commit, other_owners, recorded, records, resolve, result, work, Batch, Failure, Writer,
};
use super::{emit, parse_selector, ErrorEnv, Global, Outcome, ResultEnv};
use crate::git;
use crate::model::ids::{encode_component, ObjectId, WorkId};
use crate::model::selectors::{ForgeKind, Selector};
use crate::model::trees::{path_field, Entry, Mode, Tree};
use crate::sources::capture::{coverage, evidence, relation, Body, File, Hold, Part};
use crate::sources::revisions::{self, Ask, Revision};
use crate::sources::rhei::{self, Native, Root, Session};
use crate::sources::scope::Declarations;
use crate::sources::{forge, held, locate, sessions, spawns, unnamed, workspace};
use crate::store::{self, canonical, objects, Error, Finding};
use crate::trace;
use crate::witness::publish;

const OP: &str = "keep";

/// Why an accounting-named session cannot be located. §FS-keep.7 item 4
const UNLOCATED: &str = "its accounting names no absolute transcript path and no locator finds one";

/// The role of a git target. §FS-keep.3 item 1
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Role {
    Reviewed,
    Produced,
    Superseded,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Reviewed => "reviewed",
            Role::Produced => "produced",
            Role::Superseded => "superseded",
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct Args {
    /// rhei, session, mail or pr ids, local root paths, git revisions or refs.
    #[arg(value_name = "TARGET")]
    pub targets: Vec<String>,
    /// A readable checkout, for git targets.
    #[arg(long, value_name = "DIR")]
    pub repo: Option<PathBuf>,
    /// The work to associate; `HISTOR_WORK` is never read implicitly.
    #[arg(long, value_name = "W")]
    pub work: Option<String>,
    /// The role of git targets; `produced` when omitted.
    #[arg(long = "as", value_enum, value_name = "ROLE")]
    pub role: Option<Role>,
    /// The review identity; requires `--as reviewed`.
    #[arg(long, value_name = "ID")]
    pub review: Option<String>,
    /// The predecessor a produced revision supersedes, in one append.
    #[arg(long, value_name = "GIT-ID")]
    pub supersedes: Option<String>,
    /// The caller's observation identity, for idempotency.
    #[arg(long, value_name = "ID")]
    pub observation: Option<String>,
    // The help names the fields the landing reads and the identity checked.
    // §FS-sources.6
    /// The forge's pull-request JSON for a `pr:` target, as `gh pr view
    /// --json` prints it. The landing reads `state`, `mergeCommit`,
    /// `headRefOid` and `baseRefOid`; `number` and `url`, where present,
    /// must name the target.
    #[arg(long, value_name = "FILE")]
    pub from_json: Option<PathBuf>,
    /// Exit 1 unless every item is held.
    #[arg(long, conflicts_with = "allow_loss")]
    pub require_held: bool,
    /// Record bytes that cannot be held as a durable loss.
    #[arg(long, value_name = "REASON")]
    pub allow_loss: Option<String>,
    /// A native rhei archive to hold byte-for-byte.
    #[arg(long, value_name = "TAR", requires_all = ["run", "digest"])]
    pub archive: Option<PathBuf>,
    /// The archive's run id.
    #[arg(long, value_name = "RUN-ID", requires = "archive")]
    pub run: Option<String>,
    /// The native evidence-manifest digest.
    #[arg(long, value_name = "MANIFEST-SHA", requires = "archive")]
    pub digest: Option<String>,
    /// Reconcile the whole scope.
    #[arg(long)]
    pub all: bool,
    /// Publish a witness checkpoint.
    #[arg(long)]
    pub publish_witness: bool,
    /// With `--all`: report what would be held, changing nothing.
    #[arg(long, requires = "all", conflicts_with = "publish_witness")]
    pub dry_run: bool,
    /// Whole-boundary custody before a deletion; deletes nothing.
    #[arg(long, value_name = "DIR")]
    pub dispose: Option<PathBuf>,
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match keep(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

fn usage(detail: impl Into<String>) -> ErrorEnv {
    ErrorEnv::new(OP, "usage", detail)
}

/// The five forms are exclusive, and each option belongs to its forms.
/// §FS-keep.1 §FS-keep.3
fn keep(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    let forms = [
        !a.targets.is_empty(),
        a.archive.is_some(),
        a.all,
        a.dispose.is_some(),
        a.publish_witness && !a.all,
    ];
    match forms.iter().filter(|f| **f).count() {
        0 => return Err(usage("nothing to keep: name a target or a form")),
        1 => {}
        _ => return Err(usage("the keep forms are exclusive")),
    }
    // `--work` also names the work a disposal's worktree served. §DF-dispose-takes-work
    let target_only = a.repo.is_some()
        || (a.work.is_some() && a.dispose.is_none())
        || a.role.is_some()
        || a.review.is_some()
        || a.supersedes.is_some()
        || a.observation.is_some()
        || a.from_json.is_some();
    if a.targets.is_empty() && target_only {
        return Err(usage("that option belongs to keep TARGET..."));
    }
    let strictness = a.require_held || a.allow_loss.is_some();
    if a.targets.is_empty() && a.dispose.is_none() && strictness {
        return Err(usage(
            "--require-held and --allow-loss belong to targets and --dispose",
        ));
    }
    // §FS-keep.3 item 6 §DF-loss-is-a-gap: the reason is the loss gap's
    // detail, so it must say something.
    if a.allow_loss.as_deref().is_some_and(|r| r.trim().is_empty()) {
        return Err(usage("--allow-loss needs a non-empty REASON"));
    }
    if a.archive.is_some() {
        archive(g, &a)
    } else if a.all {
        all(g, &a)
    } else if let Some(dir) = &a.dispose {
        dispose(g, dir, &a)
    } else if a.publish_witness {
        publish_only(g)
    } else {
        targets(g, &a)
    }
}

/// One classified keep target. §FS-keep.2
#[derive(Clone, Debug)]
enum Tgt {
    RootPath(PathBuf),
    RootId(String, String),
    Session(String, String, String),
    Pr(Option<String>, String, String, u64),
    Git(String),
}

fn classify(a: &Args, t: &str) -> Result<Tgt, ErrorEnv> {
    if t.contains(':') {
        return match parse_selector(OP, t)? {
            Selector::Rhei {
                origin,
                root,
                sub: None,
            } => Ok(Tgt::RootId(origin, root)),
            Selector::Rhei { .. } => Err(usage(format!("{t}: keep takes a whole root"))),
            Selector::Session {
                origin,
                harness,
                native,
            } => Ok(Tgt::Session(origin, harness, native)),
            Selector::Mail { .. } => Err(ErrorEnv::new(
                OP,
                "custody_refused",
                format!("not_enrolled: {t}: mail is not enrolled in phase 1"),
            )),
            Selector::Forge {
                kind: ForgeKind::Pr,
                host,
                repo: Some((owner, repo)),
                number,
            } => Ok(Tgt::Pr(host, owner, repo, number)),
            Selector::Forge { .. } => Err(usage(format!("{t}: keep takes pr:<owner>/<repo>#N"))),
            Selector::Git { hex, .. } => Ok(Tgt::Git(hex)),
            _ => Err(usage(format!("{t} is not a keep target"))),
        };
    }
    let path = Path::new(t);
    if path.is_dir() && rhei::is_root(path) {
        return Ok(Tgt::RootPath(path.to_path_buf()));
    }
    if a.repo.is_some() {
        return Ok(Tgt::Git(t.to_string()));
    }
    if path.exists() {
        return Err(usage(format!("{t} is not a rhei root")));
    }
    Err(usage(format!("{t}: a git revision needs --repo")))
}

/// The enrolled root whose accounting names this session.
/// §FS-sources.3 §DF-session-named-once
pub fn session_root(
    d: &Declarations,
    origin: &str,
    harness: &str,
    native: &str,
) -> Option<(Root, Session)> {
    if !d.sessions_enrolled {
        return None;
    }
    let roots = rhei::roots(d);
    let n = sessions::named(&roots).into_iter().find(|n| {
        roots[n.root].origin == origin
            && n.session.harness == harness
            && n.session.native_id == native
    })?;
    Some((roots[n.root].clone(), n.session))
}

fn pr_host(d: &Declarations, host: &Option<String>) -> Option<String> {
    host.clone().or_else(|| d.default_forge_host.clone())
}

fn pr_owned(d: &Declarations, host: &Option<String>, owner: &str, repo: &str) -> bool {
    pr_host(d, host).is_some_and(|h| {
        let full = format!("{h}/{owner}/{repo}");
        d.repositories.iter().any(|r| r.aliases.contains(&full))
    })
}

/// The first enrolled checkout of the repository a pull request's alias
/// names, where its landing is computed. §FS-revisions.7 item 1
fn pr_checkout(d: &Declarations, host: &str, owner: &str, repo: &str) -> Option<PathBuf> {
    let full = format!("{host}/{owner}/{repo}");
    d.repositories
        .iter()
        .filter(|r| r.aliases.contains(&full))
        .flat_map(|r| &r.paths)
        .map(PathBuf::from)
        .find(|p| git::revision::common_dir(p).is_ok())
}

/// Every alias of the repository a pull request's alias names, against which
/// the object's `url` is checked. §FS-sources.6 item 3
fn pr_aliases(d: &Declarations, host: &str, owner: &str, repo: &str) -> Vec<String> {
    let full = format!("{host}/{owner}/{repo}");
    d.repositories
        .iter()
        .filter(|r| r.aliases.contains(&full))
        .flat_map(|r| r.aliases.iter().cloned())
        .collect()
}

fn owns(d: &Declarations, t: &Tgt, repo: Option<&Path>, work: bool) -> bool {
    match t {
        Tgt::RootPath(p) => rhei::at_path(d, p).is_some(),
        Tgt::RootId(o, id) => rhei::by_id(d, o, id).is_some(),
        Tgt::Session(o, h, n) => {
            session_root(d, o, h, n).is_some() || (work && unrecorded(d, o, h).is_some())
        }
        Tgt::Pr(host, owner, repo, _) => pr_owned(d, host, owner, repo),
        Tgt::Git(_) => repo.is_some_and(|r| revisions::enrolled(d, r).is_some()),
    }
}

/// The part of one rhei root: its explicit inventory, with the source's own
/// latest modification time beside `observed_at`, and a failure for each file
/// whose bytes could not be read; `naming` what it records of the sessions
/// its records name. §FS-workspace.1 §FS-keep.8 §FS-workspace.3
fn root_part(root: &Root, naming: &Naming) -> Result<(Part, Vec<Failure>), Error> {
    let inv = rhei::inventory(root)?;
    let lost = inv
        .lost
        .into_iter()
        .map(|(path, e)| Failure {
            path: Some(path),
            ..failure(root.selector(), e)
        })
        .collect();
    let mut p = Part::new(root.selector(), Hold::Held);
    // A live root's file gone by the time it is staged is omitted.
    // §DF-vanished-root-file-is-omitted
    p.live = true;
    p.pinned = inv.pinned;
    p.files = inv.files;
    p.omitted = inv.omitted;
    p.coverage = inv.coverage;
    p.inventory = json!({"origin": root.origin, "root": root.id});
    p.details.insert("kind".into(), json!("rhei"));
    p.details.insert("origin".into(), json!(root.origin));
    p.details.insert("root".into(), json!(root.id));
    p.details
        .insert("path".into(), json!(root.path.to_string_lossy()));
    p.details.insert("locator".into(), json!(root.locator));
    p.details
        .insert("source_time".into(), rhei::source_time(inv.latest));
    // Each run the held records name is `part-of` the root, its tasks the
    // run node's attributes. §FS-sources.1 §DF-runs-from-accounting
    for run in rhei::runs(&p.files) {
        let sel = root.run_selector(&run.id);
        let object = ObjectId::from_hex(&run.evidence_sha);
        p.relations.push(relation(
            &sel,
            "part-of",
            &p.target,
            "recorded",
            evidence(object.as_ref(), Some(&run.evidence)),
        ));
        p.nodes.insert(sel, json!({"tasks": run.tasks}));
    }
    // Each session the records name lists the tasks it ran, if any, from
    // its naming root alone, the root it is `part-of`. §FS-sources.1
    // §DF-session-names-its-tasks §DF-session-tasks-from-naming-root
    for (sel, tasks) in rhei::session_tasks(&p.files, &root.origin) {
        if naming.own.contains(&sel) {
            p.nodes.insert(sel, json!({"tasks": tasks}));
        }
    }
    // A session another root holds is `part-of` this root too, from this
    // root's own record, so this root's answers reach it. §FS-sources.3
    // §DF-session-part-of-every-naming-root
    p.relations.extend(
        naming
            .elsewhere
            .iter()
            .map(|s| sessions::part_of_root(root, s)),
    );
    p.models = rhei::models(&p.files, root);
    // A visit with a kill is a gap of its own. §DF-uncovered-agent-task-is-a-gap
    spawns::add(&mut p, root);
    // An invocation that names no session is a gap of its own. §DF-unnamed-session-is-a-gap
    if naming.enrolled {
        unnamed::add(&mut p, root);
    }
    Ok((p, lost))
}

fn failure(target: String, e: Error) -> Failure {
    Failure {
        target,
        code: e.code,
        detail: e.detail,
        path: None,
    }
}

/// What a keep of a root records of the sessions its records name: `own`,
/// the selectors of those whose naming record it holds, and `elsewhere`,
/// each one whose naming record another root holds, from its first record
/// here, when sessions are enrolled. §FS-sources.3 §DF-session-named-once
/// §DF-session-tasks-from-naming-root §DF-session-part-of-every-naming-root
pub struct Naming {
    own: BTreeSet<String>,
    elsewhere: Vec<Session>,
    enrolled: bool,
}

/// The naming of `root`'s sessions over the scope's roots in `keep --all`
/// order, `root` after them when it is none of them. §FS-sources.3
/// §DF-session-named-once
pub fn naming(d: &Declarations, root: &Root) -> Naming {
    let mut roots = rhei::roots(d);
    let i = match roots
        .iter()
        .position(|r| r.origin == root.origin && r.id == root.id)
    {
        Some(i) => i,
        None => {
            roots.push(root.clone());
            roots.len() - 1
        }
    };
    named_by(d, &sessions::named(&roots), i, root)
}

/// The naming of the sessions of the root at `i`, given what `named` names.
fn named_by(d: &Declarations, named: &[sessions::Named], i: usize, root: &Root) -> Naming {
    let own: BTreeSet<String> = named
        .iter()
        .filter(|n| n.root == i)
        .map(|n| n.session.selector(&root.origin))
        .collect();
    let elsewhere = match d.sessions_enrolled {
        true => rhei::accounting_sessions(&root.path)
            .into_iter()
            .filter(|s| !own.contains(&s.selector(&root.origin)))
            .collect(),
        false => Vec::new(),
    };
    let enrolled = d.sessions_enrolled;
    Naming {
        own,
        elsewhere,
        enrolled,
    }
}

pub fn push_root(b: &mut Batch, root: &Root, naming: &Naming) {
    match root_part(root, naming) {
        Ok((p, lost)) => {
            b.parts.push(p);
            b.failures.extend(lost);
        }
        Err(e) => b.failures.push(failure(root.selector(), e)),
    }
}

/// The git question for a checkout: its enrolled repository and format.
pub fn ask(d: &Declarations, repo: &Path, role: Role) -> Result<Ask, ErrorEnv> {
    let repository = revisions::enrolled(d, repo).ok_or_else(|| {
        ErrorEnv::new(
            OP,
            "ownership_unknown",
            format!("scope {} does not declare {}", d.name, repo.display()),
        )
    })?;
    let format = git::cli::object_format(repo).map_err(|e| ErrorEnv::new(OP, "io_failed", e))?;
    Ok(Ask {
        repo: repo.to_path_buf(),
        repository,
        format,
        role: role.as_str(),
        review: None,
        supersedes: None,
    })
}

/// One revision as a part. A revision whose bytes cannot be held is a durable
/// unheld observation under `on_failure = "warn"` and a failure otherwise.
/// §FS-keep.5 §FS-revisions
pub fn git_part(
    d: &Declarations,
    ask: &Ask,
    spec: &str,
    strict: bool,
) -> Result<Result<Part, Failure>, ErrorEnv> {
    part(d, ask, revisions::revision(d, ask, spec), strict)
}

/// A remote head a push replaces or deletes as a part, whatever object it
/// is, or a failure as for [`git_part`]. §FS-hook.2 items 1 and 3
pub fn head_part(
    d: &Declarations,
    ask: &Ask,
    oid: &str,
) -> Result<Result<Part, Failure>, ErrorEnv> {
    part(d, ask, revisions::head(d, ask, oid), false)
}

fn part(
    d: &Declarations,
    ask: &Ask,
    r: Result<Revision, crate::store::Error>,
    strict: bool,
) -> Result<Result<Part, Failure>, ErrorEnv> {
    match r.map_err(|e| ErrorEnv::from_store(OP, e))? {
        Revision::Part(p) => Ok(Ok(*p)),
        Revision::Missing { target, detail } if d.warn && !strict => {
            Ok(Ok(revisions::unheld(ask, &target, &detail)))
        }
        Revision::Missing { target, detail } => Ok(Err(Failure {
            target,
            code: "custody_refused",
            detail,
            path: None,
        })),
    }
}

fn add(b: &mut Batch, r: Result<Part, Failure>) {
    match r {
        Ok(p) => b.parts.push(p),
        Err(f) => b.failures.push(f),
    }
}

fn strip_git(spec: &str) -> &str {
    ["git:sha1:", "git:sha256:", "git:"]
        .iter()
        .find_map(|p| spec.strip_prefix(p))
        .unwrap_or(spec)
}

/// Checks the roles and options of §FS-keep.3 against the targets.
fn check_options(a: &Args, tgts: &[Tgt]) -> Result<(), ErrorEnv> {
    let gits = tgts.iter().filter(|t| matches!(t, Tgt::Git(_))).count();
    let prs = tgts.iter().filter(|t| matches!(t, Tgt::Pr(..))).count();
    if a.role.is_some() && gits == 0 {
        return Err(usage("--as applies to git targets only"));
    }
    if let Some(r) = &a.review {
        if a.role != Some(Role::Reviewed) {
            return Err(usage("--review requires --as reviewed"));
        }
        if revisions::review_selector(r).is_none() {
            return Err(ErrorEnv::new(
                OP,
                "selector_invalid",
                format!("{r:?} is not <origin>/<root-id>/<task-id>/<attempt>"),
            ));
        }
    }
    let role = a.role.unwrap_or(Role::Produced);
    if a.supersedes.is_some() && (gits != 1 || tgts.len() != 1 || role != Role::Produced) {
        return Err(usage("--supersedes needs exactly one produced git target"));
    }
    if a.from_json.is_some() && prs != 1 {
        return Err(usage("--from-json needs exactly one pr: target"));
    }
    if gits > 0 {
        let repo = a
            .repo
            .as_deref()
            .ok_or_else(|| usage("git targets need --repo"))?;
        git::revision::common_dir(repo)
            .map_err(|_| usage(format!("{} is not a readable checkout", repo.display())))?;
    }
    Ok(())
}

/// A revision never supersedes itself: a predecessor that resolves to the
/// target's own commit declares a rewrite that changed nothing, such as a
/// rebase of a branch already on its base, so the keep is the target's plain
/// produced keep. §FS-keep.3 item 3 §DF-noop-rewrite-supersedes-nothing
fn is_self(repo: &Path, spec: &str, old: &str) -> bool {
    let oid = |s: &str| git::revision::resolve(repo, strip_git(s)).ok().flatten();
    matches!((oid(spec), oid(old)), (Some(c), Some(b)) if c == b)
}

fn pr_bytes(
    g: &Global,
    a: &Args,
    target: &str,
    host: &str,
    owner: &str,
    repo: &str,
    n: u64,
) -> Result<Vec<u8>, ErrorEnv> {
    if let Some(f) = &a.from_json {
        return std::fs::read(f)
            .map_err(|e| ErrorEnv::new(OP, "bytes_missing", format!("{}: {e}", f.display())));
    }
    if g.offline {
        return Err(ErrorEnv::new(
            OP,
            "source_unavailable",
            format!("{target}: --offline forbids asking the forge"),
        ));
    }
    forge::fetch(host, owner, repo, n).map_err(|e| ErrorEnv::from_store(OP, e))
}

/// The part of one pull-request observation of `target`, the forge's
/// `bytes` for `(host, owner, repo, number)`: refused when they describe
/// another pull request, with its landing computed in an enrolled checkout.
/// §FS-sources.6 item 3 §FS-revisions.7 item 1
fn pr_part(
    d: &Declarations,
    target: &str,
    (host, owner, repo, n): (&str, &str, &str, u64),
    bytes: Vec<u8>,
) -> Result<Part, Error> {
    forge::check_identity(target, &bytes, n, &pr_aliases(d, host, owner, repo))?;
    forge::part(target, bytes, pr_checkout(d, host, owner, repo).as_deref())
}

/// The scope a keep of `tgts` lands in, marking in `declared` each pull
/// request some probed scope declares. A session is first the one a root's
/// accounting names, in that root's scope. Only a session no scope's
/// accounting names is kept for `--work W`, and then only in a scope that
/// records W: a scope that could merely hold it never competes with the
/// scope that names it, nor with the scope its work is in. A scope that
/// could hold it while none records W refuses `work_unrecorded`.
/// §FS-keep.2 item 2 §FS-scope-file.5 item 2
/// §DF-unrecorded-session-resolves-to-its-work
fn owner(
    g: &Global,
    tgts: &[Tgt],
    repo: Option<&Path>,
    work: Option<&WorkId>,
    declared: &std::cell::RefCell<Vec<bool>>,
) -> Result<Option<Writer>, ErrorEnv> {
    // The sessions some probed scope's accounting names, which no scope keeps
    // as unrecorded.
    let named = std::cell::RefCell::new(vec![false; tgts.len()]);
    let all = |d: &Declarations, for_work: bool| {
        for (i, t) in tgts.iter().enumerate() {
            let marks = match t {
                Tgt::Pr(..) => declared,
                Tgt::Session(..) => &named,
                _ => continue,
            };
            if owns(d, t, repo, false) {
                marks.borrow_mut()[i] = true;
            }
        }
        let named = named.borrow();
        let mut each = tgts.iter().enumerate();
        each.all(|(i, t)| owns(d, t, repo, for_work && !named[i]))
    };
    // Every loadable scope is probed before a resolve answers none.
    let found = resolve(g, OP, Some(&|d: &Declarations| all(d, false)))?;
    let session = tgts.iter().any(|t| matches!(t, Tgt::Session(..)));
    let wk = match work {
        Some(wk) if found.is_none() && session => wk,
        _ => return Ok(found),
    };
    let (could, failed) = (std::cell::Cell::new(false), std::cell::RefCell::new(None));
    let probe = |d: &Declarations| {
        if !all(d, true) {
            return false;
        }
        could.set(true);
        records(g, OP, &d.name, wk).unwrap_or_else(|e| {
            failed.borrow_mut().get_or_insert(e);
            false
        })
    };
    let found = resolve(g, OP, Some(&probe))?;
    if let Some(e) = failed.into_inner() {
        return Err(e);
    }
    match (found, could.get()) {
        (None, true) => Err(ErrorEnv::new(
            OP,
            "work_unrecorded",
            format!("{wk}: no scope that could keep the session has recorded such work"),
        )),
        (found, _) => Ok(found),
    }
}

/// `keep TARGET...`. §FS-keep.2 §FS-keep.3 §FS-keep.4
fn targets(g: &Global, a: &Args) -> Result<Outcome, ErrorEnv> {
    let tgts: Vec<Tgt> = a
        .targets
        .iter()
        .map(|t| classify(a, t))
        .collect::<Result<_, _>>()?;
    check_options(a, &tgts)?;
    let w_work = a.work.as_deref().map(|s| work(OP, s)).transpose()?;
    let repo = a.repo.as_deref();
    // The pull requests some probed scope declares, so a refusal can name
    // the one none does. §FS-scope-file.5 item 4
    let declared = std::cell::RefCell::new(vec![false; tgts.len()]);
    let Some(w) = owner(g, &tgts, repo, w_work.as_ref(), &declared)? else {
        let session = tgts.iter().find(|t| matches!(t, Tgt::Session(..)));
        let undeclared = tgts
            .iter()
            .zip(declared.borrow().iter())
            .find_map(|(t, &seen)| match t {
                Tgt::Pr(host, owner, name, _) if !seen => Some(format!(
                    "{}/{owner}/{name}",
                    host.as_deref().unwrap_or("<default_forge_host>")
                )),
                _ => None,
            });
        return Err(match (session, undeclared) {
            (Some(_), _) => ErrorEnv::new(
                OP,
                "custody_refused",
                "no enrolled root's accounting names the session",
            ),
            (None, Some(full)) => ErrorEnv::new(
                OP,
                "ownership_unknown",
                format!(
                    "no authorized scope declares {full}: add \"{full}\" to the aliases \
                     of its [repositories.<name>] block in the scope file"
                ),
            ),
            (None, None) => ErrorEnv::new(
                OP,
                "ownership_unknown",
                "no authorized scope declares the target",
            ),
        });
    };
    known_work(&w, w_work.as_ref())?;
    let d = &w.decl;
    let mut b = Batch::new(d.name.clone());
    b.observation = a.observation.clone();
    b.work = w_work.into_iter().collect();
    b.allow_loss = a.allow_loss.clone();
    let strict = a.require_held || a.allow_loss.is_some(); // §FS-keep.5
    let mut origin: Option<String> = None;
    for t in &tgts {
        match t {
            Tgt::RootPath(p) => {
                let root = rhei::at_path(d, p).expect("owned");
                origin.get_or_insert(root.origin.clone());
                push_root(&mut b, &root, &naming(d, &root));
            }
            Tgt::RootId(o, id) => {
                let root = rhei::by_id(d, o, id).expect("owned");
                origin.get_or_insert(root.origin.clone());
                push_root(&mut b, &root, &naming(d, &root));
            }
            Tgt::Session(o, h, n) => {
                origin.get_or_insert(o.clone());
                match session_root(d, o, h, n) {
                    Some((root, s)) => push_session(&mut b, d, o, Some(&root), &s),
                    // Kept for its work alone. §DF-unrecorded-session-is-kept-for-its-work
                    None => {
                        let s = unrecorded(d, o, h).expect("owned")(n);
                        push_session(&mut b, d, o, None, &s);
                    }
                }
            }
            Tgt::Pr(host, owner, repo_name, n) => {
                let host = pr_host(d, host).expect("owned");
                let target = format!(
                    "pr:{}/{}/{}#{n}",
                    encode_component(&host),
                    encode_component(owner),
                    encode_component(repo_name)
                );
                let bytes = pr_bytes(g, a, &target, &host, owner, repo_name, *n)?;
                let part = pr_part(d, &target, (&host, owner, repo_name, *n), bytes);
                origin.get_or_insert(host.clone());
                b.parts.push(part.map_err(|e| ErrorEnv::from_store(OP, e))?);
            }
            Tgt::Git(spec) => {
                let repo = repo.expect("checked");
                let mut k = ask(d, repo, a.role.unwrap_or(Role::Produced))?;
                k.review = a.review.clone();
                origin.get_or_insert(k.repository.clone());
                let old = a.supersedes.as_deref().filter(|o| !is_self(repo, spec, o));
                if let Some(old) = old {
                    let mut prev = ask(d, repo, Role::Superseded)?;
                    prev.review = None;
                    let old = strip_git(old);
                    let resolved = git::revision::resolve(repo, old)
                        .map_err(|e| ErrorEnv::new(OP, "usage", e))?;
                    k.supersedes = Some(match &resolved {
                        Some(oid) => revisions::selector(&k.format, oid),
                        None => revisions::label(&k.format, old),
                    });
                    add(&mut b, git_part(d, &prev, old, strict)?);
                }
                add(&mut b, git_part(d, &k, strip_git(spec), strict)?);
            }
        }
    }
    b.origin = origin.unwrap_or_else(|| d.name.clone());
    dedupe(&mut b);
    check_review(&w, &b)?;
    let noted: Vec<_> = b.parts.iter().flat_map(|p| p.findings.clone()).collect();
    let unread: Vec<_> = b.parts.iter().flat_map(sessions::unreadable).collect();
    let c = commit(OP, &w, b)?;
    // What a part could not tell, such as a landing, is reported beside the
    // receipt and withholds nothing. §FS-revisions.7 item 1 §DF-landing-names-the-lack
    let noted = noted
        .into_iter()
        .map(|(code, d)| Finding::new(code, Some(&c.record), None, d))
        .collect();
    // A session file it could not read withholds the receipt.
    // §FS-keep.7 item 4 §DF-unreadable-session-file-is-a-gap
    let missing = unread
        .into_iter()
        .map(|d| Finding::new("bytes_missing", Some(&c.record), None, d))
        .collect();
    let r = result(OP, &c).missing(missing).noting(noted);
    Ok(Outcome::changed(g, &r, None))
}

/// Adds one session kept alone to `b`: its part when it is held, else the
/// failure that refuses the call. A secrets or special transcript is never
/// taken and refuses `custody_refused`, naming the path; one that holds none
/// of the session, or that nothing locates, refuses `bytes_missing`. With no
/// `root`, the session is one no accounting names, kept for its work.
/// §FS-keep.5 §DF-secret-transcript-is-not-taken
/// §DF-special-transcript-is-not-opened §DF-transcript-names-its-session
/// §DF-unrecorded-session-is-kept-for-its-work
fn push_session(b: &mut Batch, d: &Declarations, origin: &str, root: Option<&Root>, s: &Session) {
    let target = s.selector(origin);
    let refuse = |code, detail| Failure {
        target: target.clone(),
        code,
        detail,
        path: None,
    };
    let part = match root {
        Some(root) => sessions::part(d, root, s),
        None => sessions::unrecorded(d, origin, s),
    };
    match part {
        Ok(Some(p)) if p.hold == Hold::Unheld => {
            let code = match p.omitted.is_empty() {
                true => "bytes_missing",
                false => "custody_refused",
            };
            let why = p.details.get("unheld").and_then(Value::as_str);
            let at = locate::first(d, s).unwrap_or_default();
            let detail = format!("{}: {}", at.display(), why.unwrap_or(sessions::SECRET));
            b.failures.push(refuse(code, detail));
        }
        Ok(Some(p)) => b.parts.push(p),
        Ok(None) => b.failures.push(refuse("bytes_missing", UNLOCATED.into())),
        Err(e) => b.failures.push(failure(target, e)),
    }
}

/// A session of `origin` and `harness` no root's accounting names, as a keep
/// naming its work holds it: the scope declares the origin and gives the
/// harness locators. §FS-keep.2 item 2 §DF-unrecorded-session-is-kept-for-its-work
fn unrecorded<'a>(
    d: &Declarations,
    origin: &str,
    harness: &'a str,
) -> Option<impl Fn(&str) -> Session + 'a> {
    let declared = d.sessions_enrolled && d.origins.iter().any(|o| o.name == origin);
    (declared && !d.locators(harness).is_empty()).then_some(move |native: &str| Session {
        harness: harness.to_string(),
        native_id: native.to_string(),
        store_path: None,
        run: None,
        invocation: String::new(),
        invocation_sha: String::new(),
    })
}

/// Refuses a `--work` no record of the scope names, with a code of its own so
/// the caller tells a work unknown here from a malformed id.
/// §FS-keep.3 item 5 §DF-keep-work-is-recorded
fn known_work(w: &Writer, wk: Option<&WorkId>) -> Result<(), ErrorEnv> {
    match wk {
        Some(wk) if !recorded(OP, &w.store, wk)? => Err(ErrorEnv::new(
            OP,
            "work_unrecorded",
            format!("{wk}: the scope has recorded no such work"),
        )),
        _ => Ok(()),
    }
}

/// A review id names one commit: binding it to a target other than the one
/// this call or an earlier record binds it to is `identity_conflict`.
/// §FS-revisions.1 item 4
fn check_review(w: &Writer, b: &Batch) -> Result<(), ErrorEnv> {
    let conflict = |review: &str, held: &str, asked: &str| {
        ErrorEnv::new(
            OP,
            "identity_conflict",
            format!("{review} reviews {held}, not {asked}"),
        )
    };
    let mut bound: BTreeMap<&str, &str> = BTreeMap::new();
    for r in b.parts.iter().flat_map(|p| &p.relations) {
        let (Some(from), Some(to)) = (r["from"].as_str(), r["to"].as_str()) else {
            continue;
        };
        if r["type"] != "reviews" {
            continue;
        }
        match bound.insert(from, to) {
            Some(prev) if prev != to => return Err(conflict(from, prev, to)),
            _ => {}
        }
    }
    if bound.is_empty() {
        return Ok(());
    }
    let s = &w.store;
    let head = s.head().map_err(|e| ErrorEnv::from_store(OP, e))?;
    let chain = s.chain(&head).map_err(|e| ErrorEnv::from_store(OP, e))?;
    for (_, r) in chain {
        let Some(v) = r.body.and_then(|o| s.object(&o).ok()) else {
            continue;
        };
        let Ok(v) = canonical::parse(&v) else {
            continue;
        };
        for rel in trace::relations_of(&v) {
            match bound.get(rel.from.as_str()) {
                Some(to) if rel.ty == "reviews" && *to != rel.to => {
                    return Err(conflict(&rel.from, &rel.to, to))
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// Two targets naming the same thing are one item.
fn dedupe(b: &mut Batch) {
    b.parts.sort_by(|x, y| x.target.cmp(&y.target));
    b.parts.dedup_by(|x, y| x.target == y.target);
}

/// `keep --archive TAR --run RUN-ID --digest MANIFEST-SHA`. §FS-keep.6
fn archive(g: &Global, a: &Args) -> Result<Outcome, ErrorEnv> {
    let tar = a.archive.as_deref().expect("archive form");
    let run = a.run.clone().unwrap_or_default();
    let digest = a.digest.clone().unwrap_or_default();
    if run.is_empty() || digest.len() != 64 || ObjectId::from_hex(&digest).is_none() {
        return Err(usage(
            "--run needs an id and --digest 64 lowercase hex digits",
        ));
    }
    let w = resolve(g, OP, None)?.expect("a named scope");
    let bytes = std::fs::read(tar)
        .map_err(|e| ErrorEnv::new(OP, "bytes_missing", format!("{}: {e}", tar.display())))?;
    let id = objects::hash(&bytes);
    let target = id.to_string();
    // The tar's own hash is never its manifest digest, verifier or not.
    // §FS-keep.6 item 2
    if digest == id.hex() {
        return Err(ErrorEnv::new(
            OP,
            "native_verify_failed",
            "--digest is the tar's own hash, not its evidence-manifest digest",
        ));
    }
    // Every regular-file member is registered, nested tars' members too, so
    // erasing one takes the tar whole; bytes histor cannot list are refused.
    // §FS-keep.6 item 5
    let members = rhei::archive_members(&id, &bytes)
        .map_err(|d| ErrorEnv::new(OP, "native_verify_failed", d))?;
    let native = match verify_held(&w, tar, &bytes, &digest)? {
        Native::Failed(d) | Native::NotStarted(d) => {
            return Err(ErrorEnv::new(OP, "native_verify_failed", d))
        }
        n => n,
    };
    let mut p = Part::new(target.clone(), Hold::Held);
    let (state, verdict, detail) = match &native {
        Native::Verified => ("present", "verified", String::new()),
        Native::Unsupported(d) => ("unsupported", "unsupported", d.clone()),
        Native::Failed(_) | Native::NotStarted(_) => unreachable!("refused above"),
    };
    p.coverage
        .push(coverage(&target, "native-verify", state, &detail));
    // The verdict is part of the identity: an improved one is a new record.
    // §FS-keep.6 item 4
    p.inventory = json!({"run": run, "digest": digest, "native": verdict});
    p.details.insert("kind".into(), json!("archive"));
    p.details.insert("run".into(), json!(run));
    p.details.insert("digest".into(), json!(digest));
    p.details.insert("native".into(), json!(verdict));
    let name = tar
        .file_name()
        .map(|n| n.as_bytes().to_vec())
        .unwrap_or_else(|| b"archive.tar".to_vec());
    p.files.push(File {
        path: name,
        kind: "archive",
        mode: Mode::File,
        body: Body::Bytes(bytes),
    });
    let origin = w.decl.origins.first().map(|o| o.name.clone());
    let mut b = Batch::new(origin.unwrap_or_else(|| w.decl.name.clone()));
    let rows = members
        .iter()
        .map(|(c, m)| json!({"container": c.to_string(), "member": m.to_string()}));
    b.details
        .insert("contains".into(), Value::Array(rows.collect()));
    b.parts.push(p);
    let c = commit(OP, &w, b)?;
    Ok(Outcome::changed(g, &result(OP, &c), None))
}

/// Runs the native verifier on a private copy of the bytes held, staged in
/// the vault's `tmp/` under the tar's own name. §FS-keep.6 item 2
fn verify_held(w: &Writer, tar: &Path, bytes: &[u8], digest: &str) -> Result<Native, ErrorEnv> {
    let name = tar.file_name().unwrap_or("archive.tar".as_ref());
    rhei::verify_staged(&w.store.vault.tmp(), name, bytes, digest)
        .map_err(|e| ErrorEnv::from_store(OP, e))
}

/// The authorized locator counts of `--all --dry-run`, one row per
/// plan-root pattern in byte order, each session once under the root that
/// names it. §FS-keep.7 item 3 §DF-session-named-once
fn dry_run(g: &Global, d: &Declarations) -> Outcome {
    let roots = rhei::roots(d);
    let named = if d.sessions_enrolled {
        sessions::named(&roots)
    } else {
        Vec::new()
    };
    let mut rows: Vec<(String, usize, usize)> = Vec::new();
    for o in &d.origins {
        for pattern in &o.plan_roots {
            let mine = |r: &Root| r.origin == o.name && r.locator == *pattern;
            let count = roots.iter().filter(|r| mine(r)).count();
            let sessions = named.iter().filter(|n| mine(&roots[n.root])).count();
            rows.push((pattern.clone(), count, sessions));
        }
    }
    rows.sort_by(|x, y| x.0.as_bytes().cmp(y.0.as_bytes()));
    let locators: Vec<Value> = rows
        .into_iter()
        .map(|(l, r, s)| {
            json!({
                "locator": l,
                "roots": canonical::decimal(r as u64),
                "sessions": canonical::decimal(s as u64),
            })
        })
        .collect();
    Outcome::answer(emit(
        g,
        &json!({"schema": "histor.dry-run.v1", "operation": OP, "locators": locators}),
    ))
}

/// The works some record of the scope names. §FS-keep.7 item 1
fn recorded_works(store: &store::Store) -> Result<BTreeSet<String>, ErrorEnv> {
    let head = store.head().map_err(|e| ErrorEnv::from_store(OP, e))?;
    let chain = store
        .chain(&head)
        .map_err(|e| ErrorEnv::from_store(OP, e))?;
    Ok(chain
        .iter()
        .flat_map(|(_, r)| r.work.iter().map(ToString::to_string))
        .collect())
}

/// The commits that carry one of `works`: each declared checkout's commits
/// whose `Histor-Work:` trailer names one, kept `produced` so the trailer
/// joins them. A checkout that cannot be read adds none.
/// §FS-keep.7 item 1 §DF-reconcile-keeps-trailered-commits
fn push_carriers(b: &mut Batch, d: &Declarations, works: &BTreeSet<String>) {
    let wanted = |v: &str| WorkId::parse(v).is_some_and(|w| works.contains(&w.to_string()));
    let mut seen = BTreeSet::new();
    for repo in &d.repositories {
        for path in &repo.paths {
            let dir = Path::new(path);
            let (Ok(format), Ok(oids)) = (
                git::cli::object_format(dir),
                git::revision::carrying(dir, revisions::TRAILER, wanted),
            ) else {
                continue;
            };
            let k = Ask {
                repo: dir.to_path_buf(),
                repository: repo.id.clone(),
                format: format.clone(),
                role: Role::Produced.as_str(),
                review: None,
                supersedes: None,
            };
            for oid in oids {
                let target = revisions::selector(&format, &oid);
                if !seen.insert(target.clone()) {
                    continue;
                }
                match revisions::revision(d, &k, &oid) {
                    Ok(Revision::Part(p)) => b.parts.push(*p),
                    Ok(Revision::Missing { target, detail }) if d.warn => {
                        b.parts.push(revisions::unheld(&k, &target, &detail));
                    }
                    Ok(Revision::Missing { target, detail }) => b.failures.push(Failure {
                        target,
                        code: "custody_refused",
                        detail,
                        path: None,
                    }),
                    Err(e) => b.failures.push(failure(target, e)),
                }
            }
        }
    }
}

/// The parts of `--all`: every enrolled root, the sessions their accounting
/// names, each once (§DF-session-named-once), the commits that carry a work
/// the scope holds, and the custodian tips as the `custodian_refs` details.
/// §FS-keep.7 item 1 §FS-revisions.5 item 1
fn all_batch(d: &Declarations, works: &BTreeSet<String>) -> Batch {
    let mut b = Batch::new(d.origins.first().map_or(d.name.clone(), |o| o.name.clone()));
    let roots = rhei::roots(d);
    let named = sessions::named(&roots);
    for (i, root) in roots.iter().enumerate() {
        push_root(&mut b, root, &named_by(d, &named, i, root));
        // Only enrolled sessions are held. §FS-sources.3
        let held = named.iter().filter(|n| d.sessions_enrolled && n.root == i);
        for s in held.map(|n| &n.session) {
            let target = s.selector(&root.origin);
            match sessions::part(d, root, s) {
                Ok(Some(p)) => b.parts.push(p),
                Ok(None) => b.parts.push(sessions::unheld(root, s, UNLOCATED)),
                Err(e) => b.failures.push(failure(target, e)),
            }
        }
    }
    push_carriers(&mut b, d, works);
    let mut tips: Vec<Value> = Vec::new();
    for c in &d.custodians {
        let Some(repo) = d.repository(&c.repository) else {
            continue;
        };
        let Some(path) = repo.paths.first() else {
            continue;
        };
        let decl = (c.name.clone(), c.locator.clone(), c.refs.clone());
        let found = git::bundle::tips(Path::new(path), &[decl]);
        for t in found.into_iter().flatten() {
            tips.push(json!({
                "custodian": c.name, "repository": c.repository,
                "ref": t.refname, "oid": t.oid,
            }));
        }
    }
    b.details
        .insert("custodian_refs".into(), Value::Array(tips));
    b
}

/// The pull requests the scope holds that `--all` asks the forge about
/// again: each `pr:` target whose newest observation's block names one of
/// `works` and whose state is not `MERGED`, in target order.
/// §FS-keep.7 item 1 §DF-reconcile-reasks-unmerged-prs
fn held_prs(store: &store::Store, works: &BTreeSet<String>) -> Result<Vec<String>, ErrorEnv> {
    let err = |e| ErrorEnv::from_store(OP, e);
    let head = store.head().map_err(err)?;
    let mut newest: BTreeMap<String, Value> = BTreeMap::new();
    // The chain runs newest first, so the first row of a target is its newest.
    for (_, r) in store.chain(&head).map_err(err)? {
        let Some(v) = r.body.and_then(|o| store.object(&o).ok()) else {
            continue;
        };
        let Ok(v) = canonical::parse(&v) else {
            continue;
        };
        for i in v["details"]["items"].as_array().into_iter().flatten() {
            if let (Some(t), "forge") = (i["target"].as_str(), i["kind"].as_str().unwrap_or("")) {
                newest.entry(t.to_string()).or_insert_with(|| i.clone());
            }
        }
    }
    Ok(newest
        .into_iter()
        .filter(|(t, i)| t.starts_with("pr:") && i["state"] != "MERGED")
        .filter(|(_, i)| {
            let named = i["works"].as_array().into_iter().flatten();
            named.filter_map(Value::as_str).any(|w| works.contains(w))
        })
        .map(|(t, _)| t)
        .collect())
}

/// Asks the forge again for each pull request of [`held_prs`] the scope
/// still declares, and adds each answer's part to `b`. One the forge cannot
/// answer adds no item; it is returned as a finding beside the part's own,
/// withholding nothing. §FS-keep.7 item 1 §DF-reconcile-reasks-unmerged-prs
fn push_prs(
    d: &Declarations,
    store: &store::Store,
    works: &BTreeSet<String>,
    b: &mut Batch,
) -> Result<Vec<(&'static str, String)>, ErrorEnv> {
    let mut noted = Vec::new();
    for target in held_prs(store, works)? {
        let Ok(Selector::Forge {
            kind: ForgeKind::Pr,
            host: Some(host),
            repo: Some((owner, repo)),
            number,
        }) = parse_selector(OP, &target)
        else {
            continue;
        };
        if !pr_owned(d, &Some(host.clone()), &owner, &repo) {
            continue;
        }
        let part = forge::fetch(&host, &owner, &repo, number)
            .and_then(|bytes| pr_part(d, &target, (&host, &owner, &repo, number), bytes));
        match part {
            Ok(p) => b.parts.push(p),
            Err(e) => noted.push(("source_unavailable", format!("{target}: {}", e.detail))),
        }
    }
    Ok(noted)
}

/// A session the scope already holds blocks nothing when its transcript
/// cannot be read or located, as one its harness cleaned up: its failure, or
/// its unlocated `unheld` part, is dropped, so it adds no item and no finding
/// and its newest coverage stays the held one. Held is a `held` item of an
/// earlier record whose objects no erasure withholds. An `unheld` part is
/// dropped only while the newest such capture still answers for the session:
/// one whose held transcript is empty, erased or no longer the session's, or
/// whose files are now ambiguous or ruled out by its start record, is
/// reported instead. A failure never blocks a held session's scope; trace
/// grades a transcript held empty. §FS-keep.7 item 4
/// §DF-held-session-source-may-vanish §DF-newest-coverage
/// §DF-held-transcript-is-judged
fn drop_held_sessions(store: &store::Store, b: &mut Batch) -> Result<(), ErrorEnv> {
    let session = |t: &str| t.starts_with("session:");
    // A secrets or special transcript is reported by its omission, never
    // dropped. §DF-secret-transcript-is-not-taken
    // §DF-special-transcript-is-not-opened
    let unlocated = |p: &Part| p.hold == Hold::Unheld && p.omitted.is_empty() && session(&p.target);
    let asked: BTreeSet<String> = (b.failures.iter().map(|f| &f.target))
        .chain(b.parts.iter().filter(|p| unlocated(p)).map(|p| &p.target))
        .filter(|t| session(t))
        .cloned()
        .collect();
    if asked.is_empty() {
        return Ok(());
    }
    let err = |e| ErrorEnv::from_store(OP, e);
    let head = store.head().map_err(err)?;
    let chain = store.chain(&head).map_err(err)?;
    let erased = &store.erasures().map_err(err)?.targets;
    // Each asked session's newest held capture, with its transcript entry.
    let mut newest: BTreeMap<String, Option<Entry>> = BTreeMap::new();
    for (_, r) in chain {
        let Some(v) = r.body.and_then(|o| store.object(&o).ok()) else {
            continue;
        };
        let Ok(v) = canonical::parse(&v) else {
            continue;
        };
        let mut found = Vec::new();
        for i in v["details"]["items"].as_array().into_iter().flatten() {
            let whole = i["files"].as_array().into_iter().flatten().all(|f| {
                f["object"]
                    .as_str()
                    .and_then(ObjectId::from_hex)
                    .is_some_and(|o| !erased.contains(&o))
            });
            let t = i["target"].as_str().filter(|t| asked.contains(*t));
            if let (true, Some(t)) = (i["status"] == "held" && whole, t) {
                found.extend((!newest.contains_key(t)).then(|| t.to_string()));
            }
        }
        if found.is_empty() {
            continue;
        }
        let tree = r.tree.and_then(|o| store.object(&o).ok());
        let tree = tree.and_then(|b| canonical::parse(&b).ok());
        let tree = tree.and_then(|v| Tree::from_value(&v).ok());
        for t in found {
            let e = tree
                .as_ref()
                .and_then(|tr| held::transcript(tr, &t))
                .cloned();
            newest.insert(t, e);
        }
    }
    let answers = |p: &Part| {
        let why = p.details.get("unheld").and_then(Value::as_str);
        let id = p.details.get("native_id").and_then(Value::as_str);
        let id = id.unwrap_or_default();
        let e = newest.get(&p.target);
        e.is_some_and(|e| held::answers(store, erased, e.as_ref(), why, id))
    };
    b.failures
        .retain(|f| !(session(&f.target) && newest.contains_key(&f.target)));
    b.parts.retain(|p| !(unlocated(p) && answers(p)));
    Ok(())
}

/// `keep --all [--publish-witness] [--dry-run]`: one scope per call.
/// §FS-keep.7
fn all(g: &Global, a: &Args) -> Result<Outcome, ErrorEnv> {
    let w = resolve(g, OP, None)?.expect("a named scope");
    if a.dry_run {
        return Ok(dry_run(g, &w.decl));
    }
    let works = recorded_works(&w.store)?;
    let mut b = all_batch(&w.decl, &works);
    drop_held_sessions(&w.store, &mut b)?;
    // With a forge source and not offline, the held pull requests not yet
    // merged are asked again. §FS-keep.7 item 1
    let mut noted = Vec::new();
    if w.decl.forge_enrolled && !g.offline {
        noted = push_prs(&w.decl, &w.store, &works, &mut b)?;
    }
    noted.extend(b.parts.iter().flat_map(|p| p.findings.clone()));
    let noting = |record: Option<&_>| {
        let f = noted
            .iter()
            .map(|(code, d)| Finding::new(code, record, None, d.clone()));
        f.collect::<Vec<_>>()
    };
    // An observed custodian tip is something to keep even with no item: it
    // is appended as a record without items. §FS-keep.7 item 1
    let observed = b
        .details
        .get("custodian_refs")
        .and_then(Value::as_array)
        .is_some_and(|t| !t.is_empty());
    if b.parts.is_empty() && b.failures.is_empty() && !observed {
        let r = ResultEnv::noop(OP, None, Vec::new(), noting(None));
        return Ok(finish_witness(g, &w, a.publish_witness, r));
    }
    let missed: Vec<String> = b
        .parts
        .iter()
        // A secrets or special transcript is reported by its omission
        // instead. §DF-secret-transcript-is-not-taken
        // §DF-special-transcript-is-not-opened
        .filter(|p| p.hold == Hold::Unheld && p.omitted.is_empty())
        .filter_map(|p| {
            Some(format!(
                "{}: {}",
                p.target,
                p.details.get("unheld")?.as_str()?
            ))
        })
        .collect();
    // An invocation record it cannot read may name a session it enrolls.
    // §FS-keep.7 item 4 §DF-unreadable-invocation-is-reported
    let unread: Vec<String> = b
        .parts
        .iter()
        .filter(|_| w.decl.sessions_enrolled)
        .filter(|p| p.details.get("kind") == Some(&json!("rhei")))
        .flat_map(|p| {
            rhei::unreadable(&p.files).into_iter().map(move |path| {
                format!(
                    "{}: {path} is unreadable, so the sessions it names are unknown",
                    p.target
                )
            })
        })
        .collect();
    // So is each session file it could not read. §DF-unreadable-session-file-is-a-gap
    let files: Vec<String> = b.parts.iter().flat_map(sessions::unreadable).collect();
    let c = commit(OP, &w, b)?;
    // Each session `--all` could not locate, or could not read the naming
    // record of, is a finding too. §FS-keep.7 item 4
    let found = missed
        .into_iter()
        .chain(unread)
        .chain(files)
        .map(|d| Finding::new("bytes_missing", Some(&c.record), None, d))
        .collect();
    let r = result(OP, &c)
        .missing(found)
        .noting(noting(Some(&c.record)));
    Ok(finish_witness(g, &w, a.publish_witness, r))
}

/// Publishes after custody; a failed publication is reported beside the
/// receipt, never instead of it. §FS-witness.3
fn finish_witness(g: &Global, w: &Writer, publish_too: bool, r: ResultEnv) -> Outcome {
    // A `HEAD` that is not yet durable is not published. §FS-append.2 item 4
    let later = (publish_too && r.unsynced.is_none())
        .then(|| {
            publish::publish(
                &w.store,
                &w.decl.witness_mode,
                w.decl.witness_path.as_deref(),
            )
        })
        .and_then(|p| p.err())
        .map(|d| ErrorEnv::new(OP, "witness_failed", d));
    Outcome::changed(g, &r, later)
}

/// `keep --publish-witness`: `{schema: "histor.publish.v1", witness}`.
/// §FS-witness.3 item 2
fn publish_only(g: &Global) -> Result<Outcome, ErrorEnv> {
    let w = resolve(g, OP, None)?.expect("a named scope");
    let s = publish::publish(
        &w.store,
        &w.decl.witness_mode,
        w.decl.witness_path.as_deref(),
    )
    .map_err(|d| ErrorEnv::new(OP, "witness_failed", d))?;
    let v = json!({
        "schema": "histor.publish.v1",
        "witness": {
            "state": s.state,
            "seq": s.seq.map(canonical::decimal),
            "head": s.head.as_ref().map(ToString::to_string),
        },
    });
    Ok(Outcome::answer(emit(g, &v)))
}

/// One entry of a disposal's fingerprint: target, path, what it is (a file's
/// mode, a deletion, the head, a failure), a source file's lstat and, when
/// its bytes were read, their SHA-256. `name` says where it is, for a
/// refusal's detail: a file's path on disk, `HEAD`, a target.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Line {
    target: String,
    path: Vec<u8>,
    what: String,
    stat: String,
    sha: String,
    name: String,
}

/// A disposal's fingerprint, one sorted line per entry.
type Print = Vec<Line>;

/// The first entry, in sorted order, whose `target`, `path`, `what` and
/// `field` differ between two fingerprints, and how it changed: a path's
/// `appeared`, `vanished` or `mode`, `label` for its `field`, or what an
/// entry such as `HEAD` was and is. `None` when they agree.
/// §FS-workspace.2 item 2 §FS-output.5
fn changed(before: &Print, after: &Print, field: fn(&Line) -> &str, label: &str) -> Option<String> {
    let key = |l: &Line| {
        (
            l.target.clone(),
            l.path.clone(),
            l.what.clone(),
            field(l).to_string(),
        )
    };
    let (was, now): (BTreeSet<_>, BTreeSet<_>) = (
        before.iter().map(key).collect(),
        after.iter().map(key).collect(),
    );
    let gone = before.iter().find(|l| !now.contains(&key(l)));
    let came = after.iter().find(|l| !was.contains(&key(l)));
    let (x, after_only) = match (gone, came) {
        (Some(g), Some(c)) if c < g => (c, true),
        (Some(g), _) => (g, false),
        (None, Some(c)) => (c, true),
        (None, None) => return None,
    };
    let other = if after_only { before } else { after };
    let how = match other.iter().find(|o| o.name == x.name) {
        None if after_only => "appeared".to_string(),
        None => "vanished".to_string(),
        Some(o) => {
            let (b, a) = if after_only { (o, x) } else { (x, o) };
            let shown = |w: &str| {
                if w.is_empty() {
                    "null".to_string()
                } else {
                    w.to_string()
                }
            };
            match () {
                _ if x.path.is_empty() => format!("{} to {}", shown(&b.what), shown(&a.what)),
                _ if a.what == "deleted" => "vanished".into(),
                _ if b.what == "deleted" => "appeared".into(),
                _ if a.what != b.what => "mode".into(),
                _ => label.into(),
            }
        }
    };
    Some(format!("{} changed during the inventory: {how}", x.name))
}

/// Where a disposal's boundary sits in `head`'s tree, as its field:
/// `prefix`, `prefix_b64` when not UTF-8, `prefix: null` outside git.
/// §FS-workspace.2 item 3 §DF-dispose-records-prefix
fn prefix_field(prefix: Option<&[u8]>) -> (&'static str, Value) {
    match prefix.map(path_field) {
        Some(("path", v)) => ("prefix", json!(v)),
        Some((_, v)) => ("prefix_b64", json!(v)),
        None => ("prefix", Value::Null),
    }
}

/// The parts of a disposal and their fingerprint, reading every source
/// file's bytes when `read`. §FS-workspace.2 §FS-keep.9
fn dispose_parts(
    d: &Declarations,
    dir: &Path,
    read: bool,
) -> Result<(Vec<Part>, Vec<Failure>, Print), Error> {
    let bound = workspace::inventory(d, dir)?;
    let mut b = Batch::new("");
    for r in &bound.roots {
        push_root(&mut b, r, &naming(d, r));
    }
    let boundary = bound.dir.to_string_lossy().to_string();
    let target = format!("workspace:{}", encode_component(&boundary));
    let mut p = Part::new(target.clone(), Hold::Held);
    p.files = bound.files;
    p.omitted = bound.omitted;
    let roots: Vec<String> = bound.roots.iter().map(Root::selector).collect();
    // What the worktree deleted from `head`. §FS-workspace.2 item 1 §DF-dispose-records-deletions
    let deleted: Vec<Value> = bound
        .deleted
        .iter()
        .map(|d| {
            let (k, v) = path_field(d);
            json!({ k: v })
        })
        .collect();
    let head = bound
        .head
        .as_ref()
        .map(|h| revisions::selector(&bound.format, h));
    let (prefix_key, prefix) = prefix_field(bound.prefix.as_deref());
    p.inventory = json!({
        "boundary": boundary, "repository": bound.repository, "roots": roots, "head": head,
        "deleted": deleted, prefix_key: prefix,
    });
    p.details.insert("kind".into(), json!("workspace"));
    p.details.insert("head".into(), json!(head));
    p.details.insert("boundary".into(), json!(boundary));
    p.details
        .insert("repository".into(), json!(bound.repository));
    p.details.insert("roots".into(), json!(roots));
    p.details.insert("deleted".into(), json!(deleted));
    p.details.insert(prefix_key.into(), prefix);
    // A head no tip holds is named with the refs that kept it, part of the
    // item's identity. §FS-workspace.2 item 3 §DF-dispose-names-unheld-head
    if let (Some(h), false) = (&head, bound.head_refs.is_empty()) {
        let on = json!(bound.head_refs);
        p.nodes.insert(h.clone(), json!({ "observed_on": on }));
        if let Value::Object(inv) = &mut p.inventory {
            inv.insert("head_observed_on".into(), on);
        }
    }
    // A held disposal observes its workspace, as a root's capture does its
    // own. §FS-workspace.2 §DF-dispose-covers-workspace
    p.coverage
        .push(coverage(&target, "workspace", "present", ""));
    for (path, e) in bound.missing {
        b.failures.push(Failure {
            path: Some(path),
            ..failure(target.clone(), e)
        });
    }
    b.parts.push(p);
    // Commits only HEAD or a local branch keeps are produced revisions of the
    // same record; disposal custody is strict. §FS-workspace.2 item 3
    if let Some(repository) = &bound.repository {
        let k = Ask {
            repo: bound.dir.clone(),
            repository: repository.clone(),
            format: bound.format.clone(),
            role: Role::Produced.as_str(),
            review: None,
            supersedes: None,
        };
        for (tip, refs) in bound.tips.iter().zip(&bound.tip_refs) {
            match revisions::revision(d, &k, tip)? {
                Revision::Part(mut p) => {
                    // The refs the tip was read under. §DF-dispose-observes-refs
                    revisions::observe(&mut p, refs.iter().cloned());
                    b.parts.push(*p);
                }
                Revision::Missing { target, detail } => b.failures.push(Failure {
                    target,
                    code: "custody_refused",
                    detail,
                    path: None,
                }),
            }
        }
    }
    let line = |t: &str, path: Vec<u8>, what: String, name: String| Line {
        target: t.to_string(),
        path,
        what,
        stat: String::new(),
        sha: String::new(),
        name,
    };
    let on_disk = |p: &[u8]| {
        bound
            .dir
            .join(std::ffi::OsStr::from_bytes(p))
            .to_string_lossy()
            .to_string()
    };
    let mut print: Print = Vec::new();
    for d in bound.deleted {
        let name = on_disk(&d);
        print.push(line(&target, d, "deleted".into(), name));
    }
    let head = head.unwrap_or_default();
    print.push(line(&target, Vec::new(), head, "HEAD".into()));
    for p in &b.parts {
        print.push(line(&p.target, Vec::new(), String::new(), p.target.clone()));
        // A file is its path, mode and bytes: a chmod alone is a change. Its
        // lstat is taken before its bytes are read. §FS-workspace.2 items 1 and 2
        for f in &p.files {
            let name = format!("{} {}", p.target, String::from_utf8_lossy(&f.path));
            let mut l = line(&p.target, f.path.clone(), f.mode.as_str().into(), name);
            if let Body::Path(src) = &f.body {
                l.stat = lstat(src);
                l.name = src.to_string_lossy().to_string();
            }
            if read {
                l.sha = f.body.sha256().unwrap_or_else(|e| e.detail);
            }
            print.push(l);
        }
    }
    for f in &b.failures {
        let name = format!("{} ({})", f.target, f.detail);
        print.push(line(&f.target, Vec::new(), f.detail.clone(), name));
    }
    print.sort();
    Ok((b.parts, b.failures, print))
}

/// A source file's size, modification and change times and inode: a write
/// or a replacement after its bytes were read changes them, so the listing
/// that follows the read sees it without reading it a third time.
/// §FS-workspace.2 item 2
fn lstat(p: &Path) -> String {
    use std::os::unix::fs::MetadataExt;
    match std::fs::symlink_metadata(p) {
        Ok(m) => format!(
            "{} {}.{} {}.{} {}:{}",
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
            m.dev(),
            m.ino()
        ),
        Err(e) => e.to_string(),
    }
}

/// Refuses a boundary holding a rhei root another authorized scope enrolls
/// and `decl` does not, before a byte is read; no `--scope` holds it all, so
/// no candidates. §FS-workspace.2 item 2 §DF-dispose-refuses-mixed-ownership
fn mixed_ownership(g: &Global, decl: &Declarations, dir: &Path) -> Result<(), ErrorEnv> {
    let others = |p: &Path| other_owners(g, OP, &decl.name, &|d| rhei::at_path(d, p).is_some());
    let foreign: Vec<String> = workspace::foreign_roots(decl, dir, &others)
        .into_iter()
        .map(|(root, by)| format!("{} ({})", root.display(), by.join(", ")))
        .collect();
    if foreign.is_empty() {
        return Ok(());
    }
    Err(ErrorEnv::new(
        OP,
        "scope_forbidden",
        format!(
            "scope {} does not own the rhei roots {} in the boundary: dispose each under \
             its owner and remove it first",
            decl.name,
            foreign.join(", ")
        ),
    ))
}

/// `keep --dispose DIR`: whole-boundary custody; deletes nothing. Unknown
/// ownership refuses before a byte is copied, and a boundary that changes
/// before the append refuses with `inventory_changed`. §FS-workspace.2
fn dispose(g: &Global, dir: &Path, a: &Args) -> Result<Outcome, ErrorEnv> {
    let w_work = a.work.as_deref().map(|s| work(OP, s)).transpose()?;
    let dir = std::fs::canonicalize(dir)
        .map_err(|e| ErrorEnv::new(OP, "bytes_missing", format!("{}: {e}", dir.display())))?;
    // DIR names a directory; anything else is a usage error before any scope
    // is resolved. §FS-workspace.2 §DF-dispose-takes-a-directory
    if !dir.is_dir() {
        return Err(usage(format!(
            "--dispose {} is not a directory: name the worktree or directory to dispose",
            dir.display()
        )));
    }
    let probe = |d: &Declarations| workspace::owns(d, &dir);
    let Some(w) = resolve(g, OP, Some(&probe))? else {
        return Err(ErrorEnv::new(
            OP,
            "ownership_unknown",
            format!("no authorized scope owns {}", dir.display()),
        ));
    };
    known_work(&w, w_work.as_ref())?;
    mixed_ownership(g, &w.decl, &dir)?;
    let (parts, failures, print) =
        dispose_parts(&w.decl, &dir, true).map_err(|e| ErrorEnv::from_store(OP, e))?;
    let mut b = Batch::new(
        w.decl
            .origins
            .first()
            .map_or(w.decl.name.clone(), |o| o.name.clone()),
    );
    b.parts = parts;
    b.failures = failures;
    // Every item is `part-of` the work. §FS-keep.3 item 5 §DF-dispose-takes-work
    b.work = w_work.into_iter().collect();
    b.allow_loss = a.allow_loss.clone();
    let (decl, again) = (w.decl.clone(), dir.clone());
    // The bytes are read again, then the boundary listed again: a path that
    // appeared, or a file written, during the read is seen.
    // §FS-workspace.2 item 2 §DF-dispose-lists-after-reading
    b.stable = Some(Box::new(move || {
        let read = dispose_parts(&decl, &again, true)?.2;
        let listed = dispose_parts(&decl, &again, false)?.2;
        // The detail names what changed, so the writer can be found.
        // §FS-output.5
        match changed(&print, &read, |l| &l.sha, "bytes")
            .or_else(|| changed(&read, &listed, |l| &l.stat, "written"))
        {
            None => Ok(()),
            Some(detail) => Err(Error::new("inventory_changed", detail)),
        }
    }));
    let c = commit(OP, &w, b)?;
    Ok(Outcome::changed(g, &result(OP, &c), None))
}
