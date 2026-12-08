//! Runs named jobs on a few threads, as libtest runs tests: each job is
//! caught where it panics, and its message is kept for the report.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// A named piece of the proof, which passes unless it panics.
pub type Job = (String, Box<dyn FnOnce() + Send>);

/// What one job did.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub name: String,
    pub failure: Option<String>,
    pub secs: f64,
}

thread_local! {
    static PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Keeps each panic's message, with where it was raised, for [`caught`]
/// on the thread that raised it.
pub fn hook() {
    std::panic::set_hook(Box::new(|info| {
        let at = info
            .location()
            .map(|l| format!(" at {l}"))
            .unwrap_or_default();
        let text = match info.payload().downcast_ref::<String>() {
            Some(s) => s.clone(),
            None => (info.payload().downcast_ref::<&str>().copied())
                .unwrap_or("a panic")
                .to_string(),
        };
        PANIC.with(|p| *p.borrow_mut() = Some(format!("{text}{at}")));
    }));
}

/// Runs `f` under [`hook`]: what it returned, or its panic's message.
pub fn caught<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    PANIC.with(|p| p.borrow_mut().take());
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| {
        PANIC
            .with(|p| p.borrow_mut().take())
            .unwrap_or_else(|| "it panicked".into())
    })
}

/// Runs `jobs` on `threads` threads and returns their outcomes in the
/// order given, printing each as it ends.
pub fn run(section: &str, jobs: Vec<Job>, threads: usize) -> Vec<Outcome> {
    let n = jobs.len();
    let queue: Arc<Mutex<VecDeque<(usize, Job)>>> =
        Arc::new(Mutex::new(jobs.into_iter().enumerate().collect()));
    let done: Arc<Mutex<Vec<(usize, Outcome)>>> = Arc::new(Mutex::new(Vec::new()));
    hook();
    let workers: Vec<_> = (0..threads.clamp(1, n.max(1)))
        .map(|_| {
            let (queue, done) = (queue.clone(), done.clone());
            let section = section.to_string();
            std::thread::spawn(move || loop {
                let next = queue.lock().unwrap().pop_front();
                let Some((i, (name, job))) = next else {
                    return;
                };
                let start = Instant::now();
                let o = Outcome {
                    name,
                    failure: caught(job).err(),
                    secs: start.elapsed().as_secs_f64(),
                };
                let verdict = if o.failure.is_some() { "FAILED" } else { "ok" };
                println!("{section} {} ... {verdict} ({:.1} s)", o.name, o.secs);
                done.lock().unwrap().push((i, o));
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let _ = std::panic::take_hook();
    let mut out = std::mem::take(&mut *done.lock().unwrap());
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, o)| o).collect()
}
