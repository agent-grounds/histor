//! The replica's two sides, built on the store's one append path: the
//! home's receiver and, later, the origin's sender. Nothing here writes a
//! vault's `HEAD`, and only `cli` depends on this module. §AR-replica

pub mod enroll;
pub mod frame;
pub mod guard;
pub mod hello;
pub mod layout;
pub mod proto;
pub mod state_frame;

#[cfg(test)]
mod enroll_tests;
#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod proto_tests;
