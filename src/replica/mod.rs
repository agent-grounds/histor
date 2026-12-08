//! The replica's two sides, built on the store's one append path: the
//! home's receiver and, later, the origin's sender. Nothing here writes a
//! vault's `HEAD`, and only `cli` depends on this module. §AR-replica

pub mod enroll;
pub mod epoch;
pub mod frame;
pub mod guard;
pub mod hello;
pub mod layout;
pub mod proto;
pub mod receive;
pub mod state_frame;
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
