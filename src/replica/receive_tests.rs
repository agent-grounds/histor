//! The receiver's handshake on in-memory streams: start-up, the session
//! lock, the reclaim, the hello's sequence and each scope's state frame.
//! §FS-replica.1 item 2 §FS-replica.4 §FS-replica.13 item 1

use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::enroll::{Enrollment, Limits, Receiver, Row};
use super::frame::{self, Type};
use super::guard::Process;
use super::hello::{Hello, KindName, Offered};
use super::layout;
use super::proto::{abort, empty, Code, Head, Refused};
use super::receive::{self, Ended, Summary};
use super::state_frame::{State, Verdict};
use crate::model::ids::{hex, ScopeId};
use crate::store::canonical;
use crate::store::records::Kind;
use crate::store::testing::TempDir;

pub(super) fn id(c: char) -> ScopeId {
    ScopeId::from_hex(&c.to_string().repeat(32)).unwrap()
}

/// `/bin/true` or `/bin/false` pinned: a verifier that accepts or rejects
/// anything, with no script written for a test to race its exec against.
pub(super) fn pin(program: &str) -> String {
    format!(
        "{program}@sha256:{}",
        hex(&Sha256::digest(fs::read(program).unwrap()))
    )
}

pub(super) fn row(c: char) -> Row {
    Row {
        id: id(c),
        policies: Default::default(),
        epoch: 1,
        frozen: Default::default(),
        control_verifier: pin("/bin/true"),
    }
}

pub(super) fn entry(dir: &Path, rows: Vec<Row>) -> Receiver {
    for d in ["tree", "incoming", "control/epochs"] {
        fs::create_dir_all(dir.join(d)).unwrap();
    }
    fs::write(dir.join("session.lock"), b"").unwrap();
    Receiver {
        user: "replica-test".into(),
        uid: Process::current().uid().unwrap(),
        organization: "demo".into(),
        tree: dir.join("tree"),
        incoming: dir.join("incoming"),
        control: dir.join("control"),
        session_lock: dir.join("session.lock"),
        retired: false,
        limits: Limits {
            max_object_bytes: 1 << 20,
            max_record_bytes: 4096,
            session_bytes: 1 << 24,
            day_bytes: 1 << 26,
            day_records: 1000,
        },
        allow_same_device: true,
        scopes: rows,
    }
}

pub(super) fn offered(scope: ScopeId, offer: Option<Head>, kinds: &[Kind]) -> Offered {
    Offered {
        scope,
        epoch: 1,
        origin: offer.clone(),
        offer,
        sticky: None,
        kinds: kinds.iter().map(|k| KindName::of(*k)).collect(),
    }
}

pub(super) fn hello(scopes: Vec<Offered>) -> Value {
    Hello {
        histor: "0.1.0".into(),
        max_record_bytes: 1 << 20,
        scopes,
        acked: vec![],
    }
    .to_value()
}

pub(super) fn wire(frames: &[(Type, Value)]) -> Vec<u8> {
    let mut w = Vec::new();
    for (t, v) in frames {
        frame::write_json(&mut w, *t, v).unwrap();
    }
    w
}

/// Home's frames, decoded: each state frame and a closing refusal.
fn frames(out: &[u8]) -> (Vec<State>, Option<Refused>) {
    let (mut r, mut states, mut refused) = (out, Vec::new(), None);
    while let Ok(h) = frame::read_header(&mut r) {
        let v = canonical::parse(&frame::read_payload(&mut r, &h).unwrap()).unwrap();
        match h.kind {
            Type::State => states.push(State::from_value(&v).unwrap()),
            Type::Refused => refused = Some(Refused::from_value(&v).unwrap()),
            other => panic!("home sent {other:?}"),
        }
    }
    (states, refused)
}

/// Starts and serves one session over `input`, as `receive` does. A flock
/// belongs to the open file, and a child another test thread is forking
/// holds a copy of it until it execs, so a lock this process released can
/// read as held for that instant: `lock_failed` is retried for 2 s.
pub(super) fn serve(
    e: &Receiver,
    input: &[u8],
) -> (Result<Summary, &'static str>, Vec<State>, Option<Refused>) {
    let en = Enrollment {
        receivers: vec![e.clone()],
    };
    let p = Process::current();
    let start = Instant::now();
    loop {
        let mut out = Vec::new();
        let got = receive::run(&en, &p, &mut &input[..], &mut out);
        if got == Err("lock_failed") && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let (states, refused) = frames(&out);
        return (got, states, refused);
    }
}

/// §FS-replica.4 items 5-6: before any state frame, another protocol is
/// unsupported, and a missing, cut, malformed or other first frame is a
/// violation; each ends the session with one scope-less refusal.
#[test]
fn a_hello_is_first_and_version_one() {
    let t = TempDir::new("receive-hello");
    let e = entry(&t.0, vec![row('a')]);
    let mut two = hello(vec![offered(id('a'), None, &[])]);
    two["protocol"] = json!(2);
    let cut = wire(&[(Type::Hello, hello(vec![]))]);
    for (input, code) in [
        (wire(&[(Type::Hello, two)]), "protocol_unsupported"),
        (Vec::new(), "protocol_violation"),
        (cut[..cut.len() - 1].to_vec(), "protocol_violation"),
        (
            wire(&[(Type::Hello, json!({"schema": "histor.replica.v1"}))]),
            "protocol_violation",
        ),
        (wire(&[(Type::Bye, empty())]), "protocol_violation"),
    ] {
        let (got, states, refused) = serve(&e, &input);
        assert_eq!(got, Err(code));
        assert!(states.is_empty(), "{code}: no state frame");
        assert_eq!(refused, Some(Refused::session(code)));
    }
}

/// §FS-replica.4 items 3-4: an unenrolled scope is refused and counted,
/// an unknown or unadmitted kind is refused before the control is read,
/// and a missing or self-owned control in a default build is invalid;
/// each scope then ends with `next`, an `abort` naming it discarding
/// nothing, and `bye` ends the session.
#[test]
fn each_offered_scope_gets_its_refusal_in_the_hellos_order() {
    let t = TempDir::new("receive-scopes");
    let e = entry(&t.0, vec![row('a'), row('b')]);
    let h = hello(vec![
        offered(id('c'), None, &[]),
        offered(id('a'), None, &[Kind::Capture, Kind::Observe]),
        offered(id('b'), None, &[]),
    ]);
    let input = wire(&[
        (Type::Hello, h),
        (Type::Next, empty()),
        (Type::Abort, abort(&id('a'))),
        (Type::Next, empty()),
        (Type::Next, empty()),
        (Type::Bye, empty()),
    ]);
    let (got, states, refused) = serve(&e, &input);
    assert_eq!(
        got,
        Ok(Summary {
            ended: Ended::Bye,
            unenrolled: 1
        })
    );
    assert_eq!(refused, None);
    let codes: Vec<_> = states
        .iter()
        .map(|s| (s.scope.clone(), s.epoch, s.code))
        .collect();
    assert_eq!(
        codes,
        vec![
            (id('c'), None, Some(Code::of("scope_forbidden"))),
            (id('a'), Some(1), Some(Code::of("protocol_unsupported"))),
            (id('b'), Some(1), Some(Code::of("epoch_control_invalid"))),
        ]
    );
    assert!(states
        .iter()
        .all(|s| s.verdict == Verdict::Refused && s.head.is_none()));
    assert!(states
        .iter()
        .all(|s| s.max_record_bytes == 4096 && s.max_object_bytes == 1 << 20));
}

/// §FS-replica.4 items 4-5: after the state frames, admission's frames are
/// out of sequence until it is built, judged from the header alone, and so
/// are a foreign `abort`, an early `bye` and a `next` with a payload; end
/// of input, even inside a frame, ends the session as `bye` does.
#[test]
fn after_the_state_frames_only_next_abort_and_bye_are_in_sequence() {
    let t = TempDir::new("receive-sequence");
    let e = entry(&t.0, vec![row('a')]);
    let open = wire(&[(Type::Hello, hello(vec![offered(id('a'), None, &[])]))]);
    let mut huge_data = open.clone();
    huge_data.extend_from_slice(&[0, 0x20, 0, 0, Type::Data.byte()]);
    let mut record = open.clone();
    frame::write(&mut record, Type::Record, b"{}\n").unwrap();
    let then = |frames: &[(Type, Value)]| [open.clone(), wire(frames)].concat();
    for input in [
        huge_data,
        record,
        then(&[(Type::Abort, abort(&id('b')))]),
        then(&[(Type::Bye, empty())]),
        then(&[(Type::Next, json!({"scope": id('a').hex()}))]),
        then(&[(Type::Next, empty()), (Type::Next, empty())]),
    ] {
        let (got, states, refused) = serve(&e, &input);
        assert_eq!(got, Err("protocol_violation"));
        assert_eq!(
            (states.len(), refused),
            (1, Some(Refused::session("protocol_violation")))
        );
    }
    let next = then(&[(Type::Next, empty())]);
    for input in [open.clone(), next.clone(), next[..next.len() - 2].to_vec()] {
        let (got, _, refused) = serve(&e, &input);
        assert_eq!(
            got,
            Ok(Summary {
                ended: Ended::EndOfInput,
                unenrolled: 0
            })
        );
        assert_eq!(refused, None);
    }
}

/// §FS-replica.2 item 5 §FS-replica.13 item 1: a uid no unretired entry
/// names is `scope_forbidden`, and a held or missing session lock
/// `lock_failed`, each before any frame is read.
#[test]
fn a_session_needs_its_entry_and_its_free_lock() {
    let t = TempDir::new("receive-start");
    let e = entry(&t.0, vec![row('a')]);
    let input = wire(&[(Type::Hello, hello(vec![]))]);
    let other = Receiver {
        uid: e.uid.wrapping_add(1),
        ..e.clone()
    };
    let retired = Receiver {
        retired: true,
        ..e.clone()
    };
    for (who, code) in [(other, "scope_forbidden"), (retired, "scope_forbidden")] {
        assert_eq!(serve(&who, &input).0, Err(code));
    }
    let held = File::open(&e.session_lock).unwrap();
    held.try_lock().unwrap();
    assert_eq!(serve(&e, &input).0, Err("lock_failed"));
    drop(held);
    assert!(serve(&e, &input).0.is_ok());
    fs::remove_file(&e.session_lock).unwrap();
    assert_eq!(serve(&e, &input).0, Err("lock_failed"));
    assert!(!e.session_lock.exists(), "receive never creates the lock");
}

/// §FS-replica.3 item 3: a session directory whose flock is free is a dead
/// session's and goes; a held one, and anything not named as a session's
/// directory, stays.
#[test]
fn a_dead_sessions_buffers_are_reclaimed() {
    let t = TempDir::new("receive-reclaim");
    let e = entry(&t.0, vec![]);
    let epoch = layout::incoming(&e.incoming, &id('a'), 1);
    let (dead, live) = (epoch.join("1".repeat(32)), epoch.join("2".repeat(32)));
    let (named, file, stray) = (
        epoch.join("notasession"),
        epoch.join("3".repeat(32)),
        e.incoming.join("stray"),
    );
    for d in [&dead, &live, &named, &stray.join("4".repeat(32))] {
        fs::create_dir_all(d).unwrap();
        fs::write(d.join("buffer"), b"bytes").unwrap();
    }
    fs::write(&file, b"").unwrap();
    let held = File::open(&live).unwrap();
    held.try_lock().unwrap();
    assert!(serve(&e, &wire(&[(Type::Hello, hello(vec![]))])).0.is_ok());
    assert!(!dead.exists());
    assert!(live.join("buffer").exists() && named.exists() && file.exists());
    assert!(stray.join("4".repeat(32)).exists());
}
