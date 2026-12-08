//! External kills at random points: a send of several units over the pipe
//! pair, the sender, its receive or both killed with SIGKILL after a delay
//! drawn from a seeded generator, then the checks a crash owes and the
//! retry. A draw whose kill finds nothing alive to stop, a send already
//! over or a receive not yet started, is drawn again below the time that
//! send took; a receive is stopped with SIGSTOP before its SIGKILL, so one
//! that ends on its own as the signal comes is never counted. The seed and the count come from the manifest, or `--seed`
//! and `--kills`, and the span the delays are drawn within from the
//! calibrating send, or `--span`, so a kill's first draw can be run again.
//! Beside the draws, the one kill a draw meets only in a window of
//! milliseconds, inside the derived files of the last unit, is made
//! directly. §FS-acceptance.7 items 3 and 6
#![warn(dead_code, unused_imports)]

use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::after::{after_crash, home_head, kept, relocked, retried};
use crate::pool::Job;
use crate::procs::{children, exit_within, gone_within, kill, stop_and_kill};
use crate::replica_pair::Pair;

/// How many draws a kill has to stop something alive.
const DRAWS: u64 = 8;

/// A small generator, xorshift64*, so the proof needs no crate.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number below `n`, `n` at least 1.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    /// `len` bytes no compressor shrinks.
    pub fn noise(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len + 8);
        while out.len() < len {
            out.extend_from_slice(&self.next().to_le_bytes());
        }
        out.truncate(len);
        out
    }
}

/// Which side a draw kills.
#[derive(Clone, Copy, Debug)]
enum Target {
    Sender,
    Receiver,
    Both,
}

/// A pair whose home holds the first two records, and an origin with more
/// units waiting: a revision of 4 MiB of noise, a rhei root of 100 files
/// and a small revision, under an object cap of 8 MiB.
fn workload(tag: &str, rng: &mut Rng) -> Pair {
    let p = Pair::with(
        tag,
        &[("max_object_bytes = 1048576", "max_object_bytes = 8388608")],
    );
    assert_eq!(p.send().0, 0, "the first send");
    p.keep_bytes("noise.bin", &rng.noise(4 << 20));
    p.keep_root(100);
    p.keep("c.txt");
    p
}

/// How long an unkilled send of the workload takes, which bounds the
/// delays drawn.
pub fn calibrate(seed: u64) -> Duration {
    let mut rng = Rng::new(seed);
    let p = workload("kill-calibrate", &mut rng);
    let start = Instant::now();
    let (code, r) = p.send();
    assert_eq!(code, 0, "the calibrating send: {r}");
    let span = start.elapsed();
    let ms = span.as_millis();
    println!("kills: an unkilled send takes {ms} ms; --span {ms} draws these delays again");
    span
}

/// The kill inside the derived files, the proof that a kill counts only a
/// live process, then `count` kills drawn from `seed`, each within `span`
/// of its send's start.
pub fn jobs(count: u64, seed: u64, span: Duration) -> Vec<Job> {
    let mut rng = Rng::new(seed);
    let span_ms = (span.as_millis() as u64).max(1) * 6 / 5;
    let name = "the receive killed inside the last unit's derived files".to_string();
    let first: Job = (name, Box::new(move || derived(seed)));
    let name = "a kill counts only a live process it stopped".to_string();
    let counts: Job = (
        name,
        Box::new(crate::procs::stop_and_kill_counts_only_a_live_process),
    );
    let drawn = (0..count).map(|i| {
        let delay = Duration::from_millis(rng.below(span_ms));
        let target = [Target::Sender, Target::Receiver, Target::Both][rng.below(3) as usize];
        let mut own = Rng::new(rng.next());
        let name = format!("{i}: {target:?} after {} ms", delay.as_millis());
        let job: Box<dyn FnOnce() + Send> = Box::new(move || killed(i, delay, target, &mut own));
        (name, job)
    });
    [first, counts].into_iter().chain(drawn).collect()
}

/// The receive killed inside `index::after_append` of the last unit, after
/// `HEAD` and before its staged `index/head` is renamed: the send runs to
/// its end, then `index/head` is withdrawn and its line left staged in the
/// vault's `tmp/`, as that kill leaves them. Home is at the origin's head,
/// so the retry takes no lock and both stay until the next one.
/// §FS-replica.14 item 5 §FS-append.1
fn derived(seed: u64) {
    let what = "the kill inside the derived files";
    let p = workload("kill-derived", &mut Rng::new(seed));
    let before = home_head(&p);
    let (code, r) = p.send();
    assert_eq!(code, 0, "{what}: the send: {r}");
    let v = p.epoch();
    let line = fs::read(v.join("index/head")).unwrap();
    fs::remove_file(v.join("index/head")).unwrap();
    fs::write(v.join("tmp/1-0-0"), line).unwrap();
    after_crash(&p, before.as_deref(), what);
    let left = kept(&p);
    let mut codes = left.clone();
    codes.sort();
    assert_eq!(
        codes,
        ["index_missing", "orphan_staging"],
        "{what}: what stays"
    );
    retried(
        &p,
        &left.iter().map(String::as_str).collect::<Vec<_>>(),
        what,
    );
    relocked(&p, &left, what);
}

fn killed(i: u64, first: Duration, target: Target, rng: &mut Rng) {
    let what = format!("kill {i}");
    let mut delay = first;
    for draw in 0..DRAWS {
        let p = workload(&format!("kill-{i}-{draw}"), rng);
        let before = home_head(&p);
        match stopped(&p, delay, target, &what) {
            Ok(()) => {
                let ms = delay.as_millis();
                println!("{what}: the {target:?} stopped after {ms} ms, draw {draw}");
                after_crash(&p, before.as_deref(), &what);
                let left = kept(&p);
                retried(
                    &p,
                    &left.iter().map(String::as_str).collect::<Vec<_>>(),
                    &what,
                );
                if !left.is_empty() {
                    relocked(&p, &left, &what);
                }
                return;
            }
            Err(took) => delay = Duration::from_millis(rng.below(took.as_millis() as u64)),
        }
    }
    panic!("{what}: in {DRAWS} draws no kill found the {target:?} alive");
}

/// Runs `p`'s send and kills `target` `delay` after its start, then waits
/// until both sides are gone: or, when the kill found nothing of `target`
/// alive and the send ran to its end, how long that send took.
fn stopped(p: &Pair, delay: Duration, target: Target, what: &str) -> Result<(), Duration> {
    let mut cmd = p.command(&[]);
    let start = Instant::now();
    let mut run = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // The send's own time, should it end before the delay.
    let mut took = None;
    while took.is_none() && start.elapsed() < delay {
        match run.try_wait() {
            Ok(Some(_)) => took = Some(start.elapsed()),
            _ => sleep(Duration::from_millis(5).min(delay.saturating_sub(start.elapsed()))),
        }
    }
    let (sender, receiver) = match target {
        Target::Sender => (true, false),
        Target::Receiver => (false, true),
        Target::Both => (true, true),
    };
    let receivers = children(run.id());
    // A receive counts only when the kill stopped it alive. §FS-acceptance.7 item 6
    let mut stopped = false;
    if receiver {
        for r in &receivers {
            stopped |= stop_and_kill(*r);
        }
    }
    if sender && run.try_wait().is_ok_and(|s| s.is_none()) {
        kill(run.id());
    }
    let limit = Duration::from_secs(120);
    let status = exit_within(&mut run, limit);
    assert!(status.is_some(), "{what}: the send");
    for r in &receivers {
        assert!(
            gone_within(*r, limit),
            "{what}: the receive outlived its sender"
        );
    }
    let killed = status.and_then(|s| s.signal()) == Some(9);
    match (sender && killed) || stopped {
        true => Ok(()),
        false => Err(took.unwrap_or_else(|| start.elapsed())),
    }
}
