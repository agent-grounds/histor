//! `histor hook commit-msg MSGFILE` and `histor hook pre-push REMOTE URL`.
//! §FS-hook

use std::io::Read;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use serde_json::json;

use super::capture::{commit, recording, resolve, result, unloadable, unreadable_file, Batch};
use super::keep::{ask, head_part, Role};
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
        /// The file git wrote the proposed message to; it is only read.
        // §FS-cli.8 item 2
        #[arg(value_name = "MSGFILE")]
        msgfile: PathBuf,
    },
    /// Keep every replaced or deleted remote head; never push.
    PrePush {
        /// The remote's name, as git passes it.
        #[arg(value_name = "REMOTE")]
        remote: String,
        /// The remote's URL, as git passes it.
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

/// The trailer to add, if every condition of §FS-hook.1 item 1 holds. The
/// bound scope is the one that enrolls the top-level or, when none does, the
/// one whose vault records the work. §DF-unenrolled-trailer A bound commit
/// left without one while a scope it consults cannot be loaded, or is a
/// replica epoch whose control fails, gets that scope's refusal instead.
/// §FS-hook.1 item 4 §DF-hook-unreadable-scope §FS-replica.11 item 5
fn trailer(g: &Global) -> Result<Option<(PathBuf, WorkId)>, ErrorEnv> {
    let Some(top) = here() else { return Ok(None) };
    let Some(wk) = bound(&top) else {
        return Ok(None);
    };
    let decl = match resolve(g, OP, Some(&enrolled(&top))) {
        Ok(Some(w)) => Some(w.decl),
        Ok(None) => recording(g, OP, &wk)?,
        // The enrolling scope's failing control is said. §FS-hook.1 item 4
        Err(e) if e.code == "epoch_control_invalid" => return Err(e),
        Err(_) => None,
    };
    if decl.is_some_and(|d| d.commit_trailer) {
        return Ok(Some((top, wk)));
    }
    unloadable(g, OP).map_or(Ok(None), Err)
}

/// Prints the whole proposed message, with `Histor-Work: W` added by
/// `git interpret-trailers --no-divider --if-exists addIfDifferent` when bound,
/// past any `---` line, as git reads a commit's trailers. A message
/// without a final newline gets one first, or git would join the trailer to
/// the last paragraph; an empty or comment-only message stays as it is, so
/// git still aborts; a `Histor-Work:` line where git parses no trailer, in
/// the body or quoted by `git merge --squash`, moves into the trailer block.
/// Writes nothing. §FS-hook.1 §DF-squash-trailers
/// §DF-trailer-past-divider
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
    let (top, wk) = match trailer(g) {
        Ok(Some(t)) => t,
        Ok(None) => return Outcome::answer(msg),
        // Not blocked, but said: §FS-hook.1 item 4 §DF-hook-unreadable-scope
        Err(e) => {
            let error = Some(e.with_exit(0));
            return Outcome {
                error,
                ..Outcome::answer(msg)
            };
        }
    };
    if empty(&top, &msg) {
        return Outcome::answer(msg);
    }
    if msg.last().is_some_and(|&b| b != b'\n') {
        msg.push(b'\n');
    }
    let (msg, mut works) = body_trailers(&msg);
    works.push(wk);
    let lines: Vec<String> = works.iter().map(|w| format!("Histor-Work: {w}")).collect();
    let mut args = vec![
        "interpret-trailers",
        "--no-divider",
        "--if-exists",
        "addIfDifferent",
    ];
    for line in &lines {
        args.extend(["--trailer", line]);
    }
    match git::cli::run_input(&top, &args, &msg) {
        Ok(out) => Outcome::answer(out),
        Err(d) => Outcome::refuse(ErrorEnv::new(OP, "io_failed", d)),
    }
}

/// `msg` without the well-formed `Histor-Work:` lines where git parses no
/// trailer, above any scissors line, and the works they name in order: one in
/// the body, the paragraphs between the subject and the last one, as a
/// `rebase -i` squash leaves the earlier commit's trailer, and one indented by
/// four spaces in a paragraph below the subject indented so throughout, as
/// `git merge --squash` quotes each squashed commit's message. A paragraph
/// they leave empty takes its preceding blank line with it.
/// §FS-hook.1 item 3 §DF-squash-trailers
fn body_trailers(msg: &[u8]) -> (Vec<u8>, Vec<WorkId>) {
    let lines: Vec<&[u8]> = msg.split_inclusive(|&b| b == b'\n').collect();
    let blank = |l: &[u8]| l.trim_ascii().is_empty();
    let cut = lines
        .iter()
        .position(|l| l.trim_ascii_end().ends_with(SCISSORS))
        .unwrap_or(lines.len());
    // The subject is the first paragraph past leading blank and comment
    // lines; the last paragraph ends before the trailing ones.
    let text = |l: &[u8]| !blank(l) && !l.starts_with(b"#");
    let end = (0..cut)
        .rev()
        .find(|&i| text(lines[i]))
        .map_or(0, |i| i + 1);
    let lead = (0..end).find(|&i| text(lines[i])).unwrap_or(end);
    let first = (lead..end).find(|&i| blank(lines[i])).unwrap_or(end);
    let last = (first..end)
        .rev()
        .find(|&i| blank(lines[i]))
        .unwrap_or(first);
    let work = |l: &[u8]| {
        let l = std::str::from_utf8(l).ok()?.trim_end();
        let (key, value) = l.split_once(':')?;
        key.eq_ignore_ascii_case("Histor-Work")
            .then(|| WorkId::parse(value.trim()))?
    };
    let mut keep = vec![true; lines.len()];
    let mut works = Vec::new();
    let mut i = first;
    while i < end {
        if blank(lines[i]) {
            i += 1;
            continue;
        }
        // Past `first`, a paragraph always follows a blank line.
        let start = i;
        while i < end && !blank(lines[i]) {
            i += 1;
        }
        let quoted = lines[start..i].iter().all(|l| l.starts_with(QUOTE));
        for j in start..i {
            let w = if quoted {
                work(&lines[j][QUOTE.len()..])
            } else if j < last {
                work(lines[j])
            } else {
                None
            };
            if let Some(w) = w {
                keep[j] = false;
                works.push(w);
            }
        }
        if !keep[start..i].contains(&true) {
            keep[start - 1] = false;
        }
    }
    let out = lines.iter().zip(&keep).filter(|(_, k)| **k);
    (out.flat_map(|(l, _)| l.iter().copied()).collect(), works)
}

/// The indent `git merge --squash` quotes each squashed commit's message
/// with, as `git log` prints it.
const QUOTE: &[u8] = b"    ";

/// The line `git commit -v` puts above its diff, after the comment string;
/// git reads no message below it.
const SCISSORS: &[u8] = b" ------------------------ >8 ------------------------";

/// True when git would abort on `msg` as empty: git's default cleanup leaves
/// nothing above the first scissors line. That cleanup drops comment lines
/// (`git stripspace --strip-comments`) when git runs an editor and keeps them
/// (`git stripspace`) when it runs none, which git tells a hook by setting
/// `GIT_EDITOR=:`; so `git commit -m '#42 fix'` is not empty.
/// §FS-hook.1 item 2 §DF-empty-message
fn empty(top: &Path, msg: &[u8]) -> bool {
    let mut end = 0;
    for line in msg.split_inclusive(|&b| b == b'\n') {
        if line.trim_ascii_end().ends_with(SCISSORS) {
            break;
        }
        end += line.len();
    }
    let editor = std::env::var_os("GIT_EDITOR").is_none_or(|e| e != ":");
    let args: &[&str] = if editor {
        &["stripspace", "--strip-comments"]
    } else {
        &["stripspace"]
    };
    git::cli::run_input(top, args, &msg[..end]).is_ok_and(|out| out.is_empty())
}

/// Keeps every replaced or deleted remote head as `superseded` in one record
/// that names the bound work, which `rewrites` each head; a fast-forward
/// keeps nothing; never pushes. A repository no scope enrolls is not
/// histor's, unless a scope file that cannot be loaded may enroll it and the
/// push replaces a head: then the push stops. §FS-hook.2 §DF-push-rewrites
/// §DF-push-fast-forward §DF-push-unreadable-scope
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
    let w = match resolve(g, OP, Some(&owns))? {
        Some(w) => Ok(w),
        None => match unreadable_file(g, OP) {
            Some(e) => Err(e),
            None => return Ok(Outcome::answer(Vec::new())),
        },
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
    // Read as `on_failure = "refuse"`, the push stops. §FS-hook.2 item 5
    let w = w.map_err(|mut e| {
        e.detail = format!(
            "{}; the push replaces a remote head that scope may enroll: \
             fix the scope file and push again to keep it",
            e.detail
        );
        e
    })?;
    let k = ask(&w.decl, &top, Role::Superseded)?;
    let mut b = Batch::new(k.repository.clone());
    b.work = bound(&top).into_iter().collect();
    b.rewrites = true;
    b.details.insert("remote".into(), json!(remote));
    for oid in oids {
        match head_part(&w.decl, &k, oid)? {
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
    let refused = !b.failures.is_empty();
    let c = commit(OP, &w, b).map_err(|mut e| {
        if refused && e.code == "custody_refused" {
            // The refusal names the way past it. §FS-hook.2 item 3 §FS-output.5
            e.detail = format!(
                "{}; fetch {remote} and push again to keep what it replaces, \
                 or set on_failure = \"warn\" in the scope file",
                e.detail
            );
        }
        e
    })?;
    Ok(Outcome::changed(g, &result(OP, &c), None))
}
