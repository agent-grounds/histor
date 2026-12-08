//! `histor replica receive [--enrollment FILE]`, the home's forced command;
//! `send`, `status` and `erase-confirm` follow with their slices.
//! §FS-replica.1 §AR-replica

use std::io::BufWriter;
use std::path::{Path, PathBuf};

use clap::Subcommand;

use super::{ErrorEnv, Global, Outcome};
use crate::replica::enroll::{self, DEFAULT_PATH};
use crate::replica::guard::Process;
use crate::replica::receive;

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
        _ => "the session failed",
    }
}

/// Runs `receive`: the umask, then the enrollment, before any frame; then
/// the session on stdin and stdout. A session refusal exits 1, its reused
/// `scope_forbidden` included. §FS-replica.1 item 2 §FS-replica.2 §FS-cli.4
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
    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut input = std::io::stdin().lock();
    match receive::run(&e, p, &mut input, &mut out) {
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
