//! The processes of a pipe pair as the runner sees them from outside: a
//! sender's child, a kill, an exit waited for within a bound, and peak
//! resident memory, all read from `/proc` with no `unsafe`.
#![warn(dead_code, unused_imports)]

use std::fs;
use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// The field after the command name in `/proc/<pid>/stat`: the state and
/// the parent's pid.
fn stat(pid: u32) -> Option<(char, u32)> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = text.rsplit_once(") ")?.1;
    let mut f = rest.split(' ');
    let state = f.next()?.chars().next()?;
    Some((state, f.next()?.parse().ok()?))
}

/// The live children of `pid`.
pub fn children(pid: u32) -> Vec<u32> {
    let all = fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|c| stat(*c).is_some_and(|(s, p)| p == pid && s != 'Z'))
        .collect()
}

/// Whether `pid` still runs: neither gone nor a zombie.
pub fn alive(pid: u32) -> bool {
    stat(pid).is_some_and(|(s, _)| s != 'Z')
}

/// Sends SIGKILL to `pid`.
pub fn kill(pid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status();
}

/// Waits at most `limit` for `pid` to end.
pub fn gone_within(pid: u32, limit: Duration) -> bool {
    let start = Instant::now();
    while alive(pid) {
        if start.elapsed() > limit {
            return false;
        }
        sleep(Duration::from_millis(10));
    }
    true
}

/// Waits at most `limit` for `child` to exit; kills it after.
pub fn exit_within(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Ok(Some(s)) = child.try_wait() {
            return Some(s);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        sleep(Duration::from_millis(10));
    }
}

/// The peak resident memory of `pid` so far, in KiB: `VmHWM`.
pub fn peak_kib(pid: u32) -> Option<u64> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = text.lines().find(|l| l.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// Waits at most `limit` for the file `flag` a paused failpoint creates,
/// while `run` lives: why it never appeared, a run that ended first, at
/// once, or the limit, after which the run is killed.
pub fn reached(flag: &Path, run: &mut Child, limit: Duration) -> Result<(), String> {
    let start = Instant::now();
    loop {
        if flag.exists() {
            return Ok(());
        }
        if let Ok(Some(s)) = run.try_wait() {
            return match flag.exists() {
                true => Ok(()),
                false => Err(format!("the run ended first, {s}")),
            };
        }
        if start.elapsed() > limit {
            let _ = run.kill();
            let _ = run.wait();
            return Err(format!("not within {limit:?}"));
        }
        sleep(Duration::from_millis(5));
    }
}
