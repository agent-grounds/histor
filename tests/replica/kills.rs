//! External kills at random points: a send of several units over the pipe
//! pair, the sender, its receive or both killed with SIGKILL after a delay
//! drawn from a seeded generator, then the checks a crash owes and the
//! retry. The seed and the count come from the manifest, or `--seed` and
//! `--kills`, so a failing draw can be run again. §FS-acceptance.7 item 3
#![warn(dead_code, unused_imports)]

use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::after::{after_crash, home_head, retried};
use crate::pool::Job;
use crate::procs::{children, exit_within, gone_within, kill};
use crate::replica_pair::Pair;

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
    println!("kills: an unkilled send takes {} ms", span.as_millis());
    span
}

/// `count` kills drawn from `seed`, each within `span` of its send's start.
pub fn jobs(count: u64, seed: u64, span: Duration) -> Vec<Job> {
    let mut rng = Rng::new(seed);
    let span_ms = (span.as_millis() as u64).max(1) * 6 / 5;
    (0..count)
        .map(|i| {
            let delay = Duration::from_millis(rng.below(span_ms));
            let target = [Target::Sender, Target::Receiver, Target::Both][rng.below(3) as usize];
            let mut own = Rng::new(rng.next());
            let name = format!("{i}: {target:?} after {} ms", delay.as_millis());
            let job: Box<dyn FnOnce() + Send> =
                Box::new(move || killed(i, delay, target, &mut own));
            (name, job)
        })
        .collect()
}

fn killed(i: u64, delay: Duration, target: Target, rng: &mut Rng) {
    let what = format!("kill {i}");
    let p = workload(&format!("kill-{i}"), rng);
    let before = home_head(&p);
    let mut cmd = p.command(&[]);
    let mut run = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    sleep(delay);
    let receivers = children(run.id());
    if matches!(target, Target::Receiver | Target::Both) {
        receivers.iter().for_each(|r| kill(*r));
    }
    if matches!(target, Target::Sender | Target::Both) {
        kill(run.id());
    }
    let limit = Duration::from_secs(120);
    assert!(exit_within(&mut run, limit).is_some(), "{what}: the send");
    for r in receivers {
        assert!(
            gone_within(r, limit),
            "{what}: the receive outlived its sender"
        );
    }
    after_crash(&p, before.as_deref(), &what);
    retried(&p, &[], &what);
}
