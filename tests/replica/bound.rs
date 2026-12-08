//! The admission bound, measured at limits the test chooses: a home and a
//! sender enrolled and configured at `max_record_bytes` R and
//! `max_object_bytes` O, then a unit whose one record nears R, a capture of
//! a rhei root naming many files, and a unit whose object nears O, a
//! revision of incompressible bytes. Each unit is sent on its own, and the
//! receive is paused once its unit's `HEAD` is written: the wall time from
//! the send's start to there, and the peak resident memory of both sides
//! there, are what the run reports. Histor holds no site datum; the site
//! runs this again inside the home's own limits to fix the bound it
//! enrolls. §FS-acceptance.7 items 4 and 6 §FS-replica.2 item 6
#![warn(dead_code, unused_imports)]

use std::fs::{self, File};
use std::io;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::after::{audited, scratch};
use crate::common::{object_path, record_path};
use crate::kills::Rng;
use crate::procs::{children, exit_within, peak_kib, reached};
use crate::replica_pair::{level, Pair};

/// What one capture's object id costs its record: `"object:<64hex>",`.
const PER_FILE: u64 = 74;

/// The bound's name in a report's `failed`.
pub fn name(r: u64, o: u64) -> String {
    format!("max_record_bytes {r}, max_object_bytes {o}")
}

/// Measures both units at R and O, and returns the report's `bound`.
pub fn measure(r: u64, o: u64, seed: u64) -> Value {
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
        "record": {"files": files, "record_bytes": record_bytes, "measured": record},
        "object": {"object_bytes": object_bytes, "measured": object},
    })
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
    let limit = Duration::from_secs(1800);
    if let Err(why) = reached(&flag, &mut run, limit) {
        let out = run.stdout.take().map(io::read_to_string);
        panic!("the {what} unit never reached its HEAD: {why}: {out:?}");
    }
    let wall = start.elapsed();
    let receive = children(run.id()).first().and_then(|r| peak_kib(*r));
    let send = peak_kib(run.id());
    fs::remove_file(&flag).unwrap();
    let status = exit_within(&mut run, limit).expect("the send ends");
    let out = io::read_to_string(run.stdout.take().unwrap()).unwrap();
    let result: Value = serde_json::from_str(&out).unwrap();
    let sent = (status.code(), &result["status"], &result["units"]);
    assert_eq!(
        sent,
        (Some(0), &json!("sent"), &json!(1)),
        "one unit: {result}"
    );
    eprintln!(
        "bound {what}: wall {} ms, receive peak {} KiB, send peak {} KiB",
        wall.as_millis(),
        receive.map_or("?".into(), |k| k.to_string()),
        send.map_or("?".into(), |k| k.to_string()),
    );
    json!({"wall_ms": wall.as_millis() as u64, "receive_peak_kib": receive, "send_peak_kib": send})
}

/// The plaintext length of an object file, decoded a piece at a time.
fn plaintext(file: &std::path::Path) -> io::Result<u64> {
    let mut d = zstd::stream::read::Decoder::new(File::open(file)?)?;
    io::copy(&mut d, &mut io::sink())
}
