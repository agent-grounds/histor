//! Integration tests: the `histor` binary run against vaults in fresh
//! temporary homes, with synthetic data only.

mod append;
mod audit;
mod capture;
mod common;
mod fixture;
mod help;
mod init;
mod launch;
mod query;
mod read;
mod replica_answers;
mod replica_chain;
mod replica_config;
mod replica_cut;
mod replica_e2e;
mod replica_e2e_resume;
mod replica_erase;
mod replica_first;
mod replica_frames;
mod replica_handshake;
mod replica_home;
mod replica_hostile;
mod replica_judge;
mod replica_limits;
mod replica_open;
mod replica_pair;
mod replica_peer;
mod replica_receive;
mod replica_repair;
mod replica_send;
mod replica_send_limits;
mod replica_send_repair;
mod replica_sender;
mod replica_session;
#[cfg(feature = "failpoints")]
mod replica_timers;
mod replica_verdict;
mod replica_wire;
mod review;
mod roots;
mod sessions;
mod verify;
mod verify_native;
mod verify_objects;
