//! The session's limits: the budgets each record and object header is held
//! to before a byte of it is buffered, and the watchdog that ends a session
//! after 120 s without progress or at 3 h. The watchdog is a thread that
//! reads the session's progress from atomics; it calls no `poll(2)`. Once it
//! decides to cut, no further byte of the peer moves, and it waits for a
//! commit or repair under way, with its ledger line, before it cuts.
//! §FS-replica.13 items 1-2 §FS-replica.6 item 4 §AR-replica.2 item 3

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::enroll::Limits;
use super::ledger::Owed;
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

/// What a session and its watchdog share: when a byte last moved, whether
/// a cut has begun, the lock a commit, a repair or a new buffer holds while
/// it runs, the session directories a cut removes, and the ledger line a
/// cut writes for a repair batch it ends.
#[derive(Debug)]
pub struct Progress {
    start: Instant,
    /// Milliseconds from `start` to the last byte read or written.
    last: AtomicU64,
    cutting: AtomicBool,
    work: Mutex<()>,
    staging: Mutex<Vec<PathBuf>>,
    owed: Mutex<Option<Owed>>,
}

impl Progress {
    pub fn new() -> Arc<Progress> {
        Arc::new(Progress {
            start: Instant::now(),
            last: AtomicU64::new(0),
            cutting: AtomicBool::new(false),
            work: Mutex::new(()),
            staging: Mutex::new(Vec::new()),
            owed: Mutex::new(None),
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

    /// Whether the watchdog has begun to cut the session.
    pub fn cutting(&self) -> bool {
        self.cutting.load(Ordering::SeqCst)
    }

    /// Held while a commit or repair runs with its ledger line, and while a
    /// session directory or a buffer is made, so a cut lets the one finish
    /// first and finds the other.
    pub fn work(&self) -> MutexGuard<'_, ()> {
        locked(&self.work)
    }

    /// Sets the line a cut writes for a repair batch it ends, or none;
    /// called under [`Progress::work`]. §FS-replica.8 item 3
    pub fn owe(&self, line: Option<Owed>) {
        *locked(&self.owed) = line;
    }

    /// Writes the line owed, once. §FS-replica.8 item 3
    pub fn settle(&self) {
        let owed = locked(&self.owed).take();
        if let Some(o) = owed {
            o.write();
        }
    }

    /// A session directory a cut removes, while it lives; registered under
    /// [`Progress::work`] before the directory is made.
    pub fn stage(&self, dir: &Path) {
        locked(&self.staging).push(dir.to_path_buf());
    }

    pub fn unstage(&self, dir: &Path) {
        locked(&self.staging).retain(|d| d != dir);
    }
}

/// A peer's stream whose every byte is progress, and that moves no byte
/// once a cut has begun: the cut ends the process. §FS-replica.13 item 1
pub struct Tracked<T> {
    pub inner: T,
    pub progress: Arc<Progress>,
}

impl<T> Tracked<T> {
    fn halt(&self) {
        while self.progress.cutting() {
            std::thread::park();
        }
    }
}

impl<R: Read> Read for Tracked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.halt();
        let n = self.inner.read(buf)?;
        self.halt();
        if n > 0 {
            self.progress.tick();
        }
        Ok(n)
    }
}

impl<W: Write> Write for Tracked<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.halt();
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
/// progress, or `deadline` since it began, it stops the peer's bytes and
/// takes the work lock, so a commit or repair under way finishes with its
/// ledger line first and no work or buffer starts after; it writes the line
/// a repair batch it ends owes, removes the session's directories of
/// buffers and calls `cut`, which in `receive` exits the process.
/// §FS-replica.13 item 1 §FS-replica.5 item 5 §FS-replica.8 item 3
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
        p.cutting.store(true, Ordering::SeqCst);
        let _work = p.work();
        p.settle();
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
        // The day's count is read from the untrusted ledger: never wrap.
        let records = self.today().records.saturating_add(unit.records);
        let records = records.saturating_add(1);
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
