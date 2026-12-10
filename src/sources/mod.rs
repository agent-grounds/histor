//! One adapter per source, each reading only what its producer retains, and
//! the one append that turns a call's targets into a record. §AR-sources

pub mod capture;
pub mod forge;
pub mod held;
pub mod locate;
pub mod native;
pub mod panta;
pub mod pinned;
pub mod pull;
pub mod revisions;
pub mod rhei;
pub mod scope;
pub mod served;
mod served_line;
mod session_tree;
pub mod sessions;
pub mod spawns;
pub mod started;
pub mod subagents;
pub mod unnamed;
pub mod workspace;
