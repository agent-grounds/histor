//! `histor hook commit-msg MSGFILE` and `histor hook pre-push REMOTE URL`.
//! §FS-hook

use std::io::Read;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use serde_json::json;

use super::capture::{commit, resolve, result, Batch};
use super::keep::{ask, git_part, Role};
use super::{ErrorEnv, Global, Outcome};
use crate::git;
use crate::model::ids::WorkId;
use crate::sources::revisions;
use crate::sources::scope::Declarations;

const OP: &str = "hook";

#[derive(clap::Args, Debug)]
pub struct Args {
    #[command(subcommand)]
    pub hook: Hook,
}

#[derive(Subcommand, Debug)]
pub enum Hook {
    /// Print the whole proposed message, with the trailer when bound.
    CommitMsg {
        #[arg(value_name = "MSGFILE")]
        msgfile: PathBuf,
    },
    /// Keep every replaced or deleted remote head; never push.
    PrePush {
        #[arg(value_name = "REMOTE")]
        remote: String,
        #[arg(value_name = "URL")]
        url: String,
    },
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match a.hook {
        Hook::CommitMsg { msgfile } => commit_msg(g, &msgfile),
        Hook::PrePush { remote, url: _ } => match pre_push(g, &remote) {
            Ok(o) => o,
            Err(e) => Outcome::refuse(e),
        },
    }
}

/// The bound work, when `HISTOR_WORK` is well formed and `HISTOR_WORKTREE`
/// is this commit's canonical git top-level. §FS-hook.1 item 1
fn bound(top: &Path) -> Option<WorkId> {
    let wk = WorkId::parse(&std::env::var("HISTOR_WORK").ok()?)?;
    let tree = std::env::var_os("HISTOR_WORKTREE")?;
    let tree = std::fs::canonicalize(tree).ok()?;
    (tree == top).then_some(wk)
}

fn here() -> Option<PathBuf> {
    git::revision::toplevel(&std::env::current_dir().ok()?).ok()
}

fn enrolled(top: &Path) -> impl Fn(&Declarations) -> bool + '_ {
    move |d: &Declarations| revisions::enrolled(d, top).is_some()
}

/// The trailer to add, if every condition of §FS-hook.1 item 1 holds.
fn trailer(g: &Global) -> Option<(PathBuf, WorkId)> {
    let top = here()?;
    let wk = bound(&top)?;
    let on = {
        let owns = enrolled(&top);
        resolve(g, OP, Some(&owns)).ok()??.decl.commit_trailer
    };
    on.then_some((top, wk))
}

/// Prints the whole proposed message, with `Histor-Work: W` added by
/// `git interpret-trailers --if-exists addIfDifferent` when bound. A message
/// without a final newline gets one first, or git would join the trailer to
/// the last paragraph; an empty or comment-only message stays as it is, so
/// git still aborts. Writes nothing. §FS-hook.1
fn commit_msg(g: &Global, msgfile: &Path) -> Outcome {
    let mut msg = match std::fs::read(msgfile) {
        Ok(m) => m,
        Err(e) => {
            return Outcome::refuse(ErrorEnv::new(
                OP,
                "io_failed",
                format!("{}: {e}", msgfile.display()),
            ))
        }
    };
    let Some((top, wk)) = trailer(g) else {
        return Outcome::answer(msg);
    };
    if empty(&top, &msg) {
        return Outcome::answer(msg);
    }
    if msg.last().is_some_and(|&b| b != b'\n') {
        msg.push(b'\n');
    }
    let line = format!("Histor-Work: {wk}");
    let args = [
        "interpret-trailers",
        "--if-exists",
        "addIfDifferent",
        "--trailer",
        &line,
    ];
    match git::cli::run_input(&top, &args, &msg) {
        Ok(out) => Outcome::answer(out),
        Err(d) => Outcome::refuse(ErrorEnv::new(OP, "io_failed", d)),
    }
}

/// The line `git commit -v` puts above its diff, after the comment string;
/// git reads no message below it.
const SCISSORS: &[u8] = b" ------------------------ >8 ------------------------";

/// True when git would abort on `msg` as empty: `git stripspace
/// --strip-comments` leaves nothing above the first scissors line.
/// §FS-hook.1 item 2 §DF-empty-message
fn empty(top: &Path, msg: &[u8]) -> bool {
    let mut end = 0;
    for line in msg.split_inclusive(|&b| b == b'\n') {
        if line.trim_ascii_end().ends_with(SCISSORS) {
            break;
        }
        end += line.len();
    }
    let args = ["stripspace", "--strip-comments"];
    git::cli::run_input(top, &args, &msg[..end]).is_ok_and(|out| out.is_empty())
}

/// Keeps every replaced or deleted remote head as `superseded` in one record
/// that names the bound work, which `rewrites` each head; a fast-forward
/// keeps nothing; never pushes. A repository no scope enrolls is not
/// histor's. §FS-hook.2 §DF-push-rewrites §DF-push-fast-forward
fn pre_push(g: &Global, remote: &str) -> Result<Outcome, ErrorEnv> {
    let mut input = Vec::new();
    std::io::stdin()
        .read_to_end(&mut input)
        .map_err(|e| ErrorEnv::new(OP, "io_failed", format!("stdin: {e}")))?;
    let tuples = git::revision::parse_tuples(&input).map_err(|d| ErrorEnv::new(OP, "usage", d))?;
    let Some(top) = here() else {
        return Ok(Outcome::answer(Vec::new()));
    };
    let owns = enrolled(&top);
    let Some(w) = resolve(g, OP, Some(&owns))? else {
        return Ok(Outcome::answer(Vec::new()));
    };
    let kept = |t: &&git::revision::Tuple| {
        !git::revision::is_zero(&t.remote_oid)
            && (git::revision::is_zero(&t.local_oid)
                || !git::revision::is_fast_forward(&top, &t.remote_oid, &t.local_oid))
    };
    let mut oids: Vec<&str> = tuples
        .iter()
        .filter(kept)
        .map(|t| t.remote_oid.as_str())
        .collect();
    oids.sort();
    oids.dedup();
    if oids.is_empty() {
        return Ok(Outcome::answer(Vec::new()));
    }
    let k = ask(&w.decl, &top, Role::Superseded)?;
    let mut b = Batch::new(k.repository.clone());
    b.work = bound(&top).into_iter().collect();
    b.rewrites = true;
    b.details.insert("remote".into(), json!(remote));
    for oid in oids {
        match git_part(&w.decl, &k, oid, false)? {
            Ok(mut p) => {
                // The remote refs the head was observed under.
                // §FS-revisions.7 item 2
                let on = tuples.iter().filter(|t| t.remote_oid == oid);
                revisions::observe(&mut p, on.map(|t| t.remote_ref.clone()));
                b.parts.push(p);
            }
            Err(f) => b.failures.push(f),
        }
    }
    let c = commit(OP, &w, b)?;
    Ok(Outcome::changed(g, &result(OP, &c), None))
}
