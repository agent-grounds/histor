//! Named failpoints between the steps of an admission, a send and an
//! erasure, compiled only into a test build with the `failpoints` feature.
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
//! - `timers=N`, N at least 1, divides every timer [`scaled`] returns by N.
//!
//! Each point compiles the marker `histor-failpoint:NAME`, which the release
//! check looks for. Points are named `admit.*` and `epoch.*` after the
//! sequence they stop.

use std::time::Duration;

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

#[cfg(feature = "failpoints")]
pub use armed::{hit, hit_io};

#[cfg(feature = "failpoints")]
mod armed {
    use std::io;
    use std::sync::OnceLock;

    /// What a directive does at its point.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Action {
        Abort,
        Fail(i32),
    }

    /// The parsed `HISTOR_FAILPOINT`.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) struct Directives {
        pub points: Vec<(String, Action)>,
        pub timers: u32,
    }

    /// Every point the code declares: a directive naming another panics.
    pub(super) const POINTS: [&str; 8] = [
        "admit.after_lock",
        "admit.after_restage",
        "admit.after_object_publish",
        "admit.after_records_publish",
        "admit.after_head_rename",
        "admit.after_head",
        "epoch.after_vault_create",
        "epoch.after_genesis_record",
    ];

    /// Parses the directives; a malformed one, or one naming no declared
    /// point, panics, so a proof that names a point wrongly fails instead of
    /// passing without it.
    pub(super) fn parse(text: &str) -> Directives {
        let mut out = Directives {
            points: Vec::new(),
            timers: 1,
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
                Some((name, "enospc")) => (name, Action::Fail(libc::ENOSPC)),
                Some((name, "edquot")) => (name, Action::Fail(libc::EDQUOT)),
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

    /// Reaches a point: aborts when the directives name it bare.
    pub fn hit(marker: &'static str) {
        if action(marker) == Some(Action::Abort) {
            std::process::abort();
        }
    }

    /// Reaches an I/O point: aborts when named bare, fails with the
    /// injected error when named with one.
    pub fn hit_io(marker: &'static str) -> io::Result<()> {
        match action(marker) {
            Some(Action::Abort) => std::process::abort(),
            Some(Action::Fail(errno)) => Err(io::Error::from_raw_os_error(errno)),
            None => Ok(()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn directives_name_points_injections_and_a_timer_scale() {
            let d = parse(
                "admit.after_lock, admit.after_restage=edquot,timers=100,admit.after_head=enospc",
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
                ]
            );
            assert_eq!(d.timers, 100);
            assert_eq!(
                parse(""),
                Directives {
                    points: vec![],
                    timers: 1
                }
            );
            assert!(std::panic::catch_unwind(|| parse("admit.after_head=later")).is_err());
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
    }
}
