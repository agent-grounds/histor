//! The session's stream at its edges: a header over its cap, met in
//! sequence, refused before its payload; nothing read after `bye`; and a
//! channel that fails. §FS-replica.4 items 1 and 5

use std::io::{self, Read, Write};

use serde_json::json;

use super::frame::{Type, CAP};
use super::frame_tests::Stalls;
use super::guard::Process;
use super::proto::{empty, Refused};
use super::receive::{self, Ended, Summary};
use super::receive_tests::{entry, frames, hello, id, offered, row, serve, wire};
use crate::store::testing::TempDir;

/// §FS-replica.4 items 1 and 5: a hello, a `next`, an `abort` or a `bye`
/// whose header, in sequence, is over the 1 MiB cap ends the session as
/// `protocol_violation` from its five bytes: a peer that stalls after them
/// hangs nothing, since no read follows them.
#[test]
fn an_in_sequence_header_over_its_cap_is_refused_before_its_payload() {
    let t = TempDir::new("stream-cap");
    let e = entry(&t.0, vec![row('a')]);
    let open = wire(&[(Type::Hello, hello(vec![offered(id('a'), None, &[])]))]);
    let next = [open.clone(), wire(&[(Type::Next, empty())])].concat();
    for (sent, kind, states) in [
        (vec![], Type::Hello, 0),
        (open.clone(), Type::Next, 1),
        (open.clone(), Type::Abort, 1),
        (next, Type::Bye, 1),
    ] {
        let mut input = sent.clone();
        input.extend_from_slice(&((CAP + 1) as u32).to_be_bytes());
        input.push(kind.byte());
        input.extend_from_slice(&[b'{'; 64]);
        let mut r = Stalls {
            bytes: &input,
            allowed: sent.len() + 5,
        };
        let mut out = Vec::new();
        let got = receive::serve(&e, &Process::current(), &mut r, &mut out);
        assert_eq!(got, Err("protocol_violation"), "{kind:?}");
        let (s, refused) = frames(&out);
        assert_eq!(
            (s.len(), refused),
            (states, Some(Refused::session("protocol_violation"))),
            "{kind:?}"
        );
    }
}

/// §FS-replica.4 item 5: home reads nothing after `bye`, whatever follows
/// it, and a `bye` that carries a field is a violation.
#[test]
fn bye_ends_the_reading_and_carries_nothing() {
    let t = TempDir::new("stream-bye");
    let e = entry(&t.0, vec![row('a')]);
    let open = wire(&[(Type::Hello, hello(vec![offered(id('a'), None, &[])]))]);
    let done = [
        open.clone(),
        wire(&[(Type::Next, empty()), (Type::Bye, empty())]),
    ]
    .concat();
    let mut input = done.clone();
    input.extend_from_slice(&[0, 0, 0, 4, 0x0e, b'j', b'u', b'n', b'k']);
    let mut r = Stalls {
        bytes: &input,
        allowed: done.len(),
    };
    let got = receive::serve(&e, &Process::current(), &mut r, &mut Vec::new());
    assert_eq!(
        got,
        Ok(Summary {
            ended: Ended::Bye,
            unenrolled: 0
        })
    );
    let carrying = [
        open,
        wire(&[(Type::Next, empty()), (Type::Bye, json!({"x": 1}))]),
    ]
    .concat();
    let (got, _, refused) = serve(&e, &carrying);
    assert_eq!(
        (got, refused),
        (
            Err("protocol_violation"),
            Some(Refused::session("protocol_violation"))
        )
    );
}

/// A channel end whose every read or write fails.
struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("broken"))
    }
}

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("broken"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// §FS-replica.14 item 2: a read that fails, or a state frame home cannot
/// write, ends the session `io_failed`, never as a success; the refusal is
/// still sent where the channel takes it.
#[test]
fn a_failed_read_or_write_is_io_failed() {
    let t = TempDir::new("stream-io");
    let e = entry(&t.0, vec![row('a')]);
    let p = Process::current();
    let mut out = Vec::new();
    assert_eq!(
        receive::serve(&e, &p, &mut Broken, &mut out),
        Err("io_failed")
    );
    assert_eq!(frames(&out), (vec![], Some(Refused::session("io_failed"))));
    let open = wire(&[(Type::Hello, hello(vec![offered(id('a'), None, &[])]))]);
    assert_eq!(
        receive::serve(&e, &p, &mut &open[..], &mut Broken),
        Err("io_failed")
    );
}
