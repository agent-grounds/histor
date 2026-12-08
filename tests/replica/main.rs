//! The replica's isolated proof: a sender and a receiver, two histor
//! processes over a pipe pair, inside the acceptance isolation, run through
//! every case, a crash at every failpoint, random kills and the measured
//! admission bound. §FS-acceptance.7
//!
//! ```text
//! cargo test --features replica-proof --test replica -- --manifest fixtures/replica/manifest.json
//!     [--only tests|crash|kills|bound]... [--max-record-bytes N] [--max-object-bytes N]
//!     [--session-bytes N] [--kills N] [--seed N] [--span MS] [--jobs N] [--work DIR]
//!     [--report FILE]
//! cargo test --features replica-proof --test replica -- --unisolated-bound
//!     --max-record-bytes N --max-object-bytes N --session-bytes N [--histor FILE]
//!     [--seed N] [--work DIR]
//! ```
//!
//! The outer process finds a wrapper, `unshare`, else `bwrap`, else fails
//! with `harness prerequisite failed: isolation unavailable`, and re-runs
//! itself inside it with `--inside`; the inner process checks its isolation
//! and the manifest before it runs anything. The phase-1 runner's isolation
//! is reused as it is; its goldens are not touched. §FS-acceptance.4
//!
//! `--unisolated-bound` measures the admission bound alone, with no
//! isolation, in a scratch directory it makes and removes, for a home
//! whose container allows no namespace. §FS-acceptance.7 item 7
//!
//! The integration modules below are the replica's integration tests and
//! the helpers they share. The `replica-proof` feature, which this target
//! requires and which sets `failpoints`, compiles each test as a plain
//! function, which the runner calls inside the isolation (`table.rs`).

#[path = "../phase1/isolate.rs"]
mod isolate;

mod after;
mod args;
mod bound;
mod crash;
mod kills;
mod manifest;
mod orphans;
mod pool;
mod procs;
mod run;
mod table;
mod unisolated;
mod units;

#[allow(dead_code)]
#[path = "../integration/common.rs"]
mod common;
#[allow(dead_code)]
#[path = "../integration/fixture.rs"]
mod fixture;
#[path = "../integration/replica_ack_bounds.rs"]
mod replica_ack_bounds;
#[path = "../integration/replica_ack_faults.rs"]
mod replica_ack_faults;
#[path = "../integration/replica_acks.rs"]
mod replica_acks;
#[path = "../integration/replica_answers.rs"]
mod replica_answers;
#[path = "../integration/replica_behind_repair.rs"]
mod replica_behind_repair;
#[path = "../integration/replica_chain.rs"]
mod replica_chain;
#[path = "../integration/replica_config.rs"]
mod replica_config;
#[path = "../integration/replica_confirm.rs"]
mod replica_confirm;
#[path = "../integration/replica_cut.rs"]
mod replica_cut;
#[path = "../integration/replica_deadline.rs"]
mod replica_deadline;
#[path = "../integration/replica_e2e.rs"]
mod replica_e2e;
#[path = "../integration/replica_e2e_ack_refusals.rs"]
mod replica_e2e_ack_refusals;
#[path = "../integration/replica_e2e_acks.rs"]
mod replica_e2e_acks;
#[path = "../integration/replica_e2e_epoch.rs"]
mod replica_e2e_epoch;
#[path = "../integration/replica_e2e_hold.rs"]
mod replica_e2e_hold;
#[path = "../integration/replica_e2e_home.rs"]
mod replica_e2e_home;
#[path = "../integration/replica_e2e_resume.rs"]
mod replica_e2e_resume;
#[path = "../integration/replica_e2e_wire.rs"]
mod replica_e2e_wire;
#[path = "../integration/replica_epoch_accept.rs"]
mod replica_epoch_accept;
#[path = "../integration/replica_epoch_bindings.rs"]
mod replica_epoch_bindings;
#[path = "../integration/replica_epoch_home.rs"]
mod replica_epoch_home;
#[path = "../integration/replica_epoch_hook.rs"]
mod replica_epoch_hook;
#[path = "../integration/replica_epoch_package.rs"]
mod replica_epoch_package;
#[path = "../integration/replica_epoch_readers.rs"]
mod replica_epoch_readers;
#[path = "../integration/replica_epoch_refusals.rs"]
mod replica_epoch_refusals;
#[path = "../integration/replica_epoch_rewritten.rs"]
mod replica_epoch_rewritten;
#[path = "../integration/replica_epochs.rs"]
mod replica_epochs;
#[path = "../integration/replica_erase.rs"]
mod replica_erase;
#[path = "../integration/replica_erasure.rs"]
mod replica_erasure;
#[path = "../integration/replica_faults.rs"]
mod replica_faults;
#[path = "../integration/replica_first.rs"]
mod replica_first;
#[path = "../integration/replica_frames.rs"]
mod replica_frames;
#[path = "../integration/replica_handshake.rs"]
mod replica_handshake;
#[path = "../integration/replica_hold.rs"]
mod replica_hold;
#[path = "../integration/replica_hold_clock.rs"]
mod replica_hold_clock;
#[path = "../integration/replica_home.rs"]
mod replica_home;
#[path = "../integration/replica_hostile.rs"]
mod replica_hostile;
#[path = "../integration/replica_judge.rs"]
mod replica_judge;
#[path = "../integration/replica_late.rs"]
mod replica_late;
#[path = "../integration/replica_limits.rs"]
mod replica_limits;
#[path = "../integration/replica_lock.rs"]
mod replica_lock;
#[path = "../integration/replica_observe.rs"]
mod replica_observe;
#[path = "../integration/replica_offer.rs"]
mod replica_offer;
#[path = "../integration/replica_open.rs"]
mod replica_open;
#[path = "../integration/replica_pair.rs"]
mod replica_pair;
#[path = "../integration/replica_peer.rs"]
mod replica_peer;
#[path = "../integration/replica_receive.rs"]
mod replica_receive;
#[path = "../integration/replica_relay.rs"]
mod replica_relay;
#[path = "../integration/replica_relay_bounds.rs"]
mod replica_relay_bounds;
#[path = "../integration/replica_repair.rs"]
mod replica_repair;
#[path = "../integration/replica_resume.rs"]
mod replica_resume;
#[path = "../integration/replica_send.rs"]
mod replica_send;
#[path = "../integration/replica_send_limits.rs"]
mod replica_send_limits;
#[path = "../integration/replica_send_repair.rs"]
mod replica_send_repair;
#[path = "../integration/replica_sender.rs"]
mod replica_sender;
#[path = "../integration/replica_session.rs"]
mod replica_session;
#[path = "../integration/replica_status.rs"]
mod replica_status;
#[path = "../integration/replica_sticky_repair.rs"]
mod replica_sticky_repair;
#[path = "../integration/replica_timers.rs"]
mod replica_timers;
#[path = "../integration/replica_unreadable.rs"]
mod replica_unreadable;
#[path = "../integration/replica_verdict.rs"]
mod replica_verdict;
#[path = "../integration/replica_wire.rs"]
mod replica_wire;

fn main() {
    std::process::exit(run::main());
}
