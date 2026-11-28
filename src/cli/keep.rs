//! `histor keep`: hold targets durably, in five exclusive forms. §FS-keep.1
//!
//! - `keep TARGET... [--repo DIR] [--work W] [--as reviewed|produced|superseded]
//!   [--review ID] [--supersedes GIT-ID] [--observation ID] [--from-json FILE]
//!   [--require-held|--allow-loss REASON]`
//! - `keep --archive TAR --run RUN-ID --digest MANIFEST-SHA`
//! - `keep --all [--publish-witness] [--dry-run]`
//! - `keep --publish-witness`
//! - `keep --dispose DIR [--require-held|--allow-loss REASON]`
//!
//! The body lands with capture (T3), which also refuses mixed forms.

use std::path::PathBuf;

use clap::ValueEnum;

use super::{not_implemented, Global, Outcome};

/// The role of a git target. §FS-keep.3 item 1
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Role {
    Reviewed,
    Produced,
    Superseded,
}

#[derive(clap::Args, Debug)]
#[allow(dead_code)] // read by the body T3 builds
pub struct Args {
    /// rhei, session, mail or pr ids, local root paths, git revisions or refs.
    #[arg(value_name = "TARGET")]
    pub targets: Vec<String>,
    /// A readable checkout, for git targets.
    #[arg(long, value_name = "DIR")]
    pub repo: Option<PathBuf>,
    /// The work to associate; `HISTOR_WORK` is never read implicitly.
    #[arg(long, value_name = "W")]
    pub work: Option<String>,
    /// The role of git targets; `produced` when omitted.
    #[arg(long = "as", value_enum, value_name = "ROLE")]
    pub role: Option<Role>,
    /// The review identity; requires `--as reviewed`.
    #[arg(long, value_name = "ID")]
    pub review: Option<String>,
    /// The predecessor a produced revision supersedes, in one append.
    #[arg(long, value_name = "GIT-ID")]
    pub supersedes: Option<String>,
    /// The caller's observation identity, for idempotency.
    #[arg(long, value_name = "ID")]
    pub observation: Option<String>,
    /// The forge's pull-request JSON for a `pr:` target.
    #[arg(long, value_name = "FILE")]
    pub from_json: Option<PathBuf>,
    /// Exit 1 unless every item is held.
    #[arg(long, conflicts_with = "allow_loss")]
    pub require_held: bool,
    /// Record bytes that cannot be held as a durable loss.
    #[arg(long, value_name = "REASON")]
    pub allow_loss: Option<String>,
    /// A native rhei archive to hold byte-for-byte.
    #[arg(long, value_name = "TAR", requires_all = ["run", "digest"])]
    pub archive: Option<PathBuf>,
    /// The archive's run id.
    #[arg(long, value_name = "RUN-ID", requires = "archive")]
    pub run: Option<String>,
    /// The native evidence-manifest digest.
    #[arg(long, value_name = "MANIFEST-SHA", requires = "archive")]
    pub digest: Option<String>,
    /// Reconcile the whole scope.
    #[arg(long)]
    pub all: bool,
    /// Publish a witness checkpoint.
    #[arg(long)]
    pub publish_witness: bool,
    /// With `--all`: report what would be held, changing nothing.
    #[arg(long, requires = "all", conflicts_with = "publish_witness")]
    pub dry_run: bool,
    /// Whole-boundary custody before a deletion; deletes nothing.
    #[arg(long, value_name = "DIR")]
    pub dispose: Option<PathBuf>,
}

pub fn run(_g: &Global, _a: Args) -> Outcome {
    not_implemented("keep")
}
