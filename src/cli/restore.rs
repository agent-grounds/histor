//! `histor restore`: export a recovery tree or a scope image. §FS-restore.1
//!
//! - `restore SELECTOR --to NEW-DIR [--at RECORD] [--code-base REPO]... [--allow-partial]`
//! - `restore --scope-image --to NEW-DIR [--at RECORD]`
//!
//! The body lands with query and recovery (T4).

use std::path::PathBuf;

use super::{not_implemented, Global, Outcome};

#[derive(clap::Args, Debug)]
#[command(group = clap::ArgGroup::new("form").required(true).multiple(false)
    .args(["selector", "scope_image"]))]
#[allow(dead_code)] // read by the body T4 builds
pub struct Args {
    #[arg(value_name = "SELECTOR")]
    pub selector: Option<String>,
    /// Write a same-owner replica of the vault.
    #[arg(long, conflicts_with_all = ["code_base", "allow_partial"])]
    pub scope_image: bool,
    /// A directory that must not exist yet.
    #[arg(long, value_name = "NEW-DIR")]
    pub to: PathBuf,
    #[arg(long, value_name = "RECORD")]
    pub at: Option<String>,
    /// A repository holding the base of a thin bundle.
    #[arg(long, value_name = "REPO")]
    pub code_base: Vec<PathBuf>,
    #[arg(long)]
    pub allow_partial: bool,
}

pub fn run(_g: &Global, _a: Args) -> Outcome {
    not_implemented("restore")
}
