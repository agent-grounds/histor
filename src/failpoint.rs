//! Named failpoints between the steps of an admission, a send, an erasure
//! and a restore's publication, compiled only into a test build with the
//! `failpoints` feature.
//! Without it `failpoint!` and `failpoint_io!` compile to nothing, no marker
//! and no variable name is left in the binary, and a check of the release
//! artifact proves it (`scripts/check-release-artifact.sh`).
//! §FS-acceptance.7 item 2 §AR-replica.2 item 5
//!
//! With the feature, the `HISTOR_FAILPOINT` variable, read once per process,
//! holds comma-separated directives:
//!
//! - `NAME` aborts the process when it reaches the point NAME;
//! - `NAME=enospc` or `NAME=edquot` makes the I/O point NAME fail with that
//!   error, as a full device or quota would, where the point is a
//!   `failpoint_io!`; at a `failpoint!` it is ignored;
//! - `NAME=pause` stops the process the first time it reaches NAME: it
//!   creates the file NAME in the directory `HISTOR_FAILPOINT_PAUSE` names,
//!   and goes on once a test has removed it;
//! - `timers=N`, N at least 1, divides every timer [`scaled`] returns by N;
//! - `clock=S` seeds the clock [`now`] reads at S seconds after the epoch.
//!
//! Each point compiles the marker `histor-failpoint:NAME`, which the release
//! check looks for. Points are named `admit.*`, `epoch.*`, `erase_confirm.*`,
//! `keep.*`, `receive.*`, `repair.*`, `restore.*`, `send.*` and `session.*`
//! after the sequence they stop.

use std::time::{Duration, SystemTime};

/// A point that aborts the process when `HISTOR_FAILPOINT` names it;
/// `failpoint!("name" if cond)` is one only where `cond` holds.
#[cfg(feature = "failpoints")]
macro_rules! failpoint {
    ($name:literal) => {
        $crate::failpoint::hit(concat!("histor-failpoint:", $name))
    };
    ($name:literal if $cond:expr) => {
        if $cond {
            failpoint!($name)
        }
    };
}

/// A point that compiles to nothing in a build without the feature but its
/// condition, which is evaluated and dropped.
#[cfg(not(feature = "failpoints"))]
macro_rules! failpoint {
    ($name:literal) => {{}};
    ($name:literal if $cond:expr) => {{
        let _: bool = $cond;
    }};
}

/// An I/O point: `Err` with the injected ENOSPC or EDQUOT when
/// `HISTOR_FAILPOINT` names it so, and an abort when it names it bare;
/// `failpoint_io!("name" if cond)` is one only where `cond` holds.
#[cfg(feature = "failpoints")]
macro_rules! failpoint_io {
    ($name:literal) => {
        $crate::failpoint::hit_io(concat!("histor-failpoint:", $name))
    };
    ($name:literal if $cond:expr) => {
        match $cond {
            true => failpoint_io!($name),
            false => ::std::io::Result::Ok(()),
        }
    };
}

/// An I/O point that is always `Ok` in a build without the feature.
#[cfg(not(feature = "failpoints"))]
macro_rules! failpoint_io {
    ($name:literal) => {
        ::std::io::Result::Ok(())
    };
    ($name:literal if $cond:expr) => {{
        let _: bool = $cond;
        ::std::io::Result::<()>::Ok(())
    }};
}

/// A timer as the run uses it: unchanged, except in a `failpoints` build
/// whose `HISTOR_FAILPOINT` scales timers. A release build has no clock
/// override. §FS-replica.13 item 1
pub fn scaled(d: Duration) -> Duration {
    #[cfg(feature = "failpoints")]
    {
        d / armed::directives().timers
    }
    #[cfg(not(feature = "failpoints"))]
    {
        d
    }
}

/// The time as the run uses it: the system's, except in a `failpoints`
/// build whose `HISTOR_FAILPOINT` seeds the clock, which then runs on from
/// the seed. A release build has no clock override. §FS-replica.13 item 1
pub fn now() -> SystemTime {
    #[cfg(feature = "failpoints")]
    {
        armed::now()
    }
    #[cfg(not(feature = "failpoints"))]
    {
        SystemTime::now()
    }
}

#[cfg(feature = "failpoints")]
pub use armed::{hit, hit_io};

#[cfg(feature = "failpoints")]
mod armed {
    use std::io;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    /// What a directive does at its point.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Action {
        Abort,
        Fail(i32),
        Pause,
    }

    /// The parsed `HISTOR_FAILPOINT`.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) struct Directives {
        pub points: Vec<(String, Action)>,
        pub timers: u32,
        pub clock: Option<u64>,
    }

    /// Every point the code declares: a directive naming another panics.
    pub(super) const POINTS: [&str; 21] = [
        "admit.after_lock",
        "admit.after_restage",
        "admit.after_object_publish",
        "admit.after_records_publish",
        "admit.after_head_rename",
        "admit.after_head",
        "epoch.after_vault_create",
        "epoch.after_genesis_record",
        "epoch.after_head_removed",
        "erase_confirm.after_delete_one",
        "keep.before_stage",
        "receive.after_buffer",
        "repair.after_replace",
        "restore.before_publish",
        "session.before_cleanup",
        "send.before_cut",
        "send.before_epoch_state",
        "send.between_object_and_commit",
        "send.after_commit_before_receipt_read",
        "send.after_receipt_read_before_state",
        "send.mid_state_rename",
    ];

    /// Parses the directives; a malformed one, or one naming no declared
    /// point, panics, so a proof that names a point wrongly fails instead of
    /// passing without it.
    pub(super) fn parse(text: &str) -> Directives {
        let mut out = Directives {
            points: Vec::new(),
            timers: 1,
            clock: None,
        };
        for d in text.split(',').map(str::trim).filter(|d| !d.is_empty()) {
            let (name, action) = match d.split_once('=') {
                None => (d, Action::Abort),
                Some(("timers", n)) => {
                    out.timers = n
                        .parse()
                        .ok()
                        .filter(|n| *n >= 1)
                        .unwrap_or_else(|| panic!("HISTOR_FAILPOINT: bad timers {n:?}"));
                    continue;
                }
                Some(("clock", s)) => {
                    let seed = s.parse().ok();
                    out.clock = Some(seed.unwrap_or_else(|| panic!("HISTOR_FAILPOINT: bad clock")));
                    continue;
                }
                Some((name, "enospc")) => (name, Action::Fail(libc::ENOSPC)),
                Some((name, "edquot")) => (name, Action::Fail(libc::EDQUOT)),
                Some((name, "pause")) => (name, Action::Pause),
                Some(_) => panic!("HISTOR_FAILPOINT: bad directive {d:?}"),
            };
            if !POINTS.contains(&name) {
                panic!("HISTOR_FAILPOINT: no point is named {name:?}");
            }
            out.points.push((name.to_string(), action));
        }
        out
    }

    pub(super) fn directives() -> &'static Directives {
        static D: OnceLock<Directives> = OnceLock::new();
        D.get_or_init(|| parse(&std::env::var("HISTOR_FAILPOINT").unwrap_or_default()))
    }

    fn action(marker: &'static str) -> Option<Action> {
        // Opaque, so an optimized build keeps the whole marker for the
        // release check to find, not only the name folded out of it.
        let marker = std::hint::black_box(marker);
        let name = marker.strip_prefix("histor-failpoint:").unwrap_or(marker);
        directives()
            .points
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, a)| *a)
    }

    /// The clock: the seed, run on by the time since it was first read.
    pub(super) fn now() -> SystemTime {
        static START: OnceLock<Instant> = OnceLock::new();
        let since = START.get_or_init(Instant::now).elapsed();
        match directives().clock {
            Some(seed) => UNIX_EPOCH + Duration::from_secs(seed) + since,
            None => SystemTime::now(),
        }
    }

    /// Stops at a paused point the first time it is reached: creates the
    /// file of its name in `HISTOR_FAILPOINT_PAUSE` and waits until it is
    /// removed. Without the directory, the point aborts.
    fn pause(marker: &'static str) {
        static PAUSED: AtomicBool = AtomicBool::new(false);
        if PAUSED.swap(true, Ordering::SeqCst) {
            return;
        }
        let name = marker.strip_prefix("histor-failpoint:").unwrap_or(marker);
        let Some(dir) = std::env::var_os("HISTOR_FAILPOINT_PAUSE") else {
            std::process::abort();
        };
        let flag = PathBuf::from(dir).join(name);
        if std::fs::write(&flag, b"").is_err() {
            std::process::abort();
        }
        while flag.exists() {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Reaches a point: aborts when the directives name it bare, and stops
    /// when they pause it.
    pub fn hit(marker: &'static str) {
        match action(marker) {
            Some(Action::Abort) => std::process::abort(),
            Some(Action::Pause) => pause(marker),
            _ => {}
        }
    }

    /// Reaches an I/O point: aborts when named bare, fails with the
    /// injected error when named with one, and stops when paused.
    pub fn hit_io(marker: &'static str) -> io::Result<()> {
        match action(marker) {
            Some(Action::Abort) => std::process::abort(),
            Some(Action::Fail(errno)) => Err(io::Error::from_raw_os_error(errno)),
            Some(Action::Pause) => {
                pause(marker);
                Ok(())
            }
            None => Ok(()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn directives_name_points_injections_and_a_timer_scale() {
            let d = parse(
                "admit.after_lock, admit.after_restage=edquot,timers=100,admit.after_head=enospc,\
                 receive.after_buffer=pause,clock=1800000000",
            );
            assert_eq!(
                d.points,
                vec![
                    ("admit.after_lock".to_string(), Action::Abort),
                    (
                        "admit.after_restage".to_string(),
                        Action::Fail(libc::EDQUOT)
                    ),
                    ("admit.after_head".to_string(), Action::Fail(libc::ENOSPC)),
                    ("receive.after_buffer".to_string(), Action::Pause),
                ]
            );
            assert_eq!((d.timers, d.clock), (100, Some(1_800_000_000)));
            assert_eq!(
                parse(""),
                Directives {
                    points: vec![],
                    timers: 1,
                    clock: None,
                }
            );
            assert!(std::panic::catch_unwind(|| parse("admit.after_head=later")).is_err());
            assert!(std::panic::catch_unwind(|| parse("clock=soon")).is_err());
            assert!(std::panic::catch_unwind(|| parse("timers=0")).is_err());
            assert!(std::panic::catch_unwind(|| parse("admit.after_head_renamed")).is_err());
        }

        /// Every point the code reaches is declared, and every declared
        /// point is reached somewhere; this file only defines and tests them.
        #[test]
        fn the_declared_points_are_the_points_in_the_code() {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
            let mut found = std::collections::BTreeSet::new();
            let mut todo = vec![root];
            while let Some(dir) = todo.pop() {
                for e in std::fs::read_dir(&dir).unwrap().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        todo.push(p);
                        continue;
                    }
                    if p.ends_with("failpoint.rs") {
                        continue;
                    }
                    let text = std::fs::read_to_string(&p).unwrap();
                    for call in [
                        concat!("failpoint", "!(\""),
                        concat!("failpoint", "_io!(\""),
                    ] {
                        for rest in text.split(call).skip(1) {
                            found.insert(rest.split('"').next().unwrap().to_string());
                        }
                    }
                }
            }
            let declared = POINTS.iter().map(|p| p.to_string()).collect();
            assert_eq!(found, declared);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without `HISTOR_FAILPOINT` a point passes and a timer is unchanged,
    /// whichever build this is.
    #[test]
    fn an_unnamed_point_passes() {
        if std::env::var_os("HISTOR_FAILPOINT").is_some() {
            return;
        }
        failpoint!("test.unnamed");
        failpoint!("test.unnamed" if true);
        assert!(failpoint_io!("test.unnamed").is_ok());
        assert!(failpoint_io!("test.unnamed" if true).is_ok());
        assert_eq!(scaled(Duration::from_secs(60)), Duration::from_secs(60));
        let skew = now().duration_since(SystemTime::now()).unwrap_or_default();
        assert!(
            skew < Duration::from_secs(1),
            "an unseeded clock is the system's"
        );
    }
}
