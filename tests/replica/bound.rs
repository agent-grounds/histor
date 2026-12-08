//! The admission bound, measured at limits the test chooses: a home and a
//! sender enrolled and configured at `max_record_bytes` R and
//! `max_object_bytes` O, then a unit whose one record nears R, a capture of
//! a rhei root naming many files, and a unit whose object nears O, a
//! revision of incompressible bytes; then, at a home enrolled at R, O and
//! `session_bytes` S, one unit of captures whose records together reach S,
//! which a scripted peer sends, since histor's sender sends minimal units.
//! Each unit is sent on its own, and the receive is paused once its unit's
//! `HEAD` is written: the wall time from the send's start to there, and the
//! peak resident memory of both sides there, are what the run reports. A
//! histor's peak it cannot read fails the bound, which would otherwise
//! report a null the owner enrolls from.
//! Histor holds no site datum; the site runs this again inside the home's
//! own limits to fix the bound it enrolls. §FS-acceptance.7 items 4, 6 and
//! 7 §FS-replica.2 item 6
#![warn(dead_code, unused_imports)]

use std::fs::{self, File};
use std::io;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::after::{audited, scratch};
use crate::common::{canonical, object_path, record_path};
use crate::kills::Rng;
use crate::procs::{children, exit_within, peak_kib, reached};
use crate::replica_chain::{enroll, objects, oid, scope, Chain, Limits, POLICY};
use crate::replica_pair::{level, Pair};
use crate::replica_peer::{offered, Home};
use crate::replica_wire::{armed, bye, receipt, Peer, COMMIT};

/// What one capture's object id costs its record: `"object:<64hex>",`.
const PER_FILE: u64 = 74;

/// How long a unit may take to reach its `HEAD`.
const LIMIT: Duration = Duration::from_secs(1800);

/// The bound's name in a report's `failed`.
pub fn name(r: u64, o: u64, s: u64) -> String {
    format!("max_record_bytes {r}, max_object_bytes {o}, session_bytes {s}")
}

/// Measures the units at R and O, then the one at S, and returns the
/// report's `bound`.
pub fn measure(r: u64, o: u64, s: u64, seed: u64) -> Value {
    let session = 2 * (r + o) + (16 << 20);
    let limits = [
        (
            "max_record_bytes = 65536",
            format!("max_record_bytes = {r}"),
        ),
        (
            "max_object_bytes = 1048576",
            format!("max_object_bytes = {o}"),
        ),
        (
            "session_bytes = 16777216",
            format!("session_bytes = {session}"),
        ),
        (
            "day_bytes = 67108864",
            format!("day_bytes = {}", 4 * session),
        ),
    ];
    let edits: Vec<(&str, &str)> = limits.iter().map(|(a, b)| (*a, b.as_str())).collect();
    let p = Pair::with("bound", &edits);
    assert_eq!(p.send().0, 0, "the first send");

    let files = (r * 9 / 10).saturating_sub(4096) / PER_FILE;
    let root = p.keep_root(files as usize);
    let record_bytes = fs::metadata(record_path(&p.o.vault, &root)).unwrap().len();
    assert!(
        record_bytes <= r,
        "a record of {record_bytes} bytes, over {r}"
    );
    let record = unit(&p, "record");

    let size = (o * 9 / 10).saturating_sub(64 << 10) as usize;
    let capture = p.keep_bytes("noise.bin", &Rng::new(seed).noise(size));
    let named = crate::common::read_record(&p.o.vault, &capture)["objects"].clone();
    let object_bytes = (named.as_array().unwrap().iter())
        .map(|id| plaintext(&object_path(&p.o.vault, id.as_str().unwrap())).unwrap())
        .max()
        .unwrap();
    assert!(
        object_bytes <= o,
        "an object of {object_bytes} bytes, over {o}"
    );
    assert!(
        object_bytes >= size as u64,
        "the noise is one object of {object_bytes} bytes"
    );
    let object = unit(&p, "object");

    level(&p, &p.origin_head(), &[]);
    audited(&p, "the measured bound");
    json!({
        "max_record_bytes": r,
        "max_object_bytes": o,
        "session_bytes": s,
        "record": {"files": files, "record_bytes": record_bytes, "measured": record},
        "object": {"object_bytes": object_bytes, "measured": object},
        "unit": held(r, o, s),
    })
}

/// One unit of captures, each within R and naming the same objects, whose
/// records together reach S with those objects, sent by a scripted peer to
/// a home enrolled at R, O and S: home holds every record of a unit until
/// its commit. Its receive is paused at its `HEAD`. §FS-replica.2 item 6
fn held(r: u64, o: u64, s: u64) -> Value {
    let h = Home::new("bound-unit");
    let a = scope('b');
    let limits = Limits {
        object: o,
        record: r,
        session: s,
        day_bytes: s,
        day_records: s,
    };
    enroll(&h, &[&a], limits);
    let n = (r * 9 / 10).saturating_sub(4096) / PER_FILE;
    let mut bodies: Vec<Vec<u8>> = (0..n).map(|i| format!("{i}\n").into_bytes()).collect();
    bodies.push(POLICY.to_vec());
    let have = objects(&bodies.iter().map(Vec::as_slice).collect::<Vec<_>>());
    let names: Vec<String> = bodies[..n as usize].iter().map(|b| oid(b)).collect();
    let named: Vec<&str> = names.iter().map(String::as_str).collect();
    let room = s.saturating_sub(have.values().map(|b| b.len() as u64).sum());
    let (mut c, mut records, mut record_bytes) = (Chain::new(&a), Vec::new(), 0);
    loop {
        let v = c.draft("capture", Some(&oid(POLICY)), &named, Value::Null);
        let len = canonical(&v).len() as u64;
        if record_bytes + len > room {
            break;
        }
        assert!(len <= r, "a record of {len} bytes, over {r}");
        record_bytes += len;
        records.push(c.push(&v));
    }
    assert!(!records.is_empty(), "session_bytes {s} holds no record");

    let (mut cmd, pause) = armed(&h, "admit.after_head=pause");
    let start = Instant::now();
    let mut p = Peer::start(&mut cmd);
    let state = p.hello(vec![offered(&a, c.offer(), &["capture"])]);
    assert_eq!(state[0]["verdict"], "send", "{state:?}");
    for (i, record) in records.iter().enumerate() {
        if let Err(f) = p.record(record, &have) {
            panic!("record {i} of the session unit: {f:?}");
        }
    }
    p.send(COMMIT, &json!({}));
    let flag = pause.join("admit.after_head");
    if let Err(why) = reached(&flag, &mut p.child, LIMIT) {
        panic!("the session unit never reached its HEAD: {why}");
    }
    let wall = start.elapsed();
    let receive = peak_kib(p.child.id());
    fs::remove_file(&flag).unwrap();
    let answer = p.recv().expect("a receipt");
    assert_eq!(receipt(&answer).0, c.tip.0, "the whole unit is admitted");
    p.next();
    bye(p);
    let receive = read("the session unit's receive", receive);
    eprintln!(
        "bound unit: {} records of {record_bytes} bytes, wall {} ms, receive peak {receive} KiB",
        records.len(),
        wall.as_millis(),
    );
    let measured = json!({"wall_ms": wall.as_millis() as u64, "receive_peak_kib": receive,
                          "send_peak_kib": null});
    json!({"records": records.len(), "record_bytes": record_bytes, "measured": measured})
}

/// Sends the one unit the origin holds past home, the receive paused at
/// its `HEAD`: the wall time to there and each side's peak memory.
fn unit(p: &Pair, what: &str) -> Value {
    let pause = scratch(p, "pause");
    let env = [
        ("HISTOR_FAILPOINT", "admit.after_head=pause"),
        ("HISTOR_FAILPOINT_PAUSE", pause.to_str().unwrap()),
    ];
    let mut cmd = p.command(&env);
    let start = Instant::now();
    let mut run = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let flag = pause.join("admit.after_head");
    if let Err(why) = reached(&flag, &mut run, LIMIT) {
        let out = run.stdout.take().map(io::read_to_string);
        panic!("the {what} unit never reached its HEAD: {why}: {out:?}");
    }
    let wall = start.elapsed();
    let receive = children(run.id()).first().and_then(|r| peak_kib(*r));
    let send = peak_kib(run.id());
    fs::remove_file(&flag).unwrap();
    let status = exit_within(&mut run, LIMIT).expect("the send ends");
    let out = io::read_to_string(run.stdout.take().unwrap()).unwrap();
    let result: Value = serde_json::from_str(&out).unwrap();
    let sent = (status.code(), &result["status"], &result["units"]);
    assert_eq!(
        sent,
        (Some(0), &json!("sent"), &json!(1)),
        "one unit: {result}"
    );
    let receive = read(&format!("the {what} unit's receive"), receive);
    let send = read(&format!("the {what} unit's send"), send);
    eprintln!(
        "bound {what}: wall {} ms, receive peak {receive} KiB, send peak {send} KiB",
        wall.as_millis(),
    );
    json!({"wall_ms": wall.as_millis() as u64, "receive_peak_kib": receive, "send_peak_kib": send})
}

/// The peak of `side`, read while a histor was paused at its unit's
/// `HEAD`: one that could not be read, `/proc` closed or the receive not
/// the send's child, fails the bound, once the unit has ended, rather than
/// report a null. §FS-acceptance.7 item 6
fn read(side: &str, kib: Option<u64>) -> u64 {
    match kib {
        Some(k) if k > 0 => k,
        _ => panic!("the peak memory of {side} cannot be read: {kib:?}"),
    }
}

/// The plaintext length of an object file, decoded a piece at a time.
fn plaintext(file: &std::path::Path) -> io::Result<u64> {
    let mut d = zstd::stream::read::Decoder::new(File::open(file)?)?;
    io::copy(&mut d, &mut io::sink())
}
