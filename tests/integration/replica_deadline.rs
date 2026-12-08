//! The session's deadline at a real receive: a peer whose bytes keep coming,
//! each well within the stall, is still cut once the deadline passes since
//! the session began. Only a `failpoints` build reads the self-owned
//! enrollment a test can write, and scales the timers.
//! §FS-replica.13 item 1 §FS-acceptance.7 item 4
#![cfg(feature = "failpoints")]

use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::replica_chain::{enroll, oid, scope, Chain, LIMITS, POLICY};
use crate::replica_peer::{frame, offered, Home};
use crate::replica_wire::{
    armed, buffers, ledger, sessions_left, Peer, DATA, NEED, OBJECT, RECORD,
};

/// The timers this test runs under: the 120 s stall becomes 600 ms, so a
/// frame every 20 ms keeps it well within the stall on a loaded machine,
/// and the 3 h deadline 54 s.
const TIMERS: &str = "timers=200";
const DEADLINE: Duration = Duration::from_secs(54);

/// §FS-replica.13 item 1: an object sent one byte a data frame every 20 ms,
/// never stalling, is cut at the deadline, neither before it nor long
/// after, while frames still come: the sessions ledger says
/// `transport_failed`, the process exits 1 with that envelope, and no
/// buffer or session directory is left.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_session_past_its_deadline_is_cut() {
    let h = Home::new("rx-deadline");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let x = vec![b'x'; 100_000];
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(&x)]);
    let (mut cmd, _) = armed(&h, TIMERS);
    let start = Instant::now();
    let mut p = Peer::start(&mut cmd);
    p.hello(vec![offered(&a, c.offer(), &["capture"])]);
    p.raw(&frame(RECORD, &r1));
    let (t, page) = p.recv().unwrap();
    assert_eq!(t, NEED);
    for id in page["ids"].as_array().unwrap() {
        if *id != json!(oid(&x)) {
            p.object(id.as_str().unwrap(), POLICY, 1 << 20);
        }
    }
    p.send(OBJECT, &json!({"id": oid(&x), "size": x.len().to_string()}));
    // Frames stop only once the receive has ended, so no stall can end it.
    let mut ended = false;
    while !ended && start.elapsed() < DEADLINE * 3 {
        sleep(Duration::from_millis(20));
        p.raw(&frame(DATA, b"x"));
        ended = p.child.try_wait().unwrap().is_some();
    }
    let elapsed = start.elapsed();
    assert!(ended, "never cut while frames came, after {elapsed:?}");
    assert!(
        elapsed < DEADLINE + Duration::from_secs(10),
        "cut after {elapsed:?}, long past the deadline"
    );
    let (code, err) = p.exit_within(Duration::from_secs(20));
    assert_eq!(code, Some(1), "{err}");
    let env: Value = serde_json::from_str(&err).unwrap();
    assert_eq!(env["code"], "transport_failed");
    assert!(
        elapsed >= DEADLINE - Duration::from_millis(500),
        "cut after {elapsed:?}, before the deadline: a stall, not the deadline"
    );
    let cut = ledger(&h)
        .into_iter()
        .filter(|l| l["code"] == "transport_failed")
        .count();
    assert_eq!(cut, 1);
    assert!(buffers(&h).is_empty());
    assert_eq!(sessions_left(&h), 0);
}
