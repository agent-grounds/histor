//! The one append of a keep or a begin. A call's targets become parts; the
//! parts become one tree, each under a top-level directory named by its
//! target, and one event body whose `details.identity` is the time-free
//! observation identity. Each file is read once, under the lock, hashed as it
//! is staged; a repeat of the same observation reuses the earlier record and
//! discards what it staged. §FS-keep.4 §FS-keep.9 §FS-append.1 §FS-append.3
//! §DF-capture-identity

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::SystemTime;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::rhei::VANISHED;
use super::served;
use crate::git;
use crate::model::ids::{hex, ObjectId, RecordId, WorkId};
use crate::model::trees::{check_omissions, omission, path_field, Entry, Mode, Tree};
use crate::store::chain::{self, Draft, Plan, Txn};
use crate::store::objects::Staged;
use crate::store::records::Kind;
use crate::store::{canonical, objects, random_hex, Error, Store};

/// The adapter version every body names.
pub const ADAPTER: &str = concat!("histor-", env!("CARGO_PKG_VERSION"));

/// What one part holds. §FS-output.3 item 2
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Held,
    Dependent,
    Unheld,
    Loss,
}

impl Hold {
    pub fn as_str(self) -> &'static str {
        match self {
            Hold::Held => "held",
            Hold::Dependent => "held_dependent",
            Hold::Unheld => "unheld",
            Hold::Loss => "loss",
        }
    }
}

/// One file of a part, at a path relative to the part's directory.
#[derive(Clone, Debug)]
pub struct File {
    pub path: Vec<u8>,
    pub kind: &'static str,
    pub mode: Mode,
    pub body: Body,
}

/// Where a file's bytes are: in memory, or in a source file that is read
/// once, under the lock, as it is staged, so its size never sets the memory a
/// keep needs. §FS-append.1 step 4
#[derive(Clone, Debug)]
pub enum Body {
    Bytes(Vec<u8>),
    Path(PathBuf),
}

impl Body {
    /// The bytes' SHA-256 in hex, streamed from a source file.
    pub fn sha256(&self) -> Result<String, Error> {
        match self {
            Body::Bytes(b) => Ok(sha(b)),
            Body::Path(p) => {
                let mut h = Sha256::new();
                std::io::copy(&mut open(p).map_err(|e| unopened(p, e))?, &mut h)
                    .map_err(|e| Error::io(&p.display().to_string(), e))?;
                Ok(hex(&h.finalize()))
            }
        }
    }

    /// The bytes themselves, for the small files a source parses.
    pub fn read(&self) -> Result<Vec<u8>, Error> {
        match self {
            Body::Bytes(b) => Ok(b.clone()),
            Body::Path(p) => fs::read(p).map_err(|e| Error::io(&p.display().to_string(), e)),
        }
    }
}

/// Opens a source file the inventory found, never through a symlink put in
/// its place.
fn open(p: &std::path::Path) -> std::io::Result<fs::File> {
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(p)
}

/// Why a source file cannot be opened: one that vanished or was replaced
/// since the inventory refuses with `inventory_changed`. §FS-append.1 step 4
fn unopened(p: &std::path::Path, e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ELOOP) {
        Error::new(
            "inventory_changed",
            format!("{} changed after the inventory", p.display()),
        )
    } else {
        Error::io(&p.display().to_string(), e)
    }
}

/// Stages one file under the lock; a directory names no object.
/// §FS-append.1 step 4 §FS-objects.2 item 3
fn stage(txn: &Txn<'_>, f: &File) -> Result<Option<Staged>, Error> {
    if f.mode == Mode::Directory {
        return Ok(None);
    }
    match &f.body {
        Body::Bytes(b) => txn.stage(&b[..]).map(Some),
        Body::Path(p) => txn.stage(open(p).map_err(|e| unopened(p, e))?).map(Some),
    }
}

/// Stages a part's files under the lock. A live root's file gone since the
/// inventory leaves the part, omitted as `vanished`, and refuses nothing,
/// unless the part's rows were read from it: that one refuses. The files
/// `scanned` names give the part its `served` rows as they are staged.
/// §FS-append.1 step 4 §FS-workspace.3 §DF-vanished-root-file-is-omitted
/// §FS-sources.8 item 1
fn stage_part(txn: &Txn<'_>, p: &mut Part) -> Result<Vec<Option<Staged>>, Error> {
    let mut staged = Vec::with_capacity(p.files.len());
    let mut held = Vec::with_capacity(p.files.len());
    let mut rows = Vec::new();
    for f in std::mem::take(&mut p.files) {
        let s = match &f.body {
            Body::Path(path) if p.live => match open(path) {
                Ok(file) => Some(txn.stage(file)?),
                Err(e)
                    if e.kind() == std::io::ErrorKind::NotFound && !p.pinned.contains(&f.path) =>
                {
                    p.omitted.push((f.path, VANISHED.into()));
                    continue;
                }
                Err(e) => return Err(unopened(path, e)),
            },
            // The models a session's transcripts name, read from the bytes
            // staged. §FS-sources.8 item 1 §DF-served-models
            Body::Path(path) if p.scanned.contains(&f.path) => {
                let mut t = served::Tee::new(open(path).map_err(|e| unopened(path, e))?);
                let s = txn.stage(&mut t)?;
                rows.extend(t.row(&f.path));
                Some(s)
            }
            _ => stage(txn, &f)?,
        };
        staged.push(s);
        held.push(f);
    }
    if !rows.is_empty() {
        p.details.insert("served".into(), Value::Array(rows));
    }
    p.files = held;
    Ok(staged)
}

impl File {
    /// An empty directory: mode `040000`, no object. §FS-objects.2 item 3
    pub fn directory(path: Vec<u8>) -> File {
        File {
            path,
            kind: "directory",
            mode: Mode::Directory,
            body: Body::Bytes(Vec::new()),
        }
    }
}

/// A custodian dependency `{custodian, repository, base}`. §FS-revisions.4 item 3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dep {
    pub custodian: String,
    pub repository: String,
    pub base: String,
}

/// A bundle built under the lock, only when the observation is new.
#[derive(Clone, Debug)]
pub struct BundleJob {
    pub repo: PathBuf,
    /// The bundle's directory under the target, its repo-key.
    /// §FS-keep.9 item 3 §FS-restore.2
    pub key: String,
    pub oid: String,
    pub base: Option<String>,
    pub format: String,
}

/// One target of a call.
#[derive(Clone, Debug)]
pub struct Part {
    /// The canonical selector, or `workspace:<path>` for a disposal's files.
    pub target: String,
    pub hold: Hold,
    pub files: Vec<File>,
    pub bundle: Option<BundleJob>,
    /// `(path relative to the part, reason)`. §FS-objects.3
    pub omitted: Vec<(Vec<u8>, String)>,
    pub dependencies: Vec<Dep>,
    /// What identifies the part beyond its files: for a git target its
    /// repository, format, oid, role, review and base. §DF-capture-identity
    pub inventory: Value,
    /// The item row's further fields in `details.items`. §FS-keep.9 item 2
    pub details: Map<String, Value>,
    pub coverage: Vec<Value>,
    pub relations: Vec<Value>,
    /// Facts about the target as a node, merged into `details.attributes`
    /// under its selector. §FS-trace.9 item 3
    pub attributes: Map<String, Value>,
    /// Facts about further nodes the part establishes, by selector, such as
    /// a root's runs or the ref a pull request's landed commits were observed
    /// on, as `{<selector>: {...}}`. §FS-trace.9 item 3 §FS-revisions.7 item 2
    pub nodes: Map<String, Value>,
    /// Model rows the part establishes, written to `details.models`.
    /// §FS-trace.5 §DF-models-from-accounting
    pub models: Vec<Value>,
    /// `(code, detail)` rows keep reports beside the receipt and never
    /// records, such as a landing its checkout could not tell. §FS-output.3
    /// item 6 §FS-revisions.7 item 1
    pub findings: Vec<(&'static str, String)>,
    /// Review rows the part establishes, written to `details.reviews`.
    /// §FS-trace.5 §DF-role-is-not-a-verdict
    pub reviews: Vec<Value>,
    /// A live rhei root's: a file gone when it is staged is omitted as
    /// `vanished` rather than refusing, unless it is `pinned`.
    /// §FS-workspace.3 §DF-vanished-root-file-is-omitted
    pub live: bool,
    /// The files a live root's rows are read from. §DF-vanished-root-file-is-omitted
    pub pinned: BTreeSet<Vec<u8>>,
    /// The files whose served models are read as they are staged, into the
    /// item row's `served`. §FS-sources.8 item 1
    pub scanned: BTreeSet<Vec<u8>>,
}

impl Part {
    pub fn new(target: impl Into<String>, hold: Hold) -> Part {
        Part {
            target: target.into(),
            hold,
            files: Vec::new(),
            bundle: None,
            omitted: Vec::new(),
            dependencies: Vec::new(),
            inventory: Value::Null,
            details: Map::new(),
            coverage: Vec::new(),
            relations: Vec::new(),
            attributes: Map::new(),
            nodes: Map::new(),
            models: Vec::new(),
            findings: Vec::new(),
            reviews: Vec::new(),
            live: false,
            pinned: BTreeSet::new(),
            scanned: BTreeSet::new(),
        }
    }
}

/// Merges one observation's facts about a node into what is known: the
/// `observed_on` ref names accumulate, sorted and without duplicates; any
/// other fact takes the newer value. §FS-trace.9 item 3 §FS-revisions.7 item 2
pub fn merge_attributes(slot: &mut Map<String, Value>, from: &Map<String, Value>) {
    for (k, v) in from {
        let merged = match (k.as_str(), slot.get(k), v) {
            ("observed_on", Some(Value::Array(old)), Value::Array(new)) => {
                let all: BTreeSet<&str> = old.iter().chain(new).filter_map(Value::as_str).collect();
                Value::Array(all.into_iter().map(|r| json!(r)).collect())
            }
            _ => v.clone(),
        };
        slot.insert(k.clone(), merged);
    }
}

/// A coverage row `{subject, source, state, reason}`; the append adds the
/// scope's `profile`. §FS-coverage.1 §FS-trace.5
pub fn coverage(subject: &str, source: &str, state: &str, reason: &str) -> Value {
    let reason = (!reason.is_empty()).then_some(reason);
    json!({"subject": subject, "source": source, "state": state, "reason": reason})
}

/// A relation `{from, type, to, basis, evidence}`. §FS-model.2 §FS-coverage.2
pub fn relation(from: &str, ty: &str, to: &str, basis: &str, evidence: Value) -> Value {
    json!({"from": from, "type": ty, "to": to, "basis": basis, "evidence": evidence})
}

/// Evidence `{record, object, locator}`. §FS-coverage.2
pub fn evidence(object: Option<&ObjectId>, locator: Option<&str>) -> Value {
    json!({"record": null, "object": object.map(ToString::to_string), "locator": locator})
}

/// What a call asks to append.
pub struct Request {
    pub kind: Kind,
    /// The verb, as the body's source kind.
    pub operation: &'static str,
    pub origin: String,
    pub observation: Option<String>,
    pub work: Vec<WorkId>,
    /// True when the works rewrite the items instead of containing them: a
    /// pre-push keep. §FS-hook.2 item 1
    pub rewrites: bool,
    pub policy: Value,
    pub parts: Vec<Part>,
    /// Further body details; part of the identity, so never a time.
    pub details: Map<String, Value>,
    /// Relations the record asserts beyond its items', such as a bound root
    /// `part-of` its work. Each follows from the work and details, so it
    /// stays out of the identity. §FS-begin.1 item 3
    pub relations: Vec<Value>,
    /// False for a bind: every launch appends. §FS-begin.1 item 3
    pub reuse: bool,
    /// Re-checks the source inventory after staging, before publishing.
    /// §FS-workspace.2 item 2
    pub stable: Option<Box<dyn Fn() -> Result<(), Error>>>,
    /// Re-checks, under the vault's lock before anything is staged, what the
    /// call decided from the chain before it took the lock, as a root's work.
    /// §FS-begin.2
    pub settled: Option<Box<Settled>>,
}

/// A re-check a capture runs under the vault's lock. §FS-begin.2
pub type Settled = dyn Fn(&Store) -> Result<(), Error>;

/// The appended or reused record and what each item holds.
#[derive(Clone, Debug)]
pub struct Committed {
    pub record: RecordId,
    pub new: bool,
    pub tree: Option<ObjectId>,
    pub policy: ObjectId,
    pub items: Vec<(String, Hold, Vec<Dep>)>,
    /// The body's `omitted` rows, which the receipt repeats. §FS-output.3 item 7
    pub omitted: Vec<Value>,
    /// `HEAD` names the record but fsyncing it failed. §FS-append.2 item 4
    pub unsynced: Option<Error>,
}

/// The tree's top-level directory of a target: its canonical selector with
/// `/` and `%` percent-encoded. §FS-keep.4
pub fn top(target: &str) -> String {
    target.replace('%', "%25").replace('/', "%2F")
}

/// The target a top-level directory names, the inverse of [`top`]: only
/// `%2F` and `%25` are escapes there; anything else is no target.
pub fn untop(dir: &str) -> Option<String> {
    let mut out = String::with_capacity(dir.len());
    let mut rest = dir;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        match rest.get(i..i + 3) {
            Some("%2F") => out.push('/'),
            Some("%25") => out.push('%'),
            _ => return None,
        }
        rest = &rest[i + 3..];
    }
    out.push_str(rest);
    (!out.is_empty()).then_some(out)
}

fn sha(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn canonical_bytes(v: &Value) -> Result<Vec<u8>, Error> {
    canonical::to_bytes(v).map_err(|d| Error::new("record_invalid", d))
}

fn full_path(part: &Part, rel: &[u8]) -> Vec<u8> {
    let mut p = top(&part.target).into_bytes();
    p.push(b'/');
    p.extend_from_slice(rel);
    p
}

/// A part as its identity sees it: everything but time and bundle bytes,
/// with each file named by the object it was staged as.
fn part_identity(p: &Part, staged: &[Option<Staged>]) -> Value {
    let files: Vec<Value> = p
        .files
        .iter()
        .zip(staged)
        .map(|(f, s)| {
            let (k, v) = path_field(&f.path);
            json!({k: v, "kind": f.kind, "mode": f.mode.as_str(), "object": s.as_ref().map(|s| s.id.hex())})
        })
        .collect();
    let omitted: Vec<Value> = p.omitted.iter().map(|(o, r)| omission(o, r)).collect();
    let mut v = json!({
        "target": p.target, "status": p.hold.as_str(), "files": files,
        "omitted": omitted, "inventory": p.inventory, "relations": p.relations,
    });
    // A session's served models are part of its inventory. §FS-sources.8 item 1
    if let Some(rows) = p.details.get("served") {
        v["served"] = rows.clone();
    }
    v
}

/// The time-free identity of a request holding `parts` with `details`.
/// §FS-append.3 §DF-capture-identity
fn identity(
    store: &Store,
    req: &Request,
    policy: &ObjectId,
    parts: Vec<Value>,
    details: &Map<String, Value>,
) -> Result<String, Error> {
    let work: Vec<String> = req.work.iter().map(ToString::to_string).collect();
    let v = json!({
        "schema": "histor.identity.v1",
        "kind": req.kind.as_str(),
        "scope": store.scope_id()?.hex(),
        "origin": req.origin,
        "observation": req.observation,
        "policy": policy.to_string(),
        "work": work,
        "parts": parts,
        "details": Value::Object(details.clone()),
    });
    Ok(sha(&canonical_bytes(&v)?))
}

/// The newest record of the same kind whose body carries this identity, or,
/// for a call adding no details, holds an item of each of `items`' identities;
/// none when a record newer than it observes one of the pull requests
/// `observes` names, so a repeat of an older observation appends.
/// §FS-keep.4 §FS-keep.9 item 1 §DF-pr-works-follow-the-newest-observation
fn repeat(
    txn: &Txn<'_>,
    kind: Kind,
    id: &str,
    items: Option<&[String]>,
    observes: &BTreeSet<&str>,
) -> Result<Option<RecordId>, Error> {
    let mut matched = false;
    let found = txn.find(|_, r| {
        let wanted = r.kind == kind || !observes.is_empty();
        let body = r.body.as_ref().filter(|_| wanted);
        let Some(v) = body.and_then(|b| canonical::parse(&txn.read_object(b).ok()?).ok()) else {
            return false;
        };
        let rows = v["details"]["items"].as_array();
        let held = |i: &String| rows.is_some_and(|rows| rows.iter().any(|r| r["identity"] == **i));
        matched = r.kind == kind
            && (v["details"]["identity"] == id
                || items.is_some_and(|items| items.iter().all(held)));
        let target = |r: &Value| r["target"].as_str().is_some_and(|t| observes.contains(t));
        let observed =
            rows.is_some_and(|rows| rows.iter().any(|r| r["kind"] == "forge" && target(r)));
        matched || observed
    })?;
    Ok(found.filter(|_| matched))
}

fn item_row(p: &Part, identity: &str) -> Value {
    let mut row = p.details.clone();
    row.insert("target".into(), json!(p.target));
    row.insert("identity".into(), json!(identity));
    row.insert("status".into(), json!(p.hold.as_str()));
    let deps: Vec<Value> = p
        .dependencies
        .iter()
        .map(|d| json!({"custodian": d.custodian, "repository": d.repository, "base": d.base}))
        .collect();
    row.insert("dependencies".into(), Value::Array(deps));
    Value::Object(row)
}

fn sorted(mut v: Vec<Value>) -> Vec<Value> {
    v.sort_by_key(|x| canonical::to_line(x).unwrap_or_default());
    v.dedup();
    v
}

/// Builds each pending bundle into its part's `bundle` file and returns the
/// `details.contains` rows of the blobs each carries. Runs under the lock,
/// only for a new observation. §FS-revisions.6 items 1 to 4
fn build_bundles(store: &Store, parts: &mut [Part]) -> Result<Vec<Value>, Error> {
    let mut rows = Vec::new();
    for p in parts.iter_mut() {
        let Some(job) = p.bundle.take() else {
            continue;
        };
        let tag = random_hex(8)?;
        let built = git::bundle::build(
            &job.repo,
            &job.oid,
            job.base.as_deref(),
            &job.format,
            &store.vault.tmp(),
            &tag,
        )
        .map_err(|d| Error::new("custody_refused", d))?;
        let pre: Vec<Value> = built.prerequisites.iter().map(|o| json!(o)).collect();
        p.details.insert("prerequisites".into(), Value::Array(pre));
        let container = objects::hash(&built.bytes).to_string();
        for b in &built.blobs {
            rows.push(json!({"container": container, "member": format!("object:{b}")}));
        }
        p.files.push(File {
            path: format!("{}/bundle", job.key).into_bytes(),
            kind: "bundle",
            mode: Mode::File,
            body: Body::Bytes(built.bytes),
        });
    }
    Ok(rows)
}

/// A body never registers an erased member: a container holding one would
/// re-import the erased bytes inside it, and containers are held whole, so
/// the call refuses `erased`. Checked here, under the lock, against the
/// erasures an erase just committed. §FS-erase.3 item 2 §FS-keep.6 item 5
/// §FS-revisions.6 item 4
fn refuse_erased_members(txn: &Txn<'_>, rows: &[Value]) -> Result<(), Error> {
    for row in rows {
        let id = |k| row.get(k).and_then(Value::as_str).and_then(ObjectId::parse);
        if let Some(m) = id("member").filter(|m| txn.erasures().targets.contains(m)) {
            let c = id("container").map_or_else(String::new, |c| format!(" in {c}"));
            return Err(Error::new(
                "erased",
                format!("member {m}{c} is erased and is not re-imported"),
            ));
        }
    }
    Ok(())
}

/// Appends the request as one record, or reuses the record of the same
/// observation. §FS-keep.4 §FS-append.1 §FS-append.3
pub fn commit(store: &Store, mut req: Request) -> Result<Committed, Error> {
    // Each item is `part-of` the works the call associates, the assertion
    // trace and restore reach it by. §FS-keep.3 item 5 §FS-trace.9 item 1
    // A pushing work `rewrites` the heads instead. §FS-hook.2 item 1
    for p in &mut req.parts {
        for w in &req.work {
            let w = w.to_string();
            let (from, ty, to) = if req.rewrites {
                (w.as_str(), "rewrites", p.target.as_str())
            } else {
                (p.target.as_str(), "part-of", w.as_str())
            };
            let r = relation(from, ty, to, "declared", evidence(None, None));
            p.relations.push(r);
        }
    }
    let policy = objects::hash(&canonical_bytes(&req.policy)?);
    let items: Vec<(String, Hold, Vec<Dep>)> = req
        .parts
        .iter()
        .map(|p| (p.target.clone(), p.hold, p.dependencies.clone()))
        .collect();
    let mut omitted_rows = Vec::new();
    let appended = chain::append(store, |txn: &mut Txn<'_>| -> Result<Plan, Error> {
        if let Some(settled) = &req.settled {
            settled(store)?;
        }
        let contains = req.details.get("contains").and_then(Value::as_array);
        refuse_erased_members(txn, contains.map_or(&[], Vec::as_slice))?;
        // Each file is read once, here, and hashed as it is staged: the
        // identity names exactly the bytes held. §FS-append.1 step 4
        let staged = req
            .parts
            .iter_mut()
            .map(|p| stage_part(txn, p))
            .collect::<Result<Vec<Vec<Option<Staged>>>, Error>>()?;
        // The identity covers every part's omissions, a file staging found
        // gone among them, so a matched record's body lists these same rows.
        // §FS-objects.3 §DF-capture-identity
        let omitted: Vec<(Vec<u8>, String)> = req
            .parts
            .iter()
            .flat_map(|p| p.omitted.iter().map(|(o, r)| (full_path(p, o), r.clone())))
            .collect();
        omitted_rows = sorted(omitted.iter().map(|(p, r)| omission(p, r)).collect());
        let parts: Vec<Value> = req
            .parts
            .iter()
            .zip(&staged)
            .map(|(p, s)| part_identity(p, s))
            .collect();
        // Each item's identity is the one a call keeping it alone would carry.
        let item_ids: Vec<String> = parts
            .iter()
            .map(|p| identity(store, &req, &policy, vec![p.clone()], &Map::new()))
            .collect::<Result<_, _>>()?;
        let identity = identity(store, &req, &policy, parts, &req.details)?;
        let alone = (req.details.is_empty() && !item_ids.is_empty()).then_some(item_ids.as_slice());
        if req.reuse {
            // A pull request's observation repeats only its newest one.
            // §FS-keep.4 §DF-pr-works-follow-the-newest-observation
            let observes: BTreeSet<&str> = req
                .parts
                .iter()
                .filter(|p| p.details.get("kind") == Some(&json!("forge")))
                .map(|p| p.target.as_str())
                .collect();
            if let Some(id) = repeat(txn, req.kind, &identity, alone, &observes)? {
                // A repeat's receipt answers the same inventory, so it is
                // checked the same. §FS-workspace.2 item 2
                if let Some(stable) = &req.stable {
                    stable()?;
                }
                // Its bytes repair a held copy that is missing or corrupt.
                // §FS-append.3 item 4
                for s in staged.into_iter().flatten().flatten() {
                    txn.repair(s)?;
                }
                return Ok(Plan::Reuse(id));
            }
        }
        let bundled = build_bundles(store, &mut req.parts)?;
        refuse_erased_members(txn, &bundled)?;
        let mut entries = Vec::new();
        for (p, staged) in req.parts.iter().zip(staged) {
            let mut staged = staged.into_iter();
            for f in &p.files {
                // A bundle built above was not staged with the inventory.
                let s = match staged.next() {
                    Some(s) => s,
                    None => stage(txn, f)?,
                };
                let bytes = s.as_ref().map_or(0, |s| s.len);
                let object = s.map(|s| txn.publish(s)).transpose()?;
                entries.push(Entry {
                    path: full_path(p, &f.path),
                    kind: f.kind.to_string(),
                    mode: f.mode,
                    object,
                    bytes,
                });
            }
        }
        let tree = if entries.is_empty() {
            None
        } else {
            let t = Tree::new(entries).map_err(|d| Error::new("record_invalid", d))?;
            let paths: Vec<Vec<u8>> = omitted.iter().map(|(p, _)| p.clone()).collect();
            check_omissions(&t, &paths).map_err(|d| Error::new("record_invalid", d))?;
            Some(txn.put_json(&t.to_value())?)
        };
        if let Some(stable) = &req.stable {
            stable()?;
        }
        let mut details = req.details.clone();
        // The bundles' rows follow from their bytes, so they join the body
        // and stay out of the identity. §FS-revisions.6 item 4
        if !bundled.is_empty() {
            let rows = details.entry("contains").or_insert_with(|| json!([]));
            rows.as_array_mut().expect("contains rows").extend(bundled);
        }
        details.insert("identity".into(), json!(identity));
        details.insert(
            "items".into(),
            Value::Array(
                req.parts
                    .iter()
                    .zip(&item_ids)
                    .map(|(p, id)| item_row(p, id))
                    .collect(),
            ),
        );
        let mut attributes: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for p in &req.parts {
            let own = std::iter::once((&p.target, &p.attributes));
            let further = p
                .nodes
                .iter()
                .filter_map(|(k, v)| Some((k, v.as_object()?)));
            for (node, a) in own.chain(further) {
                if !a.is_empty() {
                    merge_attributes(attributes.entry(node.clone()).or_default(), a);
                }
            }
        }
        if !attributes.is_empty() {
            let a = attributes.into_iter().map(|(k, v)| (k, Value::Object(v)));
            details.insert("attributes".into(), Value::Object(a.collect()));
        }
        let models: Vec<Value> = req.parts.iter().flat_map(|p| p.models.clone()).collect();
        if !models.is_empty() {
            details.insert("models".into(), Value::Array(models));
        }
        let reviews: Vec<Value> = req.parts.iter().flat_map(|p| p.reviews.clone()).collect();
        if !reviews.is_empty() {
            details.insert("reviews".into(), Value::Array(reviews));
        }
        let body = json!({
            "schema": "histor.event.v1",
            "source": {
                "origin": req.origin, "kind": req.operation,
                "native_id": null, "adapter_version": ADAPTER,
            },
            "observed_at": canonical::utc_time(SystemTime::now()),
            "source_event_id": req.observation,
            "relations": sorted(req.parts.iter().flat_map(|p| p.relations.clone())
                .chain(req.relations.iter().cloned()).collect()),
            "coverage": sorted(req.parts.iter().flat_map(|p| p.coverage.clone()).map(|mut c| {
                c["profile"] = req.policy["scope"]["coverage"]["profile"].clone();
                c
            }).collect()),
            "omitted": omitted_rows.clone(),
            "details": Value::Object(details),
        });
        let mut draft = Draft::new(req.kind);
        draft.work = req.work.clone();
        draft.policy = Some(txn.put_json(&req.policy)?);
        draft.tree = tree;
        draft.body = Some(txn.put_json(&body)?);
        Ok(Plan::Append(draft))
    })?;
    let appended = appended.ok_or_else(|| Error::new("io_failed", "nothing was appended"))?;
    let tree = store.record(&appended.record)?.tree;
    Ok(Committed {
        record: appended.record,
        new: appended.new,
        tree,
        policy,
        items,
        omitted: omitted_rows,
        unsynced: appended.unsynced,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_level_directories_encode_slash_and_percent() {
        assert_eq!(top("rhei:local/abc"), "rhei:local%2Fabc");
        assert_eq!(top("session:o/h/a%2Fb"), "session:o%2Fh%2Fa%252Fb");
        assert_eq!(top("git:sha1:ab"), "git:sha1:ab");
        for t in [
            "rhei:local/abc",
            "session:o/h/a%2Fb",
            "pr:h/o/r#7",
            "workspace:%2Fsrv%2Fx",
        ] {
            assert_eq!(untop(&top(t)).as_deref(), Some(t));
        }
        assert_eq!(untop("a%3Ab"), None);
    }

    /// §FS-sources.8 item 1 §FS-append.3: a session's `served` rows are part
    /// of its identity, so a capture held before histor read them, which
    /// records none, is no repeat of one that reads them.
    #[test]
    fn served_rows_are_part_of_a_parts_identity() {
        let mut p = Part::new("session:local/claude-code/s", Hold::Held);
        let bare = part_identity(&p, &[]);
        let row = json!({"transcript": "claude-code/s.jsonl", "models": ["m"]});
        p.details.insert("served".into(), json!([row]));
        assert_ne!(part_identity(&p, &[]), bare);
    }
}
