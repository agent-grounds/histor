//! The session's limits: each budget, the overflow-safe day count, the
//! watchdog's stall and deadline, and that a byte to or from the peer is
//! progress. §FS-replica.13 items 1-2 §FS-replica.6 item 4

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use super::enroll::Limits;
use super::ledger::{Ledger, Owed};
use super::limits::{timers, watch, Budget, Progress, Sent, Tracked, DEADLINE, STALL};
use super::proto::{Detail, Limit};
use crate::store::testing::TempDir;

fn limits() -> Limits {
    Limits {
        max_object_bytes: 100,
        max_record_bytes: 50,
        session_bytes: 300,
        day_bytes: 1000,
        day_records: 10,
    }
}

/// §FS-replica.6 item 4 §FS-replica.13 item 2: an object over its cap,
/// a unit over `session_bytes` alone, and what is left of the session
/// and the day, each in its code.
#[test]
fn each_size_is_held_to_its_limit_and_budget() {
    let unit = |bytes, records| Sent { bytes, records };
    let mut b = Budget::new(limits(), unit(600, 8));
    let object = Some(Detail::Limit(Limit::Object));
    let whole = Some(Detail::Limit(Limit::Unit));
    assert_eq!(b.object(101, unit(0, 1)), Err(("unit_too_large", object)));
    assert_eq!(b.object(100, unit(201, 1)), Err(("unit_too_large", whole)));
    assert_eq!(b.object(100, unit(200, 1)), Ok(()));
    assert_eq!(b.record(50, unit(0, 1)), Ok(()));
    assert_eq!(b.record(1, unit(0, 2)), Err(("budget_exceeded", None)));
    b.spend(unit(250, 1));
    assert_eq!(b.object(51, unit(0, 0)), Err(("budget_exceeded", None)));
    assert_eq!(b.object(50, unit(0, 0)), Ok(()));
    let mut d = Budget::new(limits(), unit(950, 0));
    assert_eq!(d.object(51, unit(0, 0)), Err(("budget_exceeded", None)));
    d.spend(unit(50, 0));
    assert_eq!(d.record(1, unit(0, 0)), Err(("budget_exceeded", None)));
}

/// §FS-replica.7 item 4 §FS-replica.13 item 2: a day's count read from
/// the untrusted ledger at its largest is spent, never wrapped past it.
#[test]
fn a_ledger_count_at_its_largest_spends_the_day() {
    let b = Budget::new(
        limits(),
        Sent {
            bytes: 0,
            records: u64::MAX,
        },
    );
    let spent = Err(("budget_exceeded", None));
    assert_eq!(b.record(1, Sent::default()), spent);
    let unit = Sent {
        bytes: 0,
        records: u64::MAX,
    };
    assert_eq!(
        Budget::new(limits(), Sent::default()).record(1, unit),
        spent
    );
}

/// A reader of `n` bytes, one each `every`.
struct Trickle(usize, Duration);

impl Read for Trickle {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.0 == 0 || buf.is_empty() {
            return Ok(0);
        }
        std::thread::sleep(self.1);
        self.0 -= 1;
        buf[0] = b'x';
        Ok(1)
    }
}

/// A watchdog with `stall` and a minute's deadline whose cut sets a flag.
fn dog(p: &Arc<Progress>, stall: Duration) -> (Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let cut = Arc::new(AtomicBool::new(false));
    let seen = cut.clone();
    let d = watch(p.clone(), (stall, Duration::from_secs(60)), move || {
        seen.store(true, Ordering::SeqCst)
    });
    (cut, d)
}

/// §FS-replica.13 item 1: a byte read from or written to the peer is
/// progress: a peer that trickles bytes, each within the stall, is never
/// cut, however long it runs past the stall; once its bytes stop, it is.
/// No work lock is held, so only the bytes keep the session alive. The
/// bytes come 50 ms apart and the stall is a second, so a thread woken
/// late on a loaded machine is not read as a stall.
#[test]
fn bytes_to_or_from_the_peer_keep_a_session_alive() {
    let p = Progress::new();
    let stall = Duration::from_secs(1);
    let (cut, d) = dog(&p, stall);
    let (done, got) = mpsc::channel();
    let progress = p.clone();
    let start = std::time::Instant::now();
    std::thread::spawn(move || {
        let mut r = Tracked {
            inner: Trickle(32, Duration::from_millis(50)),
            progress: progress.clone(),
        };
        let mut w = Tracked {
            inner: Vec::new(),
            progress,
        };
        let mut one = [0u8];
        while r.read(&mut one).unwrap() == 1 {
            std::thread::sleep(Duration::from_millis(40));
            w.write_all(&one).unwrap();
        }
        done.send(w.inner.len()).unwrap();
    });
    let moved = got.recv_timeout(Duration::from_secs(60));
    assert_eq!(moved, Ok(32), "every byte moved, the session never cut");
    assert!(
        !cut.load(Ordering::SeqCst),
        "past the stall while bytes move"
    );
    assert!(start.elapsed() > 2 * stall, "the bytes ran past the stall");
    d.join().unwrap();
    assert!(cut.load(Ordering::SeqCst), "cut once the bytes stopped");
    assert_eq!(
        timers(),
        (STALL, DEADLINE),
        "no build but a test's scales them"
    );
}

/// §FS-replica.13 item 1 §FS-replica.8 item 3: once the session goes a
/// stall without a byte the watchdog waits for the work under way, writes
/// the line a repair batch owes, removes the staging and cuts; from then
/// no byte reaches the peer.
#[test]
fn the_watchdog_cuts_a_stalled_session_after_its_work() {
    let t = TempDir::new("watchdog");
    let dir = t.0.join("session");
    std::fs::create_dir(&dir).unwrap();
    let p = Progress::new();
    p.stage(&dir);
    let work = p.work();
    p.owe(Some(Owed {
        ledger: Ledger::new(&t.0, 1 << 20),
        scope: crate::replica::receive_tests::id('a'),
        epoch: 1,
        objects: 2,
    }));
    let (cut, d) = dog(&p, Duration::from_millis(100));
    std::thread::sleep(Duration::from_millis(400));
    assert!(p.cutting(), "the stall has passed");
    assert!(
        !cut.load(Ordering::SeqCst),
        "a commit under way finishes first"
    );
    assert!(dir.exists());
    drop(work);
    d.join().unwrap();
    assert!(cut.load(Ordering::SeqCst));
    assert!(!dir.exists(), "the cut removed the session's buffers");
    let repaired = std::fs::read_dir(&t.0)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".ledger."))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect::<String>();
    assert!(repaired.contains("\"event\":\"repaired\""), "{repaired}");
    assert!(repaired.contains("\"objects\":\"2\""), "{repaired}");
    let (tx, rx) = mpsc::channel();
    let progress = p.clone();
    std::thread::spawn(move || {
        let mut w = Tracked {
            inner: Vec::new(),
            progress,
        };
        let _ = w.write_all(b"frame");
        let _ = tx.send(w.inner);
    });
    let sent = rx.recv_timeout(Duration::from_millis(300));
    assert!(sent.is_err(), "no byte moves once the session is cut");
}

/// §FS-replica.13 item 1: a session that keeps making progress is still
/// cut at its deadline.
#[test]
fn the_watchdog_cuts_a_busy_session_at_its_deadline() {
    let p = Progress::new();
    let cut = Arc::new(AtomicBool::new(false));
    let seen = cut.clone();
    let deadline = Duration::from_millis(200);
    let dog = watch(p.clone(), (Duration::from_secs(60), deadline), move || {
        seen.store(true, Ordering::SeqCst)
    });
    let start = std::time::Instant::now();
    while !cut.load(Ordering::SeqCst) {
        assert!(start.elapsed() < Duration::from_secs(20), "never cut");
        p.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(start.elapsed() >= deadline);
    dog.join().unwrap();
}
