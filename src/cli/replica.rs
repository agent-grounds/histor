//! `histor replica receive [--enrollment FILE]`, the home's forced command;
//! `send`, `status` and `erase-confirm` follow with their slices.
//! §FS-replica.1 §AR-replica

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use clap::Subcommand;

use super::{ErrorEnv, Global, Outcome};
use crate::replica::admit_session;
use crate::replica::enroll::{self, Receiver, DEFAULT_PATH};
use crate::replica::guard::Process;
use crate::replica::ledger::Event;
use crate::replica::limits::{self, Progress, Tracked};
use crate::replica::proto::Code;
use crate::replica::{receive, stage};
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
}

/// `receive` takes none of the global options but `--offline`, since it
/// opens no channel of its own; each other is `usage`, exit 2, before
/// anything is read. `--offline` needs no check. §FS-replica.1 item 2
pub fn refuse_globals(a: &Args, given: bool) -> Option<ErrorEnv> {
    match a.form {
        Form::Receive { .. } if given => Some(ErrorEnv::new(
            OP,
            "usage",
            "replica receive takes no --scope, --store, --format or --json",
        )),
        Form::Receive { .. } => None,
    }
}

pub fn run(_g: &Global, a: Args) -> Outcome {
    match a.form {
        Form::Receive { enrollment } => receive_on(
            enrollment.as_deref().unwrap_or(Path::new(DEFAULT_PATH)),
            &Process::current(),
        ),
    }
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
