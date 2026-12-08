//! The sender's transport: a child program it is given, run with no shell,
//! no `PATH` search and nothing added to its environment, its stderr sent to
//! `/dev/null`, or histor's own stdin and stdout for a forced command. Histor
//! holds no socket, key or SSH knowledge. A reader thread hands home's
//! frames over a bounded channel; the main thread waits with `recv_timeout`,
//! and a watchdog thread with atomics ends a write that makes no progress
//! by killing the child. §FS-replica.1 item 1 §FS-replica.9 item 8
//! §AR-replica.2 item 3

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::frame::{self, Type, CAP};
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
    writing: AtomicBool,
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
    out: Box<dyn Write + Send>,
    frames: Receiver<Frame>,
    clock: Arc<Clock>,
    child: Option<Arc<Mutex<Child>>>,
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

    /// The protocol over histor's own stdin and stdout. §FS-replica.1 item 1
    pub fn stdio() -> Transport {
        Transport::start(Box::new(io::stdout()), io::stdin(), None)
    }

    fn start(
        out: Box<dyn Write + Send>,
        input: impl Read + Send + 'static,
        child: Option<Child>,
    ) -> Transport {
        let clock = Arc::new(Clock {
            start: Instant::now(),
            moved: AtomicU64::new(0),
            writing: AtomicBool::new(false),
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
        let child = child.map(|c| Arc::new(Mutex::new(c)));
        let watched = (clock.clone(), child.clone());
        std::thread::spawn(move || watch(watched.0, watched.1));
        Transport {
            out,
            frames,
            clock,
            child,
        }
    }

    /// Writes one frame, in pieces, each one progress.
    pub fn send(&mut self, kind: Type, payload: &[u8]) -> Result<(), Broken> {
        let mut bytes = Vec::with_capacity(payload.len() + 5);
        frame::write(&mut bytes, kind, payload).map_err(|_| Broken::Transport)?;
        self.clock.writing.store(true, Ordering::Relaxed);
        let mut wrote = Ok(());
        for piece in bytes.chunks(PIECE) {
            wrote = self.out.write_all(piece);
            if wrote.is_err() {
                break;
            }
            self.clock.tick();
        }
        let wrote = wrote.and_then(|_| self.out.flush());
        self.clock.writing.store(false, Ordering::Relaxed);
        wrote.map_err(|_| Broken::Transport)
    }

    /// Writes a control frame of `v`'s canonical bytes. §FS-canonical-json
    pub fn send_json(&mut self, kind: Type, v: &Value) -> Result<(), Broken> {
        let bytes = canonical::to_bytes(v).map_err(|_| Broken::Transport)?;
        self.send(kind, &bytes)
    }

    /// The next frame home sent, within the stall and the deadline.
    pub fn recv(&mut self) -> Result<(Type, Vec<u8>), Broken> {
        match self.frames.recv_timeout(self.clock.left()) {
            Ok(f) => f,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                Err(Broken::Transport)
            }
        }
    }

    /// Ends the session: closes the child's input, gives it the grace to
    /// exit, then kills it. §FS-replica.1 item 1
    pub fn close(self) {
        self.clock.done.store(true, Ordering::Relaxed);
        drop(self.out);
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

/// The watchdog: a write that makes no progress before the stall or the
/// deadline kills the child, so the write fails; a forced command's own
/// stdout has no child, so its process ends with `transport_failed`. A
/// stalled read is the main thread's `recv_timeout`. §FS-replica.9 item 8
fn watch(clock: Arc<Clock>, child: Option<Arc<Mutex<Child>>>) {
    let step = scaled(Duration::from_millis(500)).max(Duration::from_millis(5));
    while !clock.done.load(Ordering::Relaxed) {
        std::thread::sleep(step);
        if !clock.left().is_zero() {
            continue;
        }
        if let Some(c) = &child {
            let _ = c.lock().unwrap_or_else(|e| e.into_inner()).kill();
            return;
        }
        if clock.writing.load(Ordering::Relaxed) {
            // The one `histor.error.v1` a forced command leaves. §FS-cli.5 item 1
            let e = serde_json::json!({
                "schema": "histor.error.v1", "operation": "replica", "exit_code": 1,
                "code": "transport_failed", "detail": "the session stalled", "candidates": [],
            });
            let _ = io::stderr().write_all(&canonical::to_bytes(&e).unwrap_or_default());
            std::process::exit(1);
        }
    }
}
