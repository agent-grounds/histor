//! `histor link FROM TO --as TYPE [--evidence SELECTOR]`: declare a missing
//! association. §FS-link. The body lands with query and recovery (T4).

use clap::ValueEnum;

use super::{not_implemented, Global, Outcome};

/// The seven relation types; anything else is exit 2. §FS-link item 1
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum RelationType {
    PartOf,
    Authored,
    Lands,
    Rewrites,
    Reviews,
    Supersedes,
    Answers,
}

#[derive(clap::Args, Debug)]
#[allow(dead_code)] // read by the body T4 builds
pub struct Args {
    #[arg(value_name = "FROM")]
    pub from: String,
    #[arg(value_name = "TO")]
    pub to: String,
    #[arg(long = "as", value_enum, value_name = "TYPE")]
    pub relation: RelationType,
    #[arg(long, value_name = "SELECTOR")]
    pub evidence: Option<String>,
}

pub fn run(_g: &Global, _a: Args) -> Outcome {
    not_implemented("link")
}
