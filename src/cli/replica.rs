//! `histor replica receive [--enrollment FILE]`, the home's forced command,
//! `erase-confirm`, which the home's host runs, `send`, the origin's, and
//! `status`, its local state. §FS-replica.1 §AR-replica

use std::ffi::OsString;
use std::io::{BufWriter, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use clap::Subcommand;

use super::{emit, Cli, ErrorEnv, Global, Outcome, ResultEnv};
use crate::replica::admit_session;
use crate::replica::config::{self, Config, Row, MIN_HOLD_HOURS};
use crate::replica::enroll::{self, Receiver, DEFAULT_PATH};
use crate::replica::guard::Process;
use crate::replica::ledger::Event;
use crate::replica::limits::{self, Progress, Tracked};
use crate::replica::output::{self, Report};
use crate::replica::proto::Code;
use crate::replica::send::{self, Form as Over};
use crate::replica::state::{Refusal, StateDir};
use crate::replica::{confirm, receive, stage, status};
use crate::store::canonical;

const OP: &str = "replica";

#[derive(clap::Args, Debug)]
pub struct Args {
    #[command(subcommand)]
    pub form: Form,
}

#[derive(Subcommand, Debug)]
pub enum Form {
    /// Admit one connection's units into this home's copy, on stdin and stdout.
    Receive {
        /// The enrollment to read instead of /etc/histor/home.toml.
        // §FS-replica.2 item 1, its help free of spec points: §FS-cli.8 item 3
        #[arg(long, value_name = "FILE")]
        enrollment: Option<PathBuf>,
    },
    /// Send each configured scope's eligible records home, over a program or stdio.
    Send {
        /// The sender's configuration, a root-installed histor.sender.v1 file.
        // §FS-replica.9 item 1
        #[arg(long, value_name = "FILE")]
        config: PathBuf,
        /// Run the protocol over PROGRAM, an absolute path, and its arguments: the rest of the line.
        // §FS-replica.1 item 1
        #[arg(long, num_args = 1.., allow_hyphen_values = true, value_name = "PROGRAM")]
        via: Option<Vec<OsString>>,
        /// Run the protocol over histor's own stdin and stdout, as a forced command.
        #[arg(long)]
        stdio: bool,
        /// Hold new records this long, such as 48h; below 24h only from a terminal.
        // §FS-replica.1 item 5 §FS-replica.9 item 3
        #[arg(long, value_name = "DURATION")]
        hold: Option<String>,
    },
    /// Print each configured scope's local sender state: heads, hold, receipt, faults.
    Status {
        /// The sender's configuration, a root-installed histor.sender.v1 file.
        // §FS-replica.9 item 9
        #[arg(long, value_name = "FILE")]
        config: PathBuf,
    },
    /// Delete one erasure's targets from a replica epoch, after the owner's decision.
    EraseConfirm {
        /// The enrollment to read instead of /etc/histor/home.toml.
        // §FS-replica.10 item 2
        #[arg(long, value_name = "FILE")]
        enrollment: Option<PathBuf>,
        /// The scope's full id: 32 lowercase hex digits.
        // Not `scope`, the global option's id. §FS-replica.10 item 2
        #[arg(value_name = "SCOPE_ID")]
        scope_id: String,
        /// The epoch, live or frozen: a decimal of at least 1.
        #[arg(value_name = "EPOCH")]
        epoch: String,
        /// The erase-intent record whose targets to delete: 64 lowercase hex digits.
        #[arg(value_name = "INTENT")]
        intent: String,
    },
}

/// `receive` takes none of the global options but `--offline`, since it
/// opens no channel of its own; `send` takes its vaults from its
/// configuration, so `--store` is refused. Each is `usage`, exit 2, before
/// anything is read. §FS-replica.1 item 2 §FS-replica.9 item 1
pub fn refuse_globals(a: &Args, g: &Cli) -> Option<ErrorEnv> {
    let refuse = |d: &str| Some(ErrorEnv::new(OP, "usage", d));
    match a.form {
        Form::Receive { .. }
            if g.scope.is_some() || g.store.is_some() || g.format.is_some() || g.json =>
        {
            refuse("replica receive takes no --scope, --store, --format or --json")
        }
        Form::Send { .. } | Form::Status { .. } if g.store.is_some() => refuse(
            "replica send and status read their vaults from the configuration, never --store",
        ),
        // §FS-replica.10 item 2
        Form::EraseConfirm { .. } if g.scope.is_some() || g.store.is_some() => refuse(
            "replica erase-confirm takes its vault from the enrollment, never --scope or --store",
        ),
        _ => None,
    }
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match a.form {
        Form::Receive { enrollment } => receive_on(
            enrollment.as_deref().unwrap_or(Path::new(DEFAULT_PATH)),
            &Process::current(),
        ),
        Form::Send {
            config,
            via,
            stdio,
            hold,
        } => send_on(g, &config, via, stdio, hold.as_deref()),
        Form::Status { config } => status_on(g, &config),
        Form::EraseConfirm {
            enrollment,
            scope_id,
            epoch,
            intent,
        } => {
            let path = enrollment.as_deref().unwrap_or(Path::new(DEFAULT_PATH));
            match confirm::run(path, &scope_id, &epoch, &intent, &Process::current()) {
                Ok(id) => Outcome::changed(g, &confirmed(id), None),
                Err(f) => {
                    let e = ErrorEnv::new(OP, f.code, f.detail).with_exit(f.exit);
                    match f.changed {
                        Some(id) => Outcome::changed(g, &confirmed(id), Some(e)),
                        None => Outcome::refuse(e),
                    }
                }
            }
        }
    }
}

/// The result of an erase-confirm that deleted: it appended no record and
/// matched the intent. §FS-replica.10 item 2 §FS-cli.5 item 1
fn confirmed(intent: crate::model::ids::RecordId) -> ResultEnv {
    ResultEnv::noop(OP, Some(intent), Vec::new(), Vec::new())
}

fn usage(detail: impl Into<String>) -> Outcome {
    Outcome::refuse(ErrorEnv::new(OP, "usage", detail))
}

/// The transport the call names: exactly one of `--via` and `--stdio`, and
/// `--via` with an absolute program, never under `--offline`.
/// §FS-replica.1 item 1 §FS-cli.2 item 3
fn over(g: &Global, via: Option<Vec<OsString>>, stdio: bool) -> Result<Over, &'static str> {
    let form = match (via, stdio) {
        (None, true) => Over::Stdio,
        (Some(v), false) => {
            let (program, args) = v.split_first().expect("clap takes at least one value");
            let program = PathBuf::from(program);
            if !program.is_absolute() {
                return Err("--via needs an absolute PROGRAM; histor searches no PATH");
            }
            Over::Via(program, args.to_vec())
        }
        _ => return Err("replica send takes one of --via PROGRAM [ARG]... and --stdio"),
    };
    if g.offline && form != Over::Stdio {
        return Err("--offline forbids --via, which opens a channel; --stdio is allowed");
    }
    Ok(form)
}

/// Runs `send`: the form, then the configuration, the scope and the state
/// directory, each a single `histor.error.v1` before any scope; then one
/// result per scope. `--via` prints them with an empty stderr; `--stdio`
/// prints none and leaves one error when a scope failed.
/// §FS-replica.9 items 1, 6 and 7 §FS-cli.5 item 2 §FS-cli.3 item 5
fn send_on(
    g: &Global,
    path: &Path,
    via: Option<Vec<OsString>>,
    stdio: bool,
    hold: Option<&str>,
) -> Outcome {
    let form = match over(g, via, stdio) {
        Ok(f) => f,
        Err(d) => return usage(d),
    };
    let hold = match hold.map(|h| config::duration(h, true)) {
        None => None,
        Some(None) => return usage("--hold takes a DURATION such as 24h or 48h, or 0"),
        Some(Some(n)) if n < MIN_HOLD_HOURS && !std::io::stdin().is_terminal() => {
            return usage("--hold below 24h needs a terminal on stdin");
        }
        Some(n) => n,
    };
    let c = match configured(path) {
        Ok(c) => c,
        Err(e) => return Outcome::refuse(e),
    };
    let rows = match rows(g, &c) {
        Ok(r) => r,
        Err(e) => return Outcome::refuse(e),
    };
    let dir = match StateDir::open(&c.state, &Process::current()) {
        Ok(d) => d,
        Err(Refusal::Usage(d)) => return usage(d),
        Err(Refusal::Locked) => {
            let d = "another send holds the state directory's lock";
            return Outcome::refuse(ErrorEnv::new(OP, "lock_failed", d));
        }
    };
    let reports = send::run(&c, &rows, &form, &dir, hold.unwrap_or(c.hold_hours));
    let exit = output::exit(&reports);
    if form == Over::Stdio {
        return match reports.iter().find(|r| !r.ended.status.ok()) {
            None => Outcome::answer(Vec::new()),
            Some(r) => Outcome::refuse(failed(r)),
        };
    }
    let stdout = reports
        .iter()
        .flat_map(|r| emit(g, &r.to_value()))
        .collect();
    Outcome {
        exit,
        ..Outcome::answer(stdout)
    }
}

/// The configuration at `path`, or the `usage` refusing it.
/// §FS-replica.9 item 1
fn configured(path: &Path) -> Result<Config, ErrorEnv> {
    config::load(path).map_err(|why| {
        let d = format!("the configuration {} is refused: {}", path.display(), why.0);
        ErrorEnv::new(OP, "usage", d)
    })
}

/// The rows `--scope` selects; one that names no row is `scope_unknown`,
/// exit 2. §FS-cli.3 item 5
fn rows<'c>(g: &Global, c: &'c Config) -> Result<Vec<&'c Row>, ErrorEnv> {
    c.select(g.scope.as_deref()).ok_or_else(|| {
        let d = "--scope names no row of the configuration";
        ErrorEnv::new(OP, "scope_unknown", d).with_exit(2)
    })
}

/// Runs `status`: the configuration and the scope as send reads them,
/// then the state directory read without its lock, and one status per
/// scope; a state file that cannot be read is `io_failed`.
/// §FS-replica.9 item 9
fn status_on(g: &Global, path: &Path) -> Outcome {
    let c = match configured(path) {
        Ok(c) => c,
        Err(e) => return Outcome::refuse(e),
    };
    let rows = match rows(g, &c) {
        Ok(r) => r,
        Err(e) => return Outcome::refuse(e),
    };
    let dir = match StateDir::peek(&c.state) {
        Ok(d) => d,
        Err(d) => return usage(d),
    };
    match status::report(&c, &rows, dir.as_ref(), SystemTime::now()) {
        Ok(values) => Outcome::answer(values.iter().flat_map(|v| emit(g, v)).collect()),
        Err(()) => {
            let d = "a file of the state directory cannot be read";
            Outcome::refuse(ErrorEnv::new(OP, "io_failed", d).with_exit(1))
        }
    }
}

/// The one error a forced command leaves: the first failing scope's code,
/// with no byte home sent. §FS-replica.9 item 7 §FS-replica.14 item 4
fn failed(r: &Report) -> ErrorEnv {
    let code = r.ended.code.unwrap_or("replica_refused");
    let d = format!("scope {} ended {}", r.scope.hex(), r.ended.status.as_str());
    ErrorEnv::new(OP, code, d).with_exit(1)
}

/// The fixed detail of each session refusal: never a byte the peer sent.
/// §FS-replica.14 item 4
fn detail(code: &str) -> &'static str {
    match code {
        "scope_forbidden" => "this uid is no enrolled, unretired receiver",
        "lock_failed" => "the session lock is held or missing",
        "protocol_unsupported" => "the peer speaks another protocol",
        "protocol_violation" => "the peer broke the protocol",
        "unit_too_large" => "a record is over the session's max_record_bytes",
        "transport_failed" => "the peer made no progress, or the session reached its deadline",
        _ => "the session failed",
    }
}

/// How long the cut waits for its ledger line and envelope before it
/// exits. §FS-replica.13 item 1
const CUT_WAIT: Duration = Duration::from_secs(5);

/// What the watchdog does when it cuts the session: a line of the sessions
/// ledger, one envelope on stderr, and exit 1, with no further frame. The
/// two are written by a thread of their own, so a ledger or stderr that
/// blocks holds the exit at most [`CUT_WAIT`]. §FS-replica.13 item 1
fn cut(entry: Option<Receiver>) -> impl FnOnce() + Send + 'static {
    move || {
        let (done, wait) = mpsc::channel();
        std::thread::spawn(move || {
            let code = "transport_failed";
            if let Some(entry) = entry {
                let e = Event::Refused {
                    code: Code::of(code),
                    detail: None,
                    seq: None,
                };
                admit_session::ledger(&entry).sessions(&e);
            }
            let env = ErrorEnv::new(OP, code, detail(code)).with_exit(1);
            let bytes = canonical::to_bytes(&env.to_value()).unwrap_or_default();
            let _ = std::io::stderr().write_all(&bytes);
            let _ = done.send(());
        });
        let _ = wait.recv_timeout(CUT_WAIT);
        std::process::exit(1);
    }
}

/// Runs `receive`: the umask, then the enrollment and its entry's devices,
/// before any frame; then the session on stdin and stdout, watched for
/// progress. A session refusal exits 1, its reused `scope_forbidden`
/// included. §FS-replica.1 item 2 §FS-replica.2 §FS-replica.3 item 3
/// §FS-replica.13 item 1 §FS-cli.4
fn receive_on(enrollment: &Path, p: &Process) -> Outcome {
    if !p.umask_allows_group_read() {
        let d = "the umask masks group read or search; receive needs one such as 027";
        return Outcome::refuse(ErrorEnv::new(OP, "usage", d));
    }
    let e = match enroll::load(enrollment, p) {
        Ok(e) => e,
        Err(why) => {
            let d = format!(
                "the enrollment {} is refused: {}",
                enrollment.display(),
                why.0
            );
            return Outcome::refuse(ErrorEnv::new(OP, "usage", d));
        }
    };
    let entry = e.receiver(p.uid()).cloned();
    if let Some(Err(why)) = entry.as_ref().map(stage::separate) {
        let d = format!("the enrollment {} is refused: {why}", enrollment.display());
        return Outcome::refuse(ErrorEnv::new(OP, "usage", d));
    }
    let progress = Progress::new();
    limits::watch(progress.clone(), limits::timers(), cut(entry));
    let mut out = BufWriter::new(Tracked {
        inner: std::io::stdout().lock(),
        progress: progress.clone(),
    });
    let mut input = Tracked {
        inner: std::io::stdin().lock(),
        progress: progress.clone(),
    };
    match receive::watched(&e, p, &mut input, &mut out, &progress) {
        Ok(_) => Outcome::answer(Vec::new()),
        Err(code) => Outcome::refuse(ErrorEnv::new(OP, code, detail(code)).with_exit(1)),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::cli::ERROR_CODES;
    use crate::replica::proto::REPLICA_CODES;

    /// §FS-cli.6: the error codes `ERROR_CODES` lists are exactly the ones
    /// the spec names before its clause on verify finding codes, the
    /// replica's sixteen among them.
    #[test]
    fn error_codes_are_the_spec_list() {
        let spec = include_str!("../../requirements.md");
        let lead = "The `code` of an error is one of:";
        let start = spec.find(lead).expect("FS-cli.6") + lead.len();
        let end = start
            + spec[start..]
                .find("or a verify finding code")
                .expect("its clause");
        let listed: BTreeSet<&str> = spec[start..end].split('`').skip(1).step_by(2).collect();
        let ours: BTreeSet<&str> = ERROR_CODES.into_iter().collect();
        assert_eq!(listed, ours);
        assert!(REPLICA_CODES.iter().all(|c| ours.contains(c)));
        assert!(ERROR_CODES[ERROR_CODES.len() - 16..] == REPLICA_CODES);
    }
}
