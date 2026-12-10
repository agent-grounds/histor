//! Rhei roots: where they are, who they are, and the explicit inventory of
//! what each keeps — the plan, tasks, machine, scripts, lay records, results,
//! transitions, accounting, captures, logs, recorded prompts and configs —
//! with every omission's reason. The native verifier is `native.rs`'s.
//! §FS-workspace.1 §FS-keep.6 §FS-sources.5 §DF-root-identity

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::capture::{coverage, evidence, Body, File};
use super::scope::{Declarations, Origin};
use super::{panta, pinned, spawns, started};
use crate::model::ids::{encode_component, hex, ObjectId};
use crate::model::trees::Mode;
use crate::store::{canonical, objects, Error};

pub use super::native::{verify_staged, Native};

/// One enrolled rhei root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub origin: String,
    pub origin_id: String,
    pub id: String,
    pub path: PathBuf,
    /// The plan-root pattern it was found under.
    pub locator: String,
}

impl Root {
    /// `rhei:<origin>/<root-id>`. §FS-identifiers.1
    pub fn selector(&self) -> String {
        format!("rhei:{}/{}", encode_component(&self.origin), self.id)
    }

    /// `rhei:<origin>/<root-id>/run/<run-id>`. §FS-identifiers.1
    pub fn run_selector(&self, run: &str) -> String {
        format!("{}/run/{}", self.selector(), encode_component(run))
    }

    /// `rhei:<origin>/<root-id>/invocation/<record>`. §FS-identifiers.1
    pub fn invocation_selector(&self, record: &str) -> String {
        format!(
            "{}/invocation/{}",
            self.selector(),
            encode_component(record)
        )
    }

    /// `rhei:<origin>/<root-id>/spawn/<record>`. §FS-identifiers.1
    pub fn spawn_selector(&self, record: &str) -> String {
        format!("{}/spawn/{}", self.selector(), encode_component(record))
    }
}

/// `*` and `?` within one path component.
fn wildcard(pat: &[u8], s: &[u8]) -> bool {
    match (pat.first(), s.first()) {
        (None, None) => true,
        (Some(b'*'), _) => wildcard(&pat[1..], s) || (!s.is_empty() && wildcard(pat, &s[1..])),
        (Some(b'?'), Some(_)) => wildcard(&pat[1..], &s[1..]),
        (Some(a), Some(b)) if a == b => wildcard(&pat[1..], &s[1..]),
        _ => false,
    }
}

fn path_matches(pattern: &str, path: &Path) -> bool {
    let p: Vec<&str> = pattern.split('/').filter(|c| !c.is_empty()).collect();
    let s: Vec<&[u8]> = path
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(n) => Some(n.as_bytes()),
            _ => None,
        })
        .collect();
    p.len() == s.len() && p.iter().zip(&s).all(|(a, b)| wildcard(a.as_bytes(), b))
}

pub fn sorted_dir(dir: &Path) -> Vec<fs::DirEntry> {
    let mut v: Vec<fs::DirEntry> = fs::read_dir(dir).into_iter().flatten().flatten().collect();
    v.sort_by(|a, b| a.file_name().as_bytes().cmp(b.file_name().as_bytes()));
    v
}

/// Expands a plan-root pattern into existing directories, in byte order.
/// §FS-scope-file.4 item 1
pub fn expand(pattern: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = candidates(pattern)
        .into_iter()
        .filter(|p| p.is_dir())
        .filter_map(|p| fs::canonicalize(p).ok())
        .collect();
    out.sort_by(|a, b| a.as_os_str().as_bytes().cmp(b.as_os_str().as_bytes()));
    out.dedup();
    out
}

/// Expands a pattern into the existing regular files it matches, in byte
/// order. §FS-scope-file.3 item 4
pub fn expand_files(pattern: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = candidates(pattern)
        .into_iter()
        .filter(|p| p.is_file())
        .collect();
    out.sort_by(|a, b| a.as_os_str().as_bytes().cmp(b.as_os_str().as_bytes()));
    out
}

/// The paths a pattern names, `*` and `?` matching within one component.
fn candidates(pattern: &str) -> Vec<PathBuf> {
    let mut cur = vec![PathBuf::from(if pattern.starts_with('/') {
        "/"
    } else {
        "."
    })];
    for comp in pattern.split('/').filter(|c| !c.is_empty()) {
        let mut next = Vec::new();
        for dir in &cur {
            if comp.contains(['*', '?']) {
                for e in sorted_dir(dir) {
                    if wildcard(comp.as_bytes(), e.file_name().as_bytes()) {
                        next.push(e.path());
                    }
                }
            } else {
                next.push(dir.join(comp));
            }
        }
        cur = next;
    }
    cur
}

/// A `*.rhei.md` plan, a regular file. §FS-workspace.1
fn is_plan(e: &fs::DirEntry) -> bool {
    e.file_name().as_bytes().ends_with(b".rhei.md") && e.file_type().is_ok_and(|t| t.is_file())
}

/// A root directly holds a `*.rhei.md` plan. §FS-workspace.1
pub fn is_root(dir: &Path) -> bool {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| is_plan(&e))
}

/// The roots under `dir` at any depth, not entering a root and following no
/// symbolic link, so the walk ends. Every other directory is entered,
/// whatever its name: a hidden one, or one named `runtime`, `target` or
/// `node_modules`, may hold a root that a keep by path enrolls. A directory
/// holding a plan is a root only where `within` holds (under a plan root);
/// elsewhere it is no root and the search enters it. §FS-workspace.1
pub fn find_roots(dir: &Path, within: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
    let entries = sorted_dir(dir);
    if entries.iter().any(is_plan) && within(dir) {
        out.push(dir.to_path_buf());
        return;
    }
    for e in entries {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            find_roots(&e.path(), within, out);
        }
    }
}

/// The root id: 32 hex digits of the SHA-256 of the origin id and the
/// directory's inode and birth time. §DF-root-identity
pub fn root_id(origin_id: &str, dir: &Path) -> Result<String, String> {
    let m = fs::metadata(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let born = m
        .created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().to_string())
        .unwrap_or_default();
    let text = format!("histor.rhei-root.v1\n{origin_id}\n{}\n{born}\n", m.ino());
    Ok(hex(&Sha256::digest(text.as_bytes()))[..32].to_string())
}

fn excluded(origin: &Origin, path: &Path) -> bool {
    origin.exclude.iter().any(|x| path_matches(x, path))
}

/// Every enrolled root of the scope: each origin's plan roots, expanded in
/// byte order, each root once, found by the first pattern that finds it.
/// §FS-keep.7 item 1 §FS-scope-file.4 item 1 §DF-root-found-once
pub fn roots(decl: &Declarations) -> Vec<Root> {
    let mut out: Vec<Root> = Vec::new();
    for o in &decl.origins {
        for pattern in &o.plan_roots {
            for plan_root in expand(pattern) {
                let mut found = Vec::new();
                find_roots(&plan_root, &|_| true, &mut found);
                for path in found.into_iter().filter(|p| !excluded(o, p)) {
                    if let Ok(id) = root_id(&o.id, &path) {
                        if out.iter().any(|r| r.origin == o.name && r.id == id) {
                            continue;
                        }
                        out.push(Root {
                            origin: o.name.clone(),
                            origin_id: o.id.clone(),
                            id,
                            path,
                            locator: pattern.clone(),
                        });
                    }
                }
            }
        }
    }
    out
}

/// The enrolled root at a local path, if it is one. §FS-keep.2 item 1
pub fn at_path(decl: &Declarations, path: &Path) -> Option<Root> {
    let path = fs::canonicalize(path).ok()?;
    if !is_root(&path) {
        return None;
    }
    for o in &decl.origins {
        for pattern in &o.plan_roots {
            if expand(pattern).iter().any(|r| path.starts_with(r)) && !excluded(o, &path) {
                return Some(Root {
                    origin: o.name.clone(),
                    origin_id: o.id.clone(),
                    id: root_id(&o.id, &path).ok()?,
                    path,
                    locator: pattern.clone(),
                });
            }
        }
    }
    None
}

/// The enrolled root `rhei:<origin>/<id>`.
pub fn by_id(decl: &Declarations, origin: &str, id: &str) -> Option<Root> {
    roots(decl)
        .into_iter()
        .find(|r| r.origin == origin && r.id == id)
}

/// A session an invocation record names. §FS-sources.3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub harness: String,
    pub native_id: String,
    pub store_path: Option<PathBuf>,
    /// The run its naming invocation record names. §DF-runs-from-accounting
    pub run: Option<String>,
    /// The naming invocation record, relative to the root.
    pub invocation: String,
    pub invocation_sha: String,
}

impl Session {
    /// `session:<origin>/<harness>/<native-id>`. §FS-identifiers.1
    pub fn selector(&self, origin: &str) -> String {
        session_selector(origin, &self.harness, &self.native_id)
    }
}

fn session_selector(origin: &str, harness: &str, native_id: &str) -> String {
    format!(
        "session:{}/{}/{}",
        encode_component(origin),
        encode_component(harness),
        encode_component(native_id)
    )
}

/// An id a record field names: a non-empty string. An empty one names
/// nothing, as an absent one does, so no selector histor prints has an empty
/// component. §FS-identifiers.2 §DF-empty-id-names-none
pub fn id_of(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}

/// The harness an invocation record names: `agent_family`, else `agent`.
/// §DF-session-harness-is-the-family §DF-empty-id-names-none
pub(super) fn harness(v: &Value) -> Option<&str> {
    id_of(&v["agent_family"]).or(id_of(&v["agent"]))
}

/// The bytes of the root's record at `path` as the root's walk holds it: a
/// regular file's, read through no symbolic link and never blocking, and
/// none for a link, which is no JSON object, or for anything else, as a
/// FIFO, which is never opened. §FS-sources.1 §FS-workspace.1
/// §DF-record-read-as-held
pub fn read_record(path: &Path) -> Option<Vec<u8>> {
    let mut f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The sessions a root's accounting names, from
/// `runtime/accounting/invocations/*.json`: the harness, `cli_session.id` and
/// an absolute `cli_session.store_path`. The harness is `agent_family`, or `agent` in a
/// record written before rhei recorded the family; the agent slot itself
/// never names a session. §FS-sources.3 §DF-session-harness-is-the-family
/// A session several records name is one, from the first record in byte
/// order that names an absolute transcript path, else the first.
/// §DF-session-named-once §DF-relative-store-path-names-none
pub fn accounting_sessions(root: &Path) -> Vec<Session> {
    let dir = root.join("runtime/accounting/invocations");
    let mut out: Vec<Session> = Vec::new();
    for e in sorted_dir(&dir) {
        let name = e.file_name();
        if !name.as_bytes().ends_with(b".json") {
            continue;
        }
        // Only a record the root holds as a file names a session. §FS-sources.1
        let Some(bytes) = read_record(&e.path()) else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let (Some(harness), Some(id)) = (harness(&v), id_of(&v["cli_session"]["id"])) else {
            continue;
        };
        let s = Session {
            harness: harness.into(),
            native_id: id.into(),
            // Only an absolute path names a transcript: a relative one is
            // never joined to the working directory. §FS-sources.2
            // §DF-relative-store-path-names-none
            store_path: v["cli_session"]["store_path"]
                .as_str()
                .map(PathBuf::from)
                .filter(|p| p.is_absolute()),
            run: id_of(&v["run_id"]).map(String::from),
            invocation: format!(
                "runtime/accounting/invocations/{}",
                String::from_utf8_lossy(name.as_bytes())
            ),
            invocation_sha: hex(&Sha256::digest(&bytes)),
        };
        match out
            .iter_mut()
            .find(|k| k.harness == s.harness && k.native_id == s.native_id)
        {
            None => out.push(s),
            Some(k) if k.store_path.is_none() && s.store_path.is_some() => *k = s,
            Some(_) => {}
        }
    }
    out
}

const INVOCATIONS: &[u8] = b"runtime/accounting/invocations/";

/// A run a root's held records name. §FS-sources.1 §DF-runs-from-accounting
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: String,
    /// The `task_id`s its invocation records name, sorted and distinct.
    pub tasks: Vec<String>,
    /// The record that names it, relative to the root: its first invocation
    /// record, else `runtime/run.json`, else its first run report.
    pub evidence: String,
    pub evidence_sha: String,
}

/// The runs a root's held files name: each `run_id` of an invocation record
/// in `runtime/accounting/invocations/`, with the `task_id`s those records
/// name, the `id` of `runtime/run.json`, and the run id of each history
/// report in `runtime/run-reports/`. §FS-sources.1
/// §DF-runs-from-accounting §DF-runs-from-run-reports
pub fn runs(files: &[File]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let named = files
        .iter()
        .filter(|f| is_invocation(&f.path))
        .chain(files.iter().filter(|f| f.path == b"runtime/run.json"));
    for f in named {
        let Ok(bytes) = f.body.read() else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let invocation = f.path.starts_with(INVOCATIONS);
        let Some(run) = id_of(if invocation { &v["run_id"] } else { &v["id"] }) else {
            continue;
        };
        let i = match out.iter().position(|r| r.id == run) {
            Some(i) => i,
            None => {
                out.push(Run {
                    id: run.into(),
                    tasks: Vec::new(),
                    evidence: String::from_utf8_lossy(&f.path).into_owned(),
                    evidence_sha: hex(&Sha256::digest(&bytes)),
                });
                out.len() - 1
            }
        };
        if let Some(t) = id_of(&v["task_id"]).filter(|_| invocation) {
            if !out[i].tasks.iter().any(|x| x == t) {
                out[i].tasks.push(t.into());
            }
        }
    }
    // A run only its history report names is still a run. §DF-runs-from-run-reports
    for (f, run) in files.iter().filter_map(|f| Some((f, report_run(&f.path)?))) {
        if out.iter().any(|r| r.id == run) {
            continue;
        }
        let Ok(bytes) = f.body.read() else {
            continue;
        };
        out.push(Run {
            id: run,
            tasks: Vec::new(),
            evidence: String::from_utf8_lossy(&f.path).into_owned(),
            evidence_sha: hex(&Sha256::digest(&bytes)),
        });
    }
    for r in &mut out {
        r.tasks.sort();
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// The tasks of each session a root's held invocation records name, by the
/// session's selector: the distinct `task_id`s of the records that name it,
/// sorted, and no entry for a session they name no task of. §FS-sources.1
/// §DF-session-names-its-tasks
pub fn session_tasks(files: &[File], origin: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for f in files.iter().filter(|f| is_invocation(&f.path)) {
        let Ok(bytes) = f.body.read() else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let (Some(h), Some(id)) = (harness(&v), id_of(&v["cli_session"]["id"])) else {
            continue;
        };
        let tasks = out.entry(session_selector(origin, h, id)).or_default();
        tasks.extend(id_of(&v["task_id"]).map(String::from));
    }
    out.retain(|_, tasks| !tasks.is_empty());
    out
}

/// The run id a history report `runtime/run-reports/<timestamp>-<run-id>.md`
/// names: its file name's stem after the last `-`; an empty one names none.
/// §FS-sources.1 §DF-runs-from-run-reports
fn report_run(path: &[u8]) -> Option<String> {
    let name = path.strip_prefix(b"runtime/run-reports/".as_slice())?;
    let stem = name.strip_suffix(b".md".as_slice())?;
    if stem.contains(&b'/') {
        return None;
    }
    let (_, id) = std::str::from_utf8(stem).ok()?.rsplit_once('-')?;
    Some(id.to_owned()).filter(|id| !id.is_empty())
}

/// Whether a root-relative path is one of the root's invocation records.
pub fn is_invocation(path: &[u8]) -> bool {
    path.strip_prefix(INVOCATIONS)
        .is_some_and(|n| n.ends_with(b".json") && !n.contains(&b'/'))
}

/// The paths of a root's held invocation records that are not a JSON object,
/// as one a crash truncated, in path order. Such a record establishes no run,
/// task, session or model row, so it is reported instead of skipped.
/// §FS-sources.1 §FS-keep.7 item 4 §DF-unreadable-invocation-is-reported
pub fn unreadable(files: &[File]) -> Vec<String> {
    files
        .iter()
        .filter(|f| is_invocation(&f.path))
        .filter(|f| {
            let v = f.body.read().map(|b| serde_json::from_slice::<Value>(&b));
            !matches!(v, Ok(Ok(Value::Object(_))))
        })
        .map(|f| String::from_utf8_lossy(&f.path).into_owned())
        .collect()
}

/// A root's model rows, from its held invocation records in path order: one
/// per distinct (run, `state`, `model`, harness), a missing field `null`, with
/// the record count, the exact sum of the USD-priced records' `amount_micro`
/// (`null` when none is priced), the count of the others, the sessions the
/// records name and the first record as evidence. `subject` is the run the
/// records name, or the root when they name none; `root` is the root's
/// selector, so trace keeps only the newest capture's rows. §FS-sources.1
/// §FS-coverage.6 §DF-models-from-accounting §DF-model-row-names-its-run
pub fn models(files: &[File], root: &Root) -> Vec<Value> {
    type Key = (String, Option<String>, Option<String>, Option<String>);
    struct Row {
        invocations: u64,
        known: Option<u128>,
        unknown: u64,
        sessions: BTreeSet<String>,
        evidence: Value,
    }
    let mut rows: BTreeMap<Key, Row> = BTreeMap::new();
    let judged = started::judged(files);
    let contested = judged.contested();
    for f in files.iter().filter(|f| is_invocation(&f.path)) {
        let Ok(bytes) = f.body.read() else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let text = |k: &str| v[k].as_str().map(String::from);
        let h = harness(&v);
        let subject = id_of(&v["run_id"]).map_or_else(|| root.selector(), |r| root.run_selector(r));
        // Neither of two models that disagree is claimed, nor one no start
        // record of its own holds. §DF-model-matches-its-start-record
        // §DF-record-names-its-own-start-record
        let path = String::from_utf8_lossy(&f.path);
        let model = text("model").filter(|_| !contested.contains(path.as_ref()));
        let key = (subject, text("state"), model, h.map(String::from));
        let row = rows.entry(key).or_insert_with(|| Row {
            invocations: 0,
            known: None,
            unknown: 0,
            sessions: BTreeSet::new(),
            evidence: evidence(
                ObjectId::from_hex(&hex(&Sha256::digest(&bytes))).as_ref(),
                Some(&path),
            ),
        });
        row.invocations += 1;
        let p = &v["pricing"];
        let usd = p["status"] == "priced" && p["currency"] == "USD";
        match p["amount_micro"].as_u64().filter(|_| usd) {
            Some(n) => row.known = Some(row.known.unwrap_or(0) + u128::from(n)),
            None => row.unknown += 1,
        }
        if let (Some(h), Some(id)) = (h, id_of(&v["cli_session"]["id"])) {
            row.sessions.insert(session_selector(&root.origin, h, id));
        }
    }
    rows.into_iter()
        .map(|((subject, role, model, harness), r)| {
            json!({"subject": subject, "root": root.selector(),
                   "role": role, "model": model, "harness": harness,
                   "source_unit": "invocation", "invocations": r.invocations.to_string(),
                   "known_micro_usd": r.known.map(|n| n.to_string()),
                   "unknown_count": r.unknown.to_string(), "prompts": [],
                   "transcripts": r.sessions, "evidence": r.evidence})
        })
        .collect()
}

/// A root's held files, omissions and coverage.
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub files: Vec<File>,
    pub omitted: Vec<(Vec<u8>, String)>,
    pub coverage: Vec<Value>,
    pub latest: Option<SystemTime>,
    /// Files whose bytes could not be read, each lost alone. §FS-workspace.3
    pub lost: Vec<(Vec<u8>, Error)>,
    /// The files the rows are read from. §DF-vanished-root-file-is-omitted
    pub pinned: BTreeSet<Vec<u8>>,
}

/// Why a path is left out, or `None` to hold it. §FS-workspace.1
pub fn omit_reason(rel: &[u8], is_dir: bool) -> Option<&'static str> {
    let name = rel.rsplit(|b| *b == b'/').next().unwrap_or(rel);
    let under_runtime = rel.starts_with(b"runtime/");
    Some(match name {
        b".git" => "git-repository",
        _ if rel == b".rhei" => "coordination-state",
        _ if name.ends_with(b".lock") => "lock",
        b"target" | b"node_modules" | b"__pycache__" if is_dir => "build-output",
        _ if under_runtime && name.ends_with(b".html") => "rendered-dashboard",
        b"scratch" | b"repro" if is_dir => "repro-scratch",
        _ if is_secret(name) => "secret",
        _ => return None,
    })
}

/// Credentials and secrets files are never taken; they are recognized by
/// their whole file name, so a source file such as `credentials.rs` is not
/// one. §FS-privacy.3
pub fn is_secret(name: &[u8]) -> bool {
    name == b".env"
        || name.starts_with(b".env.")
        || name.ends_with(b".pem")
        || name.ends_with(b".key")
        || name.starts_with(b"id_rsa")
        || name.starts_with(b"id_ed25519")
        || name.ends_with(b"credentials")
        || name.ends_with(b"credentials.json")
}

/// The omission reason of a live root's path that was listed but gone when
/// read. §FS-workspace.3 §DF-vanished-root-file-is-omitted
pub const VANISHED: &str = "vanished";

/// `bytes_missing` for a path gone since its directory listed it.
fn vanished(path: &Path) -> Error {
    Error::new("bytes_missing", format!("{} vanished", path.display()))
}

/// The error of reading `path`: `bytes_missing` when it is gone, and only
/// then. §FS-workspace.3
fn unread(path: &Path, e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::NotFound => vanished(path),
        _ => Error::io(&path.display().to_string(), e),
    }
}

/// Reads one file or symlink as a tree file; one gone since it was listed
/// is `bytes_missing`. §FS-objects.2 item 3
pub fn read_file(path: &Path, rel: Vec<u8>) -> Result<File, Error> {
    let m = fs::symlink_metadata(path).map_err(|e| unread(path, e))?;
    if m.file_type().is_symlink() {
        let target = fs::read_link(path).map_err(|e| unread(path, e))?;
        return Ok(File {
            path: rel,
            kind: "symlink",
            mode: Mode::Symlink,
            body: Body::Bytes(target.as_os_str().as_bytes().to_vec()),
        });
    }
    // Only readability is checked here: the bytes are read once, under the
    // lock, as they are staged. §FS-append.1 step 4
    fs::File::open(path).map_err(|e| unread(path, e))?;
    let exec = m.permissions().mode() & 0o100 != 0; // git's rule: the owner's execute bit
    Ok(File {
        path: rel,
        kind: "file",
        mode: if exec { Mode::Executable } else { Mode::File },
        body: Body::Path(path.to_path_buf()),
    })
}

/// Takes one listed file of a root: held, omitted as `vanished` when it is
/// gone by the time it is read, or lost alone when it cannot be read.
/// §FS-workspace.3 §DF-vanished-root-file-is-omitted
pub fn take(inv: &mut Inventory, path: &Path, rel: Vec<u8>) -> Result<(), Error> {
    match read_file(path, rel.clone()) {
        Ok(f) => inv.files.push(f),
        Err(err) if err.code == "disk_full" => return Err(err),
        Err(err) if err.code == "bytes_missing" => inv.omitted.push((rel, VANISHED.into())),
        Err(err) => inv.lost.push((rel, err)), // §FS-workspace.3: lost alone
    }
    Ok(())
}

/// Walks a root; a directory found empty is kept as a `directory` entry, and
/// one whose entries cannot be listed is lost as its own path, never held
/// empty, unless it is gone: then it is omitted as `vanished`.
/// §FS-workspace.1 §DF-git-modes §FS-workspace.3 §DF-unlisted-directory-is-lost
/// §DF-vanished-root-file-is-omitted
fn walk(dir: &Path, rel: &[u8], inv: &mut Inventory) -> Result<(), Error> {
    let listed = fs::read_dir(dir).and_then(|d| d.collect::<std::io::Result<Vec<_>>>());
    let mut entries = match listed {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !rel.is_empty() => {
            inv.omitted.push((rel.to_vec(), VANISHED.into()));
            return Ok(());
        }
        Err(e) => {
            let err = Error::io(&dir.display().to_string(), e);
            if rel.is_empty() {
                return Err(err);
            }
            inv.lost.push((rel.to_vec(), err));
            return Ok(());
        }
    };
    entries.sort_by(|a, b| a.file_name().as_bytes().cmp(b.file_name().as_bytes()));
    if entries.is_empty() && !rel.is_empty() {
        inv.files.push(File::directory(rel.to_vec()));
    }
    for e in entries {
        let mut r = rel.to_vec();
        if !r.is_empty() {
            r.push(b'/');
        }
        r.extend_from_slice(e.file_name().as_bytes());
        let ft = match e.file_type() {
            Ok(ft) => ft,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                inv.omitted.push((r, VANISHED.into()));
                continue;
            }
            Err(err) => return Err(Error::io("file type", err)),
        };
        if let Some(reason) = omit_reason(&r, ft.is_dir()) {
            inv.omitted.push((r, reason.into()));
        } else if ft.is_dir() {
            walk(&e.path(), &r, inv)?;
        } else if ft.is_file() || ft.is_symlink() {
            if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                inv.latest = inv.latest.max(Some(m));
            }
            take(inv, &e.path(), r)?;
        } else {
            inv.omitted.push((r, "special-file".into()));
        }
    }
    Ok(())
}

/// Marks the recorded prompts and configs among the evidence objects, by the
/// hashes rhei's start records name, and grades `rhei-prompts`, an agent
/// invocation with no start record among its gaps. A root whose start
/// records name no recorded prompt holds none: absence is no positive
/// reason, so it is a `gap`, never `not_applicable`.
/// §FS-sources.5 item 3 §FS-coverage.1 §FS-workspace.1
/// §DF-every-invocation-has-its-start-record
fn prompts(target: &str, inv: &mut Inventory) {
    let mut expected: Vec<(&[u8], String, &'static str)> = Vec::new();
    let mut started: BTreeSet<String> = BTreeSet::new();
    for f in &inv.files {
        // A member's start records are its own and its project's, each
        // naming objects at its own prefix. §FS-workspace.1
        let (at, p) = panta::split(&f.path);
        if p.starts_with(b"runtime/evidence/runs/") && p.ends_with(b".start.json") {
            let parsed = f.body.read().ok();
            if let Some(v) = parsed.and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                // Only an agent's start record records an agent's prompt.
                // §DF-record-names-its-own-start-record
                let agent = v["kind"] == "agent";
                started.extend(
                    id_of(&v["invocation_id"])
                        .filter(|_| agent)
                        .map(str::to_owned),
                );
                for (key, kind) in [("prompt", "prompt"), ("config", "config")] {
                    let r = &v[key];
                    if r["stored"] == "original" {
                        if let Some(h) = r["sha256"].as_str() {
                            expected.push((at, h.to_string(), kind));
                        }
                    }
                }
            }
        }
    }
    let mut missing = 0usize;
    for (at, h, kind) in &expected {
        let path = [
            at,
            format!("runtime/evidence/objects/sha256/{h}").as_bytes(),
        ]
        .concat();
        match inv.files.iter_mut().find(|f| f.path == path) {
            // A recorded prompt or config is a file's bytes, never a symlink's,
            // one an earlier start record marked included. §FS-objects.2 item 4
            Some(f)
                if matches!(f.kind, "file" | "prompt" | "config")
                    && f.body.sha256().is_ok_and(|s| s == *h) =>
            {
                f.kind = kind
            }
            _ => missing += 1,
        }
    }
    // Every agent invocation's prompt is recorded by its start record.
    // §DF-every-invocation-has-its-start-record
    let invoked: Vec<String> = inv
        .files
        .iter()
        .filter(|f| is_invocation(&f.path))
        .filter_map(|f| serde_json::from_slice::<Value>(&f.body.read().ok()?).ok())
        .filter_map(|v| id_of(&v["invocation_id"]).map(str::to_owned))
        .collect();
    let unstarted = invoked.iter().filter(|i| !started.contains(*i)).count();
    let mut gaps = Vec::new();
    if missing > 0 {
        gaps.push(format!("{missing} recorded bytes missing"));
    }
    if unstarted > 0 {
        let m = invoked.len();
        gaps.push(format!(
            "{unstarted} of {m} agent invocations without a start record"
        ));
    }
    let state = match (expected.is_empty(), gaps.is_empty()) {
        (true, _) => coverage(target, "rhei-prompts", "gap", MISSING_EVIDENCE),
        (false, true) => coverage(target, "rhei-prompts", "present", ""),
        (false, false) => coverage(target, "rhei-prompts", "gap", &gaps.join("; ")),
    };
    inv.coverage.push(state);
}

/// The reason of a rhei source's `gap` when the root holds none of its
/// records. §FS-sources.5 item 3
const MISSING_EVIDENCE: &str = "missing_evidence";

/// The explicit inventory of a root. A root is its directory, not its path:
/// one removed or replaced since it was found holds nothing of it, so it is
/// `bytes_missing`, never an empty inventory. `accounting` is graded like
/// `rhei-prompts`: no invocation record is a `gap`, and so is one it cannot
/// read or an agent task it does not cover. A Panta member also holds its
/// own records from its project's `runtime/`. §FS-workspace.1 §FS-begin.5
/// §FS-sources.5 item 3 §DF-unreadable-invocation-is-reported
/// §DF-uncovered-agent-task-is-a-gap §DF-member-evidence-from-the-project
pub fn inventory(root: &Root) -> Result<Inventory, Error> {
    let target = root.selector();
    let shown = root.path.display().to_string();
    match fs::metadata(&root.path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::new("bytes_missing", format!("{shown} is gone")));
        }
        Err(e) => return Err(Error::io(&shown, e)),
        Ok(_) if root_id(&root.origin_id, &root.path).ok().as_deref() != Some(&root.id) => {
            return Err(Error::new(
                "bytes_missing",
                format!("{shown} is no longer the root"),
            ));
        }
        Ok(_) => {}
    }
    let mut inv = Inventory::default();
    walk(&root.path, b"", &mut inv)?;
    panta::add(&root.path, &mut inv);
    inv.pinned = pinned::pinned(&inv.files);
    prompts(&target, &mut inv);
    inv.coverage
        .push(coverage(&target, "workspace", "present", ""));
    let accounting = inv
        .files
        .iter()
        .any(|f| f.path.starts_with(b"runtime/accounting/invocations/"));
    let unread = unreadable(&inv.files).len();
    let records = inv.files.iter().filter(|f| is_invocation(&f.path)).count();
    let (uncovered, agents) = spawns::unanswered(&inv.files);
    let mut gaps = Vec::new();
    if unread > 0 {
        gaps.push(format!(
            "{unread} of {records} invocation records unreadable"
        ));
    }
    // An agent spawn no invocation record answers. §DF-uncovered-agent-task-is-a-gap
    if !uncovered.is_empty() {
        gaps.push(format!(
            "{} of {agents} agent spawns without invocation records: {}",
            uncovered.len(),
            uncovered.join(", ")
        ));
    }
    gaps.extend(spawns::unlisted(&inv.files, &inv.omitted));
    // A record no start record of its own holds, or whose model its start
    // record did not hand. §DF-record-names-its-own-start-record
    // §DF-model-matches-its-start-record
    let judged = started::judged(&inv.files);
    for (paths, what) in [
        (&judged.unnamed, "name no invocation id"),
        (
            &judged.foreign,
            "name the start record of another invocation",
        ),
        (
            &judged.mismatched,
            "name a model their start record did not hand",
        ),
    ] {
        if !paths.is_empty() {
            let n = paths.len();
            let listed = paths.join(", ");
            gaps.push(format!(
                "{n} of {records} invocation records {what}: {listed}"
            ));
        }
    }
    inv.coverage.push(match (accounting, gaps.is_empty()) {
        (false, _) => coverage(&target, "accounting", "gap", MISSING_EVIDENCE),
        (true, true) => coverage(&target, "accounting", "present", ""),
        (true, false) => coverage(&target, "accounting", "gap", &gaps.join("; ")),
    });
    Ok(inv)
}

/// The containment an archive keep registers for the tar `id` holds: one
/// `(container, member)` pair per distinct regular-file member, each the
/// SHA-256 of its bytes, and the same for every member that itself reads as a
/// tar, at any depth, so the closure reaches the held tar from a nested
/// member. Bytes that are not a tar ending in a zero block are an error at
/// the top; a member that is not one is only bytes. A tar holding a member
/// histor cannot list is an error at any depth. §FS-keep.6 item 5
/// §FS-erase.4
pub fn archive_members(
    id: &ObjectId,
    tar: &[u8],
) -> Result<BTreeSet<(ObjectId, ObjectId)>, String> {
    let mut rows = BTreeSet::new();
    let mut seen = BTreeSet::from([id.clone()]);
    let mut todo = vec![(id.clone(), tar_members(tar).map_err(Unread::text)?)];
    while let Some((container, members)) = todo.pop() {
        for data in members {
            let m = objects::hash(data);
            if seen.insert(m.clone()) {
                match tar_members(data) {
                    Ok(nested) => todo.push((m.clone(), nested)),
                    Err(Unread::NotTar(_)) => {}
                    Err(e @ Unread::Unlistable(_)) => return Err(e.text()),
                }
            }
            rows.insert((container.clone(), m));
        }
    }
    Ok(rows)
}

/// Why bytes give no member list: they are not a tar, or they are a tar
/// holding a member whose stored bytes are not the file's bytes.
#[derive(Debug, PartialEq)]
enum Unread {
    NotTar(&'static str),
    Unlistable(&'static str),
}

impl Unread {
    fn text(self) -> String {
        match self {
            Unread::NotTar(d) => format!("not a tar: {d}"),
            Unread::Unlistable(d) => format!("unreadable tar: it holds {d}"),
        }
    }
}

/// The bytes of each regular-file member of a tar, in order. A member of a
/// type tar does not know is a regular file, as POSIX has tar extract it; a
/// sparse member (type `S` or pax `GNU.sparse.*` records) or a multi-volume
/// continuation (type `M`) stores bytes that are not the file's, and a
/// non-zero byte after the end-of-archive block may be a further tar that
/// `tar -i` extracts, so the tar cannot be listed. §FS-keep.6 item 5
/// §DF-unlistable-archive-members
fn tar_members(tar: &[u8]) -> Result<Vec<&[u8]>, Unread> {
    use Unread::{NotTar, Unlistable};
    let mut out = Vec::new();
    let (mut at, mut pax_size) = (0usize, None);
    loop {
        let h = tar
            .get(at..at + 512)
            .ok_or(NotTar("it ends before its end-of-archive block"))?;
        if h.iter().all(|&b| b == 0) {
            if tar[at..].iter().any(|&b| b != 0) {
                return Err(Unlistable("bytes after its end-of-archive block"));
            }
            return Ok(out);
        }
        let stored = tar_number(&h[148..156]).ok_or(NotTar("bad header checksum"))?;
        let sum: u64 = h
            .iter()
            .enumerate()
            .map(|(i, &b)| u64::from(if (148..156).contains(&i) { b' ' } else { b }))
            .sum();
        if stored != sum {
            return Err(NotTar("bad header checksum"));
        }
        let own = tar_number(&h[124..136]).ok_or(NotTar("bad member size"))?;
        let flag = h[156];
        let meta = matches!(flag, b'x' | b'X' | b'g' | b'L' | b'K');
        let size = if meta {
            own
        } else {
            pax_size.take().unwrap_or(own)
        };
        let size = usize::try_from(size).map_err(|_| NotTar("member too large"))?;
        let start = at + 512;
        let data = start
            .checked_add(size)
            .and_then(|end| tar.get(start..end))
            .ok_or(NotTar("a member is truncated"))?;
        let sparse = || {
            pax_records(data)
                .iter()
                .any(|(k, _)| k.starts_with(b"GNU.sparse."))
        };
        match flag {
            b'S' => return Err(Unlistable("a sparse member")),
            b'x' | b'X' | b'g' if sparse() => return Err(Unlistable("a sparse member")),
            b'M' => return Err(Unlistable("a multi-volume continuation")),
            b'x' | b'X' => pax_size = pax_record(data, "size"),
            b'1'..=b'6' | b'g' | b'L' | b'K' => {}
            _ => out.push(data),
        }
        at = start + size.div_ceil(512) * 512;
    }
}

/// A tar header number: octal, or GNU base-256 when the high bit is set.
fn tar_number(field: &[u8]) -> Option<u64> {
    if field.first().is_some_and(|b| b & 0x80 != 0) {
        return field[1..]
            .iter()
            .try_fold(u64::from(field[0] & 0x7f), |n, &b| {
                n.checked_mul(256)?.checked_add(u64::from(b))
            });
    }
    let mut digits = field
        .iter()
        .skip_while(|&&b| b == b' ')
        .take_while(|&&b| b != 0 && b != b' ');
    digits.try_fold(0u64, |n, &b| {
        (b'0'..=b'7')
            .contains(&b)
            .then(|| n.checked_mul(8)?.checked_add(u64::from(b - b'0')))?
    })
}

/// The numeric value of `key` in a pax extended header, if present.
fn pax_record(data: &[u8], key: &str) -> Option<u64> {
    let (_, v) = pax_records(data)
        .into_iter()
        .rfind(|(k, _)| *k == key.as_bytes())?;
    std::str::from_utf8(v).ok()?.parse().ok()
}

/// The `key=value` records of a pax extended header, up to the first
/// malformed one.
fn pax_records(mut data: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    while let Some(sp) = data.iter().position(|&b| b == b' ') {
        let len = std::str::from_utf8(&data[..sp])
            .ok()
            .and_then(|n| n.parse::<usize>().ok());
        let rec = len
            .and_then(|len| data.get(sp + 1..len.checked_sub(1)?))
            .and_then(|rec| {
                let eq = rec.iter().position(|&b| b == b'=')?;
                Some((&rec[..eq], &rec[eq + 1..]))
            });
        let (Some(rec), Some(rest)) = (rec, len.and_then(|len| data.get(len..))) else {
            break;
        };
        out.push(rec);
        data = rest;
    }
    out
}

/// The source's own latest modification time, as a canonical time.
pub fn source_time(t: Option<SystemTime>) -> Value {
    t.map_or(Value::Null, |t| Value::String(canonical::utc_time(t)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §FS-keep.6 item 5: header numbers are octal or base-256, and a pax
    /// `size` record overrides the next member's size.
    #[test]
    fn tar_numbers_and_pax_sizes_are_read() {
        assert_eq!(tar_number(b"0000644\0"), Some(0o644));
        assert_eq!(tar_number(b"  17 \0"), Some(0o17));
        assert_eq!(tar_number(&[0x80, 0, 0, 1, 0]), Some(256));
        assert_eq!(tar_number(b"9\0"), None);
        assert_eq!(
            pax_record(b"12 size=300\n14 path=a/b/c\n", "size"),
            Some(300)
        );
        assert_eq!(pax_record(b"14 path=a/b/c\n", "size"), None);
        assert_eq!(pax_record(b"99 size=1\n", "size"), None);
        assert!(tar_members(b"").is_err());
        assert_eq!(tar_members(&[0; 1024]), Ok(Vec::new()));
        assert!(matches!(
            tar_members(&[[0; 1024], [1; 1024]].concat()),
            Err(Unread::Unlistable(_))
        ));
        assert_eq!(
            pax_records(b"18 GNU.sparse.x=1\n10 size=7\n9 bad\n"),
            vec![(&b"GNU.sparse.x"[..], &b"1"[..]), (&b"size"[..], &b"7"[..])]
        );
    }

    /// §FS-workspace.3 §DF-vanished-root-file-is-omitted: a listed file or
    /// directory gone by the time the walk reads it is omitted as
    /// `vanished`; one that is there but unreadable is lost alone.
    #[test]
    fn a_path_gone_before_the_walk_reads_it_is_omitted_as_vanished() {
        let dir = std::env::temp_dir().join(format!("histor-vanish-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut inv = Inventory::default();
        take(
            &mut inv,
            &dir.join("gone.json.tmp"),
            b"gone.json.tmp".to_vec(),
        )
        .unwrap();
        walk(&dir.join("gone-dir"), b"gone-dir", &mut inv).unwrap();
        let unreadable = dir.join("sealed");
        fs::write(&unreadable, "x").unwrap();
        fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
        let sealed = fs::File::open(&unreadable).is_err();
        take(&mut inv, &unreadable, b"sealed".to_vec()).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        let want = [
            (b"gone.json.tmp".to_vec(), VANISHED.to_string()),
            (b"gone-dir".to_vec(), VANISHED.into()),
        ];
        assert_eq!(inv.omitted, want);
        // A process that reads every file, as root does, holds it instead.
        if sealed {
            assert_eq!(inv.lost.len(), 1);
            assert_eq!(inv.lost[0].1.code, "io_failed");
        }
    }

    #[test]
    fn wildcards_stay_within_a_component() {
        assert!(wildcard(b"*", b"abc") && wildcard(b"a?c", b"abc") && wildcard(b"*.md", b"x.md"));
        assert!(!wildcard(b"a*", b"bcd"));
        assert!(path_matches("/srv/*/panta", Path::new("/srv/app/panta")));
        assert!(!path_matches("/srv/*/panta", Path::new("/srv/a/b/panta")));
    }

    #[test]
    fn omissions_carry_a_reason() {
        assert_eq!(omit_reason(b"index.rhei.md.lock", false), Some("lock"));
        assert_eq!(omit_reason(b".rhei", true), Some("coordination-state"));
        assert_eq!(
            omit_reason(b"runtime/dashboard.html", false),
            Some("rendered-dashboard")
        );
        assert_eq!(omit_reason(b"sub/target", true), Some("build-output"));
        assert_eq!(omit_reason(b".env", false), Some("secret"));
        assert_eq!(omit_reason(b".git-credentials", false), Some("secret"));
        assert_eq!(omit_reason(b"src/credentials.rs", false), None);
        assert_eq!(omit_reason(b"runtime/run.log", false), None);
        assert_eq!(
            omit_reason(b"tasks/target", false),
            None,
            "a file named target is held"
        );
    }
}
