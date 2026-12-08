//! The session's limits: the budgets each record and object header is held
//! to before a byte of it is buffered, and the watchdog that ends a session
//! after 120 s without progress or at 3 h. The watchdog is a thread that
//! reads the session's progress from atomics; it calls no `poll(2)`, and it
//! waits for a commit or repair under way before it cuts.
//! §FS-replica.13 items 1-2 §FS-replica.6 item 4 §AR-replica.2 item 3

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::enroll::Limits;
use super::proto::{Detail, Limit};
use crate::failpoint;

/// A session ends after this long without progress. §FS-replica.13 item 1
pub const STALL: Duration = Duration::from_secs(120);

/// A session ends this long after it starts. §FS-replica.13 item 1
pub const DEADLINE: Duration = Duration::from_secs(3 * 60 * 60);

/// A refusal of a scope: its code and typed detail. §FS-replica.4 item 1
pub type Refusal = (&'static str, Option<Detail>);

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a session and its watchdog share: when a byte last moved, the
/// lock a commit or repair holds while it runs, and the session
/// directories a cut removes.
#[derive(Debug)]
pub struct Progress {
    start: Instant,
    /// Milliseconds from `start` to the last byte read or written.
    last: AtomicU64,
    work: Mutex<()>,
    staging: Mutex<Vec<PathBuf>>,
}

impl Progress {
    pub fn new() -> Arc<Progress> {
        Arc::new(Progress {
            start: Instant::now(),
            last: AtomicU64::new(0),
            work: Mutex::new(()),
            staging: Mutex::new(Vec::new()),
        })
    }

    /// A byte moved: the session made progress. §FS-replica.13 item 1
    pub fn tick(&self) {
        let ms = self.start.elapsed().as_millis();
        self.last
            .store(u64::try_from(ms).unwrap_or(u64::MAX), Ordering::Relaxed);
    }

    fn idle(&self) -> Duration {
        let last = Duration::from_millis(self.last.load(Ordering::Relaxed));
        self.start.elapsed().saturating_sub(last)
    }

    /// Held while a commit or repair runs, so a cut lets it finish first.
    pub fn work(&self) -> MutexGuard<'_, ()> {
        locked(&self.work)
    }

    /// A session directory a cut removes, while it lives.
    pub fn stage(&self, dir: &Path) {
        locked(&self.staging).push(dir.to_path_buf());
    }

    pub fn unstage(&self, dir: &Path) {
        locked(&self.staging).retain(|d| d != dir);
    }
}

/// A peer's stream whose every byte is progress.
pub struct Tracked<T> {
    pub inner: T,
    pub progress: Arc<Progress>,
}

impl<R: Read> Read for Tracked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.progress.tick();
        }
        Ok(n)
    }
}

impl<W: Write> Write for Tracked<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        if n > 0 {
            self.progress.tick();
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// The stall and the deadline as this build runs them: a `failpoints`
/// build may scale them. §FS-replica.13 item 1
pub fn timers() -> (Duration, Duration) {
    (failpoint::scaled(STALL), failpoint::scaled(DEADLINE))
}

/// Starts the watchdog of `p`. Once the session has gone `stall` without
/// progress, or `deadline` since it began, it takes the work lock, so a
/// commit or repair under way finishes first and none starts after; it
/// removes the session's directories of buffers and calls `cut`, which in
/// `receive` exits the process. §FS-replica.13 item 1 §FS-replica.5 item 5
pub fn watch(
    p: Arc<Progress>,
    (stall, deadline): (Duration, Duration),
    cut: impl FnOnce() + Send + 'static,
) -> JoinHandle<()> {
    let every = (stall.min(deadline) / 8).clamp(Duration::from_millis(5), Duration::from_secs(1));
    std::thread::spawn(move || loop {
        std::thread::sleep(every);
        if p.idle() < stall && p.start.elapsed() < deadline {
            continue;
        }
        let _work = p.work();
        for dir in locked(&p.staging).drain(..) {
            let _ = std::fs::remove_dir_all(dir);
        }
        cut();
        return;
    })
}

/// What a unit has sent so far: its records' lengths and its objects'
/// sizes, and how many records. §FS-replica.6 item 4
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    pub bytes: u64,
    pub records: u64,
}

/// The session's budgets: the entry's limits, what the session's admitted
/// units spent, and what the day's ledger lines say the day spent before
/// the session began. §FS-replica.13 item 2 §FS-replica.7 item 3
#[derive(Clone, Debug)]
pub struct Budget {
    limits: Limits,
    session: Sent,
    day: Sent,
}

impl Budget {
    pub fn new(limits: Limits, day: Sent) -> Budget {
        Budget {
            limits,
            session: Sent::default(),
            day,
        }
    }

    /// The bytes and records spent today, the session's included.
    fn today(&self) -> Sent {
        Sent {
            bytes: self.day.bytes.saturating_add(self.session.bytes),
            records: self.day.records.saturating_add(self.session.records),
        }
    }

    /// Checks `n` more bytes for `unit`: past `session_bytes` with the unit
    /// alone it is `unit_too_large`, past what is left of the session or the
    /// day `budget_exceeded`. §FS-replica.6 item 4
    fn bytes(&self, n: u64, unit: Sent) -> Result<(), Refusal> {
        let with = unit.bytes.saturating_add(n);
        if with > self.limits.session_bytes {
            return Err(("unit_too_large", Some(Detail::Limit(Limit::Unit))));
        }
        let session = self.session.bytes.saturating_add(with);
        let day = self.today().bytes.saturating_add(with);
        match session > self.limits.session_bytes || day > self.limits.day_bytes {
            true => Err(("budget_exceeded", None)),
            false => Ok(()),
        }
    }

    /// Checks a record of `len` bytes that `unit` would take next, once its
    /// checks have passed, and the day's record count. §FS-replica.6 item 4
    pub fn record(&self, len: u64, unit: Sent) -> Result<(), Refusal> {
        self.bytes(len, unit)?;
        let records = self.today().records.saturating_add(unit.records) + 1;
        match records > self.limits.day_records {
            true => Err(("budget_exceeded", None)),
            false => Ok(()),
        }
    }

    /// Checks an object header's `size` before any data frame.
    /// §FS-replica.6 item 4
    pub fn object(&self, size: u64, unit: Sent) -> Result<(), Refusal> {
        if size > self.limits.max_object_bytes {
            return Err(("unit_too_large", Some(Detail::Limit(Limit::Object))));
        }
        self.bytes(size, unit)
    }

    /// Spends an admitted unit.
    pub fn spend(&mut self, unit: Sent) {
        self.session.bytes = self.session.bytes.saturating_add(unit.bytes);
        self.session.records = self.session.records.saturating_add(unit.records);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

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

    /// §FS-replica.13 item 1: bytes keep a session alive, and once it goes
    /// a stall without one the watchdog waits for the work under way,
    /// removes the staging and cuts.
    #[test]
    fn the_watchdog_cuts_a_stalled_session_after_its_work() {
        let t = crate::store::testing::TempDir::new("watchdog");
        let dir = t.0.join("session");
        std::fs::create_dir(&dir).unwrap();
        let p = Progress::new();
        p.stage(&dir);
        let cut = Arc::new(AtomicBool::new(false));
        let work = p.work();
        let seen = cut.clone();
        let stall = Duration::from_millis(100);
        let dog = watch(p.clone(), (stall, Duration::from_secs(60)), move || {
            seen.store(true, Ordering::SeqCst)
        });
        let mut r = Tracked {
            inner: &b"abc"[..],
            progress: p.clone(),
        };
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(50));
            r.read_exact(&mut [0u8]).unwrap();
        }
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            !cut.load(Ordering::SeqCst),
            "a commit under way finishes first"
        );
        assert!(dir.exists());
        drop(work);
        dog.join().unwrap();
        assert!(cut.load(Ordering::SeqCst));
        assert!(!dir.exists(), "the cut removed the session's buffers");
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
}
