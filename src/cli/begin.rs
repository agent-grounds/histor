//! `histor begin`: bind a work to a launch. §FS-begin
//!
//! `begin [--rhei ROOT] [--repo DIR] [--work W] [--keep-on-exit]
//! [--report NEW-FILE] [-- CMD ARG...]`. The body lands with capture (T3).

use std::ffi::OsString;
use std::path::PathBuf;

use super::{not_implemented, Global, Outcome};

#[derive(clap::Args, Debug)]
#[allow(dead_code)] // read by the body T3 builds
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
    /// Capture custody when the command exits; refused without a command.
    #[arg(long)]
    pub keep_on_exit: bool,
    /// A new file for the JSON begin report, outside any source workspace.
    #[arg(long, value_name = "NEW-FILE")]
    pub report: Option<PathBuf>,
    /// The command to run once, under `HISTOR_WORK` and `HISTOR_WORKTREE`.
    #[arg(last = true, value_name = "CMD")]
    pub command: Vec<OsString>,
}

pub fn run(_g: &Global, _a: Args) -> Outcome {
    not_implemented("begin")
}
