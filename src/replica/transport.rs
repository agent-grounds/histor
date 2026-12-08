//! The sender's transport: a child program it is given, run with no shell,
//! no `PATH` search and nothing added to its environment, its stderr sent to
//! `/dev/null`, or histor's own stdin and stdout for a forced command. Histor
//! holds no socket, key or SSH knowledge. A reader thread hands home's
//! frames over a bounded channel and a writer thread takes the sender's;
//! the main thread waits on both with `recv_timeout`, so a stalled read or
//! write ends the session there and the run still logs its outcome. A
//! watchdog thread with atomics kills a stalled child. §FS-replica.1 item 1
//! §FS-replica.9 items 7-8 §AR-replica.2 item 3

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::frame::{self, Type, CAP};
use super::late::Late;
use crate::failpoint::scaled;
use crate::store::canonical;

/// No progress for this long ends the session. §FS-replica.13 item 1
const STALL: Duration = Duration::from_secs(120);
/// The session's deadline. §FS-replica.13 item 1
const DEADLINE: Duration = Duration::from_secs(3 * 3600);
/// How long the child has to exit after `bye`. §FS-replica.1 item 1
const GRACE: Duration = Duration::from_secs(10);
/// Writes go out in pieces this size, each one progress.
const PIECE: usize = 64 << 10;

/// Why the session cannot go on: the transport failed, stalled or hit the
/// deadline, or home sent a frame outside the protocol.
/// §FS-replica.9 items 5 and 8
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    Transport,
    Violation,
}

/// The clock both threads share: when the session started, and when it
/// last moved a byte, in milliseconds since.
struct Clock {
    start: Instant,
    moved: AtomicU64,
    done: AtomicBool,
}

impl Clock {
    fn tick(&self) {
        let now = self.start.elapsed().as_millis() as u64;
        self.moved.store(now, Ordering::Relaxed);
    }

    /// What is left before the stall or the deadline, whichever is first.
    fn left(&self) -> Duration {
        let now = self.start.elapsed();
        let moved = Duration::from_millis(self.moved.load(Ordering::Relaxed));
        let stall = (moved + scaled(STALL)).saturating_sub(now);
        stall.min(scaled(DEADLINE).saturating_sub(now))
    }
}

/// A reader that ticks the clock on every byte it moves.
struct Ticking<R> {
    inner: R,
    clock: Arc<Clock>,
}

impl<R: Read> Read for Ticking<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.clock.tick();
        }
        Ok(n)
    }
}

type Frame = Result<(Type, Vec<u8>), Broken>;

pub struct Transport {
    /// Frames for the writer thread, and its word on each.
    writes: SyncSender<Vec<u8>>,
    wrote: Receiver<bool>,
    frames: Receiver<Frame>,
    clock: Arc<Clock>,
    child: Option<Arc<Mutex<Child>>>,
    /// Whether a write failed: home may have answered before it closed.
    unwritten: bool,
    /// Home's refusal of a scope the sender left before home's empty page,
    /// which may come late. §FS-replica.4 item 4
    pub late: Late,
}

impl Transport {
    /// Starts `program` with `args`: an absolute path, run directly. A
    /// program that cannot start is `transport_failed`. §FS-replica.1 item 1
    pub fn spawn(program: &Path, args: &[OsString]) -> Result<Transport, Broken> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Broken::Transport)?;
        let input = child.stdin.take().ok_or(Broken::Transport)?;
        let output = child.stdout.take().ok_or(Broken::Transport)?;
        Ok(Transport::start(Box::new(input), output, Some(child)))
    }

    /// The protocol over histor's own stdin and stdout. The writer thread
    /// holds its own descriptor of stdout, so a write home never reads
    /// leaves `io::stdout`'s lock free. §FS-replica.1 item 1
    pub fn stdio() -> Transport {
        let out: Box<dyn Write + Send> = match io::stdout().as_fd().try_clone_to_owned() {
            Ok(fd) => Box::new(File::from(fd)),
            Err(_) => Box::new(io::stdout()),
        };
        Transport::start(out, io::stdin(), None)
    }

    fn start(
        out: Box<dyn Write + Send>,
        input: impl Read + Send + 'static,
        child: Option<Child>,
    ) -> Transport {
        let clock = Arc::new(Clock {
            start: Instant::now(),
            moved: AtomicU64::new(0),
            done: AtomicBool::new(false),
        });
        let (tx, frames) = mpsc::sync_channel(4);
        let mut r = Ticking {
            inner: input,
            clock: clock.clone(),
        };
        std::thread::spawn(move || loop {
            let f = read_frame(&mut r);
            let last = f.is_err();
            if tx.send(f).is_err() || last {
                return;
            }
        });
        let (writes, queued) = mpsc::sync_channel::<Vec<u8>>(1);
        let (done, wrote) = mpsc::sync_channel(1);
        let ticks = clock.clone();
        std::thread::spawn(move || write_frames(out, &queued, &done, &ticks));
        let child = child.map(|c| Arc::new(Mutex::new(c)));
        if let Some(c) = child.clone() {
            let watched = clock.clone();
            std::thread::spawn(move || watch(&watched, &c));
        }
        Transport {
            writes,
            wrote,
            frames,
            clock,
            child,
            unwritten: false,
            late: Late::default(),
        }
    }

    /// Writes one frame through the writer thread, and waits for it while it
    /// makes progress, within the deadline. §FS-replica.9 item 8
    pub fn send(&mut self, kind: Type, payload: &[u8]) -> Result<(), Broken> {
        let mut bytes = Vec::with_capacity(payload.len() + 5);
        frame::write(&mut bytes, kind, payload).map_err(|_| Broken::Transport)?;
        if self.writes.send(bytes).is_err() {
            self.unwritten = true;
            return Err(Broken::Transport);
        }
        loop {
            match self.wrote.recv_timeout(self.clock.left()) {
                Ok(true) => return Ok(()),
                Ok(false) | Err(RecvTimeoutError::Disconnected) => {
                    self.unwritten = true;
                    return Err(Broken::Transport);
                }
                Err(RecvTimeoutError::Timeout) if self.clock.left().is_zero() => {
                    return Err(Broken::Transport)
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Writes a control frame of `v`'s canonical bytes. §FS-canonical-json
    /// What is left of the session before its stall or its deadline: how
    /// long anything the sender runs within it may take. §FS-replica.9 item 8
    pub fn left(&self) -> Duration {
        self.clock.left()
    }

    pub fn send_json(&mut self, kind: Type, v: &Value) -> Result<(), Broken> {
        let bytes = canonical::to_bytes(v).map_err(|_| Broken::Transport)?;
        self.send(kind, &bytes)
    }

    /// The next frame home sent, within the stall and the deadline, past a
    /// late refusal, which is kept. §FS-replica.4 item 4
    pub fn recv(&mut self) -> Result<(Type, Vec<u8>), Broken> {
        loop {
            let (kind, payload) = match self.frames.recv_timeout(self.clock.left()) {
                Ok(f) => f?,
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                    return Err(Broken::Transport)
                }
            };
            if let Some(payload) = self.late.pass(kind, payload) {
                return Ok((kind, payload));
            }
        }
    }

    /// After `bye`, while a late refusal may still come, the one frame home
    /// may send before it exits, read within the time the child has to
    /// exit; whatever else comes then changes nothing. §FS-replica.4 item 4
    /// §FS-replica.1 item 1
    pub fn linger(&mut self) {
        if !self.late.owed() {
            return;
        }
        let wait = scaled(GRACE).min(self.clock.left());
        if let Ok(Ok((kind, payload))) = self.frames.recv_timeout(wait) {
            let _ = self.late.pass(kind, payload);
        }
    }

    /// After a write that failed, what home sent before it closed, read to
    /// its end within the stall and the deadline: the payload of its first
    /// `refused` frame. Home refuses a session before it reads a frame, then
    /// exits, so its answer may be there before the sender's first write
    /// fails. `None` after any other failure. §FS-replica.9 item 8
    pub fn refusal(&mut self) -> Option<Vec<u8>> {
        if !self.unwritten {
            return None;
        }
        loop {
            match self.recv() {
                Ok((Type::Refused, payload)) => return Some(payload),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    }

    /// Ends the session: closes the child's input, gives it the grace to
    /// exit, then kills it. §FS-replica.1 item 1
    pub fn close(self) {
        self.clock.done.store(true, Ordering::Relaxed);
        drop(self.writes);
        let Some(child) = self.child else { return };
        let until = Instant::now() + scaled(GRACE);
        let mut c = child.lock().unwrap_or_else(|e| e.into_inner());
        while Instant::now() < until {
            if !matches!(c.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// Reads one frame home may send: its type is judged before its length,
/// and its length against the cap before any payload byte. Home sends
/// only control frames. §FS-replica.4 items 1 and 5
fn read_frame(r: &mut impl Read) -> Frame {
    let h = frame::read_header(r).map_err(|e| match e {
        frame::Error::UnknownType => Broken::Violation,
        _ => Broken::Transport,
    })?;
    if !matches!(
        h.kind,
        Type::State | Type::Need | Type::Receipt | Type::Refused
    ) {
        return Err(Broken::Violation);
    }
    h.check(CAP).map_err(|_| Broken::Violation)?;
    let payload = frame::read_payload(r, &h).map_err(|_| Broken::Transport)?;
    Ok((h.kind, payload))
}

/// The writer thread: each frame in pieces, each one progress, then its
/// word to the main thread. A write that fails ends the thread.
fn write_frames(
    mut out: Box<dyn Write + Send>,
    queued: &Receiver<Vec<u8>>,
    done: &SyncSender<bool>,
    clock: &Clock,
) {
    for bytes in queued {
        let mut ok = true;
        for piece in bytes.chunks(PIECE) {
            ok = out.write_all(piece).is_ok();
            if !ok {
                break;
            }
            clock.tick();
        }
        ok = ok && out.flush().is_ok();
        if done.send(ok).is_err() || !ok {
            return;
        }
    }
}

/// The watchdog: a child that moves no byte before the stall or the
/// deadline is killed, so its pipes close; the main thread has already
/// ended the session on its own wait. §FS-replica.9 item 8
fn watch(clock: &Clock, child: &Mutex<Child>) {
    let step = scaled(Duration::from_millis(500)).max(Duration::from_millis(5));
    while !clock.done.load(Ordering::Relaxed) {
        std::thread::sleep(step);
        if clock.left().is_zero() {
            let _ = child.lock().unwrap_or_else(|e| e.into_inner()).kill();
            return;
        }
    }
}
