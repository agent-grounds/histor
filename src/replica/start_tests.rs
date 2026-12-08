//! The receiver's start: its entry, its session lock and the reclaim of dead
//! sessions' buffers, each judged before any frame is read.
//! §FS-replica.2 item 5 §FS-replica.13 item 1 §FS-replica.3 item 3

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

use super::enroll::{Enrollment, Receiver};
use super::frame::Type;
use super::guard::Process;
use super::layout;
use super::proto::Refused;
use super::receive::{self, Ended, Failed, Summary};
use super::receive_tests::{entry, frames, hello, id, row, wire};
use super::state_frame::State;
use crate::store::testing::TempDir;

/// A peer that has sent nothing yet: any read of it fails the test.
struct Silent;

impl Read for Silent {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        panic!("a frame was read before the session started")
    }
}

type Started = (Result<Summary, Failed>, Vec<State>, Option<Refused>);

/// Starts one session as `receive` does, as `p`, its peer sending `input`
/// or nothing at all. A flock belongs to the open file, and a child another
/// test thread is forking holds a copy of it until it execs, so a lock this
/// process released can read as held for that instant: a session that is
/// sent a hello retries `lock_failed` for 2 s.
fn start(e: &Receiver, p: &Process, input: Option<&[u8]>) -> Started {
    let en = Enrollment {
        receivers: vec![e.clone()],
    };
    let begun = Instant::now();
    loop {
        let mut out = Vec::new();
        let got = match input {
            Some(bytes) => receive::run(&en, p, &mut &bytes[..], &mut out),
            None => receive::run(&en, p, &mut Silent, &mut out),
        };
        if got == Err("lock_failed") && input.is_some() && begun.elapsed() < Duration::from_secs(2)
        {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let (states, refused) = frames(&out);
        return (got, states, refused);
    }
}

/// A start refused with `code`: one scope-less refusal, nothing read.
fn refused(got: Started, code: &'static str) {
    assert_eq!(got, (Err(code), vec![], Some(Refused::session(code))));
}

/// §FS-replica.2 item 5: a uid no unretired entry names, and a process
/// whose real and effective uids differ, are `scope_forbidden` before any
/// frame is read.
#[test]
fn a_session_needs_its_entry() {
    let t = TempDir::new("start-entry");
    let e = entry(&t.0, vec![row('a')]);
    let me = Process::current();
    let other = Receiver {
        uid: e.uid.wrapping_add(1),
        ..e.clone()
    };
    let retired = Receiver {
        retired: true,
        ..e.clone()
    };
    for who in [other, retired] {
        refused(start(&who, &me, None), "scope_forbidden");
    }
    let setuid = Process {
        uids: Some((e.uid, e.uid.wrapping_add(1))),
        ..me.clone()
    };
    refused(start(&e, &setuid, None), "scope_forbidden");
}

/// §FS-replica.13 item 1: the session lock must be root's and writable by
/// root alone, and only a `failpoints` build takes the self-owned 0444 lock
/// a test can make; a held or missing one is `lock_failed`, before any frame
/// is read, and receive never creates it.
#[test]
fn a_session_needs_its_free_root_owned_lock() {
    let t = TempDir::new("start-lock");
    let e = entry(&t.0, vec![row('a')]);
    let me = Process::current();
    let input = wire(&[(Type::Hello, hello(vec![]))]);
    fs::set_permissions(&e.session_lock, fs::Permissions::from_mode(0o644)).unwrap();
    refused(start(&e, &me, None), "lock_failed");
    fs::set_permissions(&e.session_lock, fs::Permissions::from_mode(0o444)).unwrap();
    if !cfg!(feature = "failpoints") {
        return refused(start(&e, &me, None), "lock_failed");
    }
    let held = File::open(&e.session_lock).unwrap();
    held.try_lock().unwrap();
    refused(start(&e, &me, None), "lock_failed");
    drop(held);
    assert!(start(&e, &me, Some(&input)).0.is_ok());
    fs::hard_link(&e.session_lock, t.0.join("twin.lock")).unwrap();
    refused(start(&e, &me, None), "lock_failed");
    fs::remove_file(t.0.join("twin.lock")).unwrap();
    fs::remove_file(&e.session_lock).unwrap();
    refused(start(&e, &me, None), "lock_failed");
    assert!(!e.session_lock.exists(), "receive never creates the lock");
}

/// §FS-replica.3 item 3: dead sessions' buffers are reclaimed only once
/// `session_lock` is held, so a refused start leaves them; a started
/// session removes them before it reads its hello.
#[test]
fn a_start_refused_its_lock_reclaims_nothing() {
    let t = TempDir::new("start-reclaim");
    let e = entry(&t.0, vec![]);
    let dead = layout::incoming(&e.incoming, &id('a'), 1).join("1".repeat(32));
    fs::create_dir_all(&dead).unwrap();
    let held = File::open(&e.session_lock).unwrap();
    held.try_lock().unwrap();
    refused(start(&e, &Process::current(), None), "lock_failed");
    assert!(dead.exists());
    drop(held);
    if cfg!(feature = "failpoints") {
        let input = wire(&[(Type::Hello, hello(vec![]))]);
        let (got, ..) = start(&e, &Process::current(), Some(&input));
        assert_eq!(got.map(|s| s.ended), Ok(Ended::EndOfInput));
        assert!(!dead.exists());
    }
}

/// A directory holding one unlocked session's buffer.
fn buffered(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("buffer"), b"bytes").unwrap();
}

/// §FS-replica.3 item 3: a session directory whose flock is free is a dead
/// session's and goes; a held one stays, and so does anything not named as
/// an epoch's or a session's directory, or not a directory at all: a
/// symlink is never followed, whatever it is named.
#[test]
fn a_dead_sessions_buffers_are_reclaimed() {
    let t = TempDir::new("start-dead");
    let e = entry(&t.0, vec![]);
    let epoch = layout::incoming(&e.incoming, &id('a'), 1);
    let (dead, live) = (epoch.join("1".repeat(32)), epoch.join("2".repeat(32)));
    let (named, file, stray) = (
        epoch.join("notasession"),
        epoch.join("3".repeat(32)),
        e.incoming.join("stray"),
    );
    let outside = t.0.join("outside");
    let (via_epoch, via_session) = (outside.join("5".repeat(32)), outside.join("6".repeat(32)));
    for d in [&dead, &live, &named, &stray.join("4".repeat(32))] {
        buffered(d);
    }
    for d in [&via_epoch, &via_session] {
        buffered(d);
    }
    fs::write(&file, b"").unwrap();
    symlink(&outside, layout::incoming(&e.incoming, &id('b'), 1)).unwrap();
    symlink(&via_session, epoch.join("7".repeat(32))).unwrap();
    let held = File::open(&live).unwrap();
    held.try_lock().unwrap();
    receive::reclaim(&e.incoming);
    assert!(!dead.exists());
    assert!(live.join("buffer").exists() && named.exists() && file.exists());
    assert!(stray.join("4".repeat(32)).exists());
    assert!(via_epoch.join("buffer").exists() && via_session.join("buffer").exists());
    assert!(fs::symlink_metadata(epoch.join("7".repeat(32))).is_ok());
}
