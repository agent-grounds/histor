//! Integration tests: the `histor` binary run against vaults in fresh
//! temporary homes, with synthetic data only.

// With `replica-proof` the replica tests are plain functions for the proof's
// runner, and none of them would run here.
#[cfg(feature = "replica-proof")]
compile_error!("replica-proof builds the replica proof's runner alone: --test replica");

mod append;
mod audit;
mod capture;
mod common;
mod fixture;
mod heads;
mod help;
mod init;
mod launch;
mod members;
mod query;
mod read;
mod replica_ack_bounds;
mod replica_ack_faults;
mod replica_acks;
mod replica_answers;
mod replica_behind_repair;
mod replica_chain;
mod replica_config;
mod replica_confirm;
mod replica_cut;
mod replica_deadline;
mod replica_e2e;
mod replica_e2e_ack_refusals;
mod replica_e2e_acks;
mod replica_e2e_epoch;
mod replica_e2e_hold;
mod replica_e2e_home;
mod replica_e2e_resume;
mod replica_e2e_wire;
mod replica_epoch_accept;
mod replica_epoch_bindings;
mod replica_epoch_home;
mod replica_epoch_hook;
mod replica_epoch_package;
mod replica_epoch_readers;
mod replica_epoch_refusals;
mod replica_epoch_rewritten;
mod replica_epochs;
mod replica_erase;
mod replica_erasure;
mod replica_faults;
mod replica_first;
mod replica_frames;
mod replica_handshake;
mod replica_hold;
mod replica_hold_clock;
mod replica_home;
mod replica_hostile;
mod replica_judge;
mod replica_late;
mod replica_limits;
mod replica_lock;
mod replica_observe;
mod replica_offer;
mod replica_open;
mod replica_pair;
mod replica_peer;
mod replica_receive;
mod replica_relay;
mod replica_relay_bounds;
mod replica_repair;
mod replica_resume;
mod replica_send;
mod replica_send_limits;
mod replica_send_repair;
mod replica_sender;
mod replica_session;
mod replica_status;
mod replica_sticky_repair;
#[cfg(feature = "failpoints")]
mod replica_timers;
mod replica_unreadable;
mod replica_verdict;
mod replica_wire;
mod review;
mod roots;
mod sessions;
mod verify;
mod verify_native;
mod verify_objects;
