//! `histor hook commit-msg MSGFILE` and `histor hook pre-push REMOTE URL`.
//! §FS-hook. The bodies land with capture (T3).

use std::path::PathBuf;

use clap::Subcommand;

use super::{not_implemented, Global, Outcome};

#[derive(clap::Args, Debug)]
pub struct Args {
    #[command(subcommand)]
    pub hook: Hook,
}

#[derive(Subcommand, Debug)]
#[allow(dead_code)] // read by the bodies T3 builds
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

pub fn run(_g: &Global, _a: Args) -> Outcome {
    not_implemented("hook")
}
