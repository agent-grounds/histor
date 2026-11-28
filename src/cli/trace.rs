//! `histor trace SELECTOR [--repo DIR|REPO-ID] [--rev GIT-ID] [--at RECORD]
//! [--models] [--require-complete] [--format text|json|pr]`. §FS-trace
//!
//! The reader flags `--line`, `--work`, `--pr` and `--message` select one
//! entity as the positional selector would; two of them, or one with a
//! positional selector, is exit 2. §FS-identifiers.6 The body lands with
//! query and recovery (T4).

use super::{not_implemented, Global, Outcome};

#[derive(clap::Args, Debug)]
#[command(group = clap::ArgGroup::new("entity").required(true).multiple(false)
    .args(["selector", "line", "work", "pr", "message"]))]
#[allow(dead_code)] // read by the body T4 builds
pub struct Args {
    #[arg(value_name = "SELECTOR")]
    pub selector: Option<String>,
    /// A readable checkout or a logical repository id.
    #[arg(long, value_name = "DIR|REPO-ID")]
    pub repo: Option<String>,
    /// The revision a line or path query resolves at.
    #[arg(long, value_name = "GIT-ID")]
    pub rev: Option<String>,
    /// Answer from the chain prefix through this record.
    #[arg(long, value_name = "RECORD")]
    pub at: Option<String>,
    /// Expand the model rows in text.
    #[arg(long)]
    pub models: bool,
    /// Exit 3 for a partial answer and 4 for no record.
    #[arg(long)]
    pub require_complete: bool,
    #[arg(long, value_name = "PATH:START[-END]")]
    pub line: Option<String>,
    #[arg(long, value_name = "W")]
    pub work: Option<String>,
    #[arg(long, value_name = "PR")]
    pub pr: Option<String>,
    #[arg(long, value_name = "MESSAGE-ID")]
    pub message: Option<String>,
}

pub fn run(_g: &Global, _a: Args) -> Outcome {
    not_implemented("trace")
}
