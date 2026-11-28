//! `histor erase object:<64hex> --reason TEXT [--reason-code CODE]
//! [--dry-run]`: container-aware erasure with a tombstone. §FS-erase
//! The body lands with query and recovery (T4).

use clap::ValueEnum;

use super::{not_implemented, Global, Outcome};

/// The reason codes. §FS-erase.1 item 2
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "snake_case")]
pub enum ReasonCode {
    OwnerRequest,
    SecretExposure,
    PrivacyRemoval,
    RetentionRequest,
}

#[derive(clap::Args, Debug)]
#[allow(dead_code)] // read by the body T4 builds
pub struct Args {
    /// One full 64-digit object id.
    #[arg(value_name = "object:<64hex>")]
    pub target: String,
    #[arg(long, value_name = "TEXT")]
    pub reason: String,
    #[arg(long, value_enum, value_name = "CODE", default_value = "owner_request")]
    pub reason_code: ReasonCode,
    /// Print the closure and the blast radius, changing nothing.
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(_g: &Global, _a: Args) -> Outcome {
    not_implemented("erase")
}
