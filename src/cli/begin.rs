//! `histor begin`: bind a work to a launch. §FS-begin
//!
//! `begin [--rhei ROOT] [--repo DIR] [--work W] [--keep-on-exit]
//! [--report NEW-FILE] [-- CMD ARG...]`.

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

use serde_json::{json, Map, Value};

use super::capture::{commit, mint, other_owners, recorded, resolve, result, work, Batch, Writer};
use super::keep::{naming, push_root};
use super::{ErrorEnv, Global, Item, Outcome, ResultEnv, Status};
use crate::git;
use crate::model::ids::{RecordId, WorkId};
use crate::sources::capture::{self, evidence, relation, Request};
use crate::sources::revisions;
use crate::sources::rhei::{self, Root};
use crate::sources::scope::Declarations;
use crate::store::records::Kind;
use crate::store::{canonical, Error, Store};

const OP: &str = "begin";

#[derive(clap::Args, Debug)]
pub struct Args {
    /// The rhei root the work runs under.
    #[arg(long, value_name = "ROOT")]
    pub rhei: Option<PathBuf>,
    /// The checkout the work changes.
    #[arg(long, value_name = "DIR")]
    pub repo: Option<PathBuf>,
    /// An existing work to bind instead of minting one.
    #[arg(long, value_name = "W")]
    pub work: Option<String>,
    /// Keep the bound rhei root when the command exits; needs a command and `--rhei`.
    // §FS-cli.8 item 2
    #[arg(long)]
    pub keep_on_exit: bool,
    /// A new file for the JSON begin report, outside any source workspace.
    #[arg(long, value_name = "NEW-FILE")]
    pub report: Option<PathBuf>,
    /// The command to run once, under `HISTOR_WORK` and `HISTOR_WORKTREE`.
    #[arg(last = true, value_name = "CMD")]
    pub command: Vec<OsString>,
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match begin(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

fn usage(detail: impl Into<String>) -> ErrorEnv {
    ErrorEnv::new(OP, "usage", detail)
}

/// The work an earlier begin bound to this root, newest first. §FS-begin.2
fn bound_work(store: &Store, root: &str) -> Result<Option<WorkId>, Error> {
    let head = store.head()?;
    for (_, r) in store.chain(&head)? {
        if r.kind != Kind::Bind {
            continue;
        }
        let Some(body) = &r.body else { continue };
        let Ok(bytes) = store.object(body) else {
            continue;
        };
        let Ok(v) = canonical::parse(&bytes) else {
            continue;
        };
        if v["details"]["root"] == root {
            return Ok(r.work.first().cloned());
        }
    }
    Ok(None)
}

/// The work a begin binds, and whether it minted it: the one bound to the
/// root, a recorded `--work`, or a fresh one. §FS-begin.2
fn which_work(
    w: &Writer,
    root: Option<&Root>,
    joined: Option<&WorkId>,
) -> Result<(WorkId, bool), ErrorEnv> {
    let bound = match root {
        Some(r) => bound_work(&w.store, &r.selector()).map_err(|e| ErrorEnv::from_store(OP, e))?,
        None => None,
    };
    match (bound, joined) {
        (Some(b), Some(e)) if &b != e => {
            Err(ErrorEnv::new(OP, "identity_conflict", rebound(&b, e)))
        }
        (Some(b), _) => Ok((b, false)),
        (None, Some(e)) if recorded(OP, &w.store, e)? => Ok((e.clone(), false)),
        (None, Some(e)) => Err(ErrorEnv::new(
            OP,
            "selector_invalid",
            format!("{e}: the scope has recorded no such work"),
        )),
        (None, None) => Ok((mint(OP)?, true)),
    }
}

/// Why a root bound to `b` is not joined to `e`. §FS-begin.2
fn rebound(b: &WorkId, e: &WorkId) -> String {
    format!("the root is bound to {b}, not {e}")
}

/// NEW-FILE must not exist and must lie outside every source workspace.
/// §FS-begin.5 item 3
fn check_report(
    d: &Declarations,
    top: &Path,
    root: Option<&Root>,
    report: &Path,
) -> Result<PathBuf, ErrorEnv> {
    if report.symlink_metadata().is_ok() {
        return Err(ErrorEnv::new(
            OP,
            "destination_exists",
            format!("{} exists", report.display()),
        ));
    }
    let parent = match report.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = report
        .file_name()
        .ok_or_else(|| usage("--report needs a file name"))?;
    let abs = std::fs::canonicalize(&parent)
        .map_err(|e| usage(format!("{}: {e}", parent.display())))?
        .join(name);
    let mut workspaces = vec![top.to_path_buf()];
    workspaces.extend(root.map(|r| r.path.clone()));
    workspaces.extend(rhei::roots(d).into_iter().map(|r| r.path));
    for r in &d.repositories {
        for p in &r.paths {
            workspaces.extend(git::revision::toplevel(Path::new(p)).ok());
        }
    }
    if let Some(w) = workspaces.iter().find(|w| abs.starts_with(w)) {
        return Err(usage(format!(
            "--report {} lies inside the source workspace {}",
            abs.display(),
            w.display()
        )));
    }
    Ok(abs)
}

/// Appends the launch's `bind` record: its work, worktree and root, which it
/// relates `part-of` the work so a keep of the root reaches it. Every begin
/// appends one. §FS-begin.1 item 3 §DF-bound-root-is-part-of-its-work
fn bind(
    w: &Writer,
    wk: &WorkId,
    top: &Path,
    root: Option<&Root>,
) -> Result<capture::Committed, ErrorEnv> {
    let mut details = Map::new();
    details.insert("worktree".into(), json!(top.to_string_lossy()));
    details.insert("root".into(), json!(root.map(Root::selector)));
    details.insert(
        "repository".into(),
        json!(revisions::enrolled(&w.decl, top)),
    );
    let origin = root.map_or(w.decl.name.clone(), |r| r.origin.clone());
    let relations = root
        .map(|r| {
            let to = wk.to_string();
            relation(
                &r.selector(),
                "part-of",
                &to,
                "declared",
                evidence(None, None),
            )
        })
        .into_iter()
        .collect();
    // The root's work is read again under the lock: two first begins of one
    // root never bind it to two works. §FS-begin.2
    let settled = root.map(|r| {
        let (root, wk) = (r.selector(), wk.clone());
        Box::new(move |s: &Store| match bound_work(s, &root)? {
            Some(b) if b != wk => Err(Error::new("identity_conflict", rebound(&b, &wk))),
            _ => Ok(()),
        }) as Box<capture::Settled>
    });
    let req = Request {
        kind: Kind::Bind,
        operation: OP,
        origin,
        observation: None,
        work: vec![wk.clone()],
        rewrites: false,
        policy: w.decl.policy.clone(),
        parts: Vec::new(),
        details,
        relations,
        reuse: false,
        stable: None,
        settled,
    };
    capture::commit(&w.store, req).map_err(|e| ErrorEnv::from_store(OP, e))
}

static CHILD: AtomicI32 = AtomicI32::new(0);
/// The signals begin forwards to its child.
const FORWARDED: [libc::c_int; 6] = [
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGUSR1,
    libc::SIGUSR2,
];
/// The forwarded signals that came before begin knew its child's pid, one
/// bit each, which exec forwards once it does. §FS-begin.4
static HELD: AtomicU32 = AtomicU32::new(0);
/// begin's process group, which the child joins at spawn.
static GROUP: AtomicI32 = AtomicI32::new(0);
/// Whether begin leads its session, so a hangup reaches it alone.
static LEADER: AtomicBool = AtomicBool::new(false);

/// Whether the kernel, not a process, sent the signal: on a terminal that is
/// Ctrl-C, Ctrl-\\ or a hangup. §FS-begin.4 §DF-terminal-signals
fn from_terminal(info: &libc::siginfo_t) -> bool {
    #[cfg(target_os = "linux")]
    return info.si_code == libc::SI_KERNEL;
    #[cfg(not(target_os = "linux"))]
    return {
        let _ = info;
        false
    };
}

extern "C" fn forward(sig: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
    // The terminal sent it to the whole foreground process group: the child,
    // still in begin's group, already has it. A session leader's hangup is
    // the one terminal signal sent to begin alone.
    // SAFETY: the kernel passes a valid siginfo to an SA_SIGINFO handler.
    let group_wide =
        unsafe { from_terminal(&*info) } && !(sig == libc::SIGHUP && LEADER.load(Ordering::SeqCst));
    let mut pid = CHILD.load(Ordering::SeqCst);
    if pid <= 0 {
        if group_wide {
            return;
        }
        // The child is not spawned or not yet known: hold it for exec. §FS-begin.4
        let bit = 1 << sig;
        HELD.fetch_or(bit, Ordering::SeqCst);
        // exec may have learned the pid since; whichever takes the bit back sends it.
        pid = CHILD.load(Ordering::SeqCst);
        if pid <= 0 || (HELD.fetch_and(!bit, Ordering::SeqCst) & bit) == 0 {
            return;
        }
    }
    // SAFETY: getpgid and kill are plain syscalls, safe in a handler.
    unsafe {
        if group_wide && libc::getpgid(pid) == GROUP.load(Ordering::SeqCst) {
            return;
        }
        libc::kill(pid, sig);
    }
}

/// Learns the child's pid and forwards what was held until then, so a
/// signal that came while begin spawned the child is not lost. §FS-begin.4
fn adopt(pid: libc::pid_t) {
    CHILD.store(pid, Ordering::SeqCst);
    let held = HELD.swap(0, Ordering::SeqCst);
    for sig in FORWARDED.into_iter().filter(|s| (held & (1 << *s)) != 0) {
        // SAFETY: kill is a plain syscall, aimed at the child begin spawned.
        unsafe { libc::kill(pid, sig) };
    }
}

/// Forwards the signals begin receives to the child, except one the terminal
/// already sent it. One inherited as ignored begin never receives, so it
/// keeps SIG_IGN and the child inherits it ignored across exec.
/// §FS-begin.4 §DF-terminal-signals
fn install_forwarding() {
    // SAFETY: getpgrp, getsid and getpid cannot fail.
    unsafe {
        GROUP.store(libc::getpgrp(), Ordering::SeqCst);
        LEADER.store(libc::getsid(0) == libc::getpid(), Ordering::SeqCst);
    }
    for sig in FORWARDED {
        // SAFETY: the handler only uses atomics and makes plain syscalls.
        unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(sig, std::ptr::null(), &mut old) == 0
                && old.sa_sigaction == libc::SIG_IGN
            {
                continue;
            }
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = forward as *const () as libc::sighandler_t;
            sa.sa_flags = libc::SA_RESTART | libc::SA_SIGINFO;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(sig, &sa, std::ptr::null_mut());
        }
    }
}

fn begin(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    let bind_only = a.command.is_empty();
    if bind_only && (a.keep_on_exit || a.report.is_some()) {
        return Err(usage("--keep-on-exit and --report need a command"));
    }
    if a.keep_on_exit && a.rhei.is_none() {
        return Err(usage("--keep-on-exit keeps the bound root: give --rhei"));
    }
    let here = match &a.repo {
        Some(r) => r.clone(),
        None => std::env::current_dir().map_err(|e| usage(format!("no current directory: {e}")))?,
    };
    let top = git::revision::toplevel(&here)
        .map_err(|_| usage(format!("{} has no git top-level", here.display())))?;
    let joined = a.work.as_deref().map(|s| work(OP, s)).transpose()?;
    let rhei_path = match &a.rhei {
        Some(p) => {
            let c = std::fs::canonicalize(p).map_err(|e| usage(format!("{}: {e}", p.display())))?;
            // Not a root is the caller's mistake, as keep says. §FS-begin.2
            if !rhei::is_root(&c) {
                return Err(usage(format!("{} is not a rhei root", p.display())));
            }
            Some(c)
        }
        None => None,
    };
    let probe = |d: &Declarations| match &rhei_path {
        Some(p) => rhei::at_path(d, p).is_some(),
        None => revisions::enrolled(d, &top).is_some(),
    };
    let w = match resolve(g, OP, Some(&probe))? {
        Some(w) => w,
        // No scope enrolls the worktree, or resolve would have refused: it
        // binds in the scope `--scope` names. §FS-begin.1 item 4
        None if rhei_path.is_none() && g.scope.is_some() => {
            resolve(g, OP, None)?.expect("a named scope opens")
        }
        None => {
            return Err(ErrorEnv::new(
                OP,
                "ownership_unknown",
                "no authorized scope declares the launch",
            ))
        }
    };
    if revisions::enrolled(&w.decl, &top).is_none() {
        // A root's scope never binds a worktree another scope owns; the
        // detail names the owners, candidates stay empty. §FS-begin.1 item 4
        // §FS-output.5 §DF-error-candidates
        let enrolls = |d: &Declarations| revisions::enrolled(d, &top).is_some();
        let mut others = other_owners(g, OP, &w.decl.name, &enrolls);
        if !others.is_empty() {
            others.sort();
            return Err(ErrorEnv::new(
                OP,
                "scope_forbidden",
                format!(
                    "scope {} does not own the worktree {}; {} does",
                    w.decl.name,
                    top.display(),
                    others.join(", ")
                ),
            ));
        }
    }
    let root = rhei_path.as_deref().and_then(|p| rhei::at_path(&w.decl, p));
    let (wk, minted) = which_work(&w, root.as_ref(), joined.as_ref())?;
    let report = match &a.report {
        Some(r) => Some(check_report(&w.decl, &top, root.as_ref(), r)?),
        None => None,
    };
    let (wk, bound) = match bind(&w, &wk, &top, root.as_ref()) {
        // A concurrent first begin of the root bound it while this one
        // minted: this one joins the work that won. §FS-begin.2
        Err(e) if minted && e.code == "identity_conflict" => {
            let (wk, _) = which_work(&w, root.as_ref(), joined.as_ref())?;
            let bound = bind(&w, &wk, &top, root.as_ref())?;
            (wk, bound)
        }
        bound => (wk, bound?),
    };
    // A binding whose `HEAD` is not yet durable is reported, not launched
    // under. §FS-append.2 item 4
    if bind_only || bound.unsynced.is_some() {
        return Ok(bind_answer(g, &wk, &bound));
    }
    exec(&a, &w, &wk, &top, root.as_ref(), &bound.record, report).or_else(|e| {
        // The bind is appended, so a launch that failed still reports it. §FS-begin.6 item 2
        let mut out = bind_answer(g, &wk, &bound);
        out.exit = 1;
        out.error = Some(e);
        Ok(out)
    })
}

/// Bind only prints `W`, or one result whose item is `W`, `unheld`.
/// §FS-begin.3
fn bind_answer(g: &Global, wk: &WorkId, c: &capture::Committed) -> Outcome {
    if !g.json() {
        let error = c.unsynced.clone().map(|e| ErrorEnv::from_store(OP, e));
        return Outcome {
            exit: error.as_ref().map_or(0, |e| e.exit_code),
            stdout: format!("{wk}\n").into_bytes(),
            stream: None,
            error,
            note: None,
        };
    }
    let item = Item {
        target: wk.to_string(),
        status: Status::Unheld,
        tree: None,
        policy: Some(c.policy.clone()),
        dependencies: Vec::new(),
    };
    let r = ResultEnv::appended(OP, c.record.clone(), vec![item], Vec::new())
        .with_omitted(c.omitted.clone())
        .unsynced(OP, c.unsynced.clone());
    Outcome::changed(g, &r, None)
}

/// Runs the command once under the binding, then keeps the root when asked
/// and writes the report. §FS-begin.4 §FS-begin.5 §FS-begin.6
fn exec(
    a: &Args,
    w: &Writer,
    wk: &WorkId,
    top: &Path,
    root: Option<&Root>,
    record: &RecordId,
    report: Option<PathBuf>,
) -> Result<Outcome, ErrorEnv> {
    let mut cmd = Command::new(&a.command[0]);
    cmd.args(&a.command[1..])
        .env("HISTOR_WORK", wk.to_string())
        .env("HISTOR_WORKTREE", top);
    install_forwarding();
    let mut child = cmd.spawn().map_err(|e| {
        ErrorEnv::new(
            OP,
            "io_failed",
            format!("{}: {e}", a.command[0].to_string_lossy()),
        )
    })?;
    adopt(child.id() as libc::pid_t);
    let status = child
        .wait()
        .map_err(|e| ErrorEnv::new(OP, "io_failed", format!("wait: {e}")))?;
    CHILD.store(0, Ordering::SeqCst);
    let child_exit = status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0));
    let mut error: Option<ErrorEnv> = None;
    let mut capture_status = Value::Null;
    // The capture's record and receipt, as keep's result gives them, so a
    // driver can cite the custody it obtained. §FS-begin.5 item 2 §DF-launch-report
    let (mut capture_record, mut receipt) = (None, None);
    if a.keep_on_exit {
        let root = root.expect("--keep-on-exit has --rhei");
        match keep_root(w, wk, root) {
            Ok(r) => {
                capture_record = r.record.clone();
                receipt = r.receipt.clone();
                capture_status = match r.unsynced {
                    Some(e) => {
                        error = Some(e);
                        json!("failed")
                    }
                    None => json!(r.status.as_str()),
                };
            }
            Err(e) => {
                capture_status = json!("failed");
                error = Some(e);
            }
        }
    }
    if let Some(path) = report {
        let id = |r: Option<RecordId>| r.map(|r| r.to_string());
        let v = json!({
            "schema": "histor.begin.v1",
            "work": wk.to_string(),
            "record": record.to_string(),
            "child_exit": child_exit,
            "capture_status": capture_status,
            "capture_record": id(capture_record),
            "receipt": id(receipt),
            "loss_record": Value::Null,
        });
        let written = canonical::to_bytes(&v)
            .map_err(std::io::Error::other)
            .and_then(|bytes| {
                let mut f = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)?;
                f.write_all(&bytes)?;
                f.sync_all()
            });
        if let Err(e) = written {
            error.get_or_insert(ErrorEnv::new(
                OP,
                "io_failed",
                format!("report {}: {e}", path.display()),
            ));
        }
    }
    let exit = match (child_exit, &error) {
        (0, Some(_)) => 1,
        (n, _) => n,
    };
    // Stdout is the child's once it is launched; the report carries the
    // change. §FS-cli.5 item 1 §FS-begin.4
    Ok(Outcome {
        exit,
        stdout: Vec::new(),
        stream: None,
        error,
        note: None,
    })
}

/// `--keep-on-exit` keeps the bound root with the work, exactly as
/// `histor keep` would: a root the child removed refuses, naming the root,
/// as a missing file of it does. Its result keeps a `HEAD` that moved but
/// was not fsynced beside the record it names. Either error is begin's, so
/// it names `begin` while the record stays keep's. §FS-begin.5 item 1
/// §DF-bound-root-must-exist §FS-append.2 item 4 §FS-output.5
fn keep_root(w: &Writer, wk: &WorkId, root: &Root) -> Result<ResultEnv, ErrorEnv> {
    let as_begin = |e: ErrorEnv| ErrorEnv {
        operation: OP.into(),
        ..e
    };
    let mut b = Batch::new(root.origin.clone());
    b.work = vec![wk.clone()];
    push_root(&mut b, root, &naming(&w.decl, root));
    let c = commit("keep", w, b).map_err(as_begin)?;
    Ok(result(OP, &c))
}
