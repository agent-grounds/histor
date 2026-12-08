//! The replica's two sides, built on the store's one append path: the
//! home's receiver and the origin's sender. Nothing here writes a
//! vault's `HEAD`, and only `cli` depends on this module. §AR-replica

mod accept;
mod ack_verify;
pub mod acks;
pub mod admit_session;
mod commit;
pub mod config;
pub mod confirm;
pub mod control;
mod cut;
pub mod enroll;
pub mod epoch;
mod erasures;
mod exchange;
mod faults;
pub mod frame;
pub mod guard;
pub mod hello;
mod hold;
mod judge;
mod late;
pub mod layout;
pub mod ledger;
pub mod limits;
mod need;
mod origin;
pub mod output;
pub mod proto;
pub mod receive;
mod repair;
pub mod resume;
mod scope;
pub mod send;
mod serve;
pub mod stage;
pub mod state;
pub mod state_frame;
pub mod status;
mod transport;
mod unit;
mod verdict;

#[cfg(test)]
mod ack_verify_tests;
#[cfg(all(test, feature = "failpoints"))]
mod admit_tests;
#[cfg(test)]
mod enroll_tests;
#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod hold_tests;
#[cfg(test)]
mod ledger_tests;
#[cfg(test)]
mod limits_tests;
#[cfg(test)]
mod origin_tests;
#[cfg(test)]
mod proto_tests;
#[cfg(test)]
mod receive_tests;
#[cfg(test)]
mod resume_tests;
#[cfg(test)]
mod sender_tests;
#[cfg(test)]
mod stage_tests;
#[cfg(test)]
mod start_tests;
#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod verdict_tests;
