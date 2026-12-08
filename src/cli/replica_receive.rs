//! `histor replica receive [--enrollment FILE]`, the home's forced command:
//! its start-up checks before any frame, the session on stdin and stdout
//! watched for progress, and the watchdog's cut. §FS-replica.1 item 2
//! §FS-replica.13 item 1 §AR-replica

use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use super::replica::OP;
use super::{ErrorEnv, Outcome};
use crate::replica::admit_session;
use crate::replica::enroll::{self, Receiver};
use crate::replica::guard::Process;
use crate::replica::ledger::Event;
use crate::replica::limits::{self, Progress, Tracked};
use crate::replica::proto::Code;
use crate::replica::{receive, stage};
use crate::store::canonical;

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
pub(super) fn receive_on(enrollment: &Path, p: &Process) -> Outcome {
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
