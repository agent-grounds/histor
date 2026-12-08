//! The replica's two sides, built on the store's one append path: the
//! home's receiver and, later, the origin's sender. Nothing here writes a
//! vault's `HEAD`, and only `cli` depends on this module. §AR-replica

pub mod admit_session;
pub mod control;
pub mod enroll;
pub mod epoch;
pub mod frame;
pub mod guard;
pub mod hello;
pub mod layout;
pub mod ledger;
pub mod limits;
mod need;
pub mod proto;
pub mod receive;
pub mod stage;
pub mod state_frame;
mod unit;
mod verdict;

#[cfg(test)]
mod enroll_tests;
#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod proto_tests;
#[cfg(test)]
mod receive_tests;
#[cfg(test)]
mod start_tests;
#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod verdict_tests;
