//! The ledger's files: appended only to a regular file and never past its
//! cap, a fragment left by a full device closed before the next line, and
//! the day's budget read from the day's `unit` lines alone, failing closed
//! near the cap. §FS-replica.7 items 1-3

use std::fs;
use std::io::Write;
use std::os::unix::fs::FileTypeExt;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::layout;
use super::ledger::{append, line, next_line, Event, Ledger, LINE_CAP, MAX_CAP, MIN_CAP};
use super::limits::Sent;
use super::proto::Head;
use super::receive_tests::id;
use crate::store::testing::TempDir;

/// 2026-12-30T12:00:00Z and the day after.
const DEC_30: u64 = 1_798_632_000;
const DEC_31: u64 = DEC_30 + 86_400;

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

/// A `unit` line at `secs` of `records` records and `bytes` bytes.
fn unit(secs: u64, records: u64, bytes: u64) -> Vec<u8> {
    let head = Head {
        seq: 1,
        head: crate::model::ids::RecordId::from_hex(&"ab".repeat(32)).unwrap(),
    };
    let e = Event::Unit {
        head: &head,
        records,
        objects: 0,
        bytes,
        record_bytes: 10,
        half: false,
    };
    line(at(secs), &e).unwrap()
}

fn epoch_file(tree: &Path, n: u64) -> std::path::PathBuf {
    layout::ledger(tree, &id('a'), n, "2026-12")
}

/// §FS-replica.7 item 3 §FS-replica.6 item 4: the day's budget is what the
/// day's `unit` lines spent over every epoch file of its month: a line of
/// another day, another event, a line over 4 KiB, one that does not parse,
/// the sessions file and a file of no epoch's name add nothing, and a line
/// after an over-long one is still read.
#[test]
fn the_day_is_read_from_its_unit_lines_alone() {
    let t = TempDir::new("ledger-day");
    let mut one = unit(DEC_31, 2, 100);
    one.extend(unit(DEC_30, 50, 5000));
    one.extend(line(at(DEC_31), &Event::Repaired { objects: 9 }).unwrap());
    one.extend(vec![b'x'; 2 * LINE_CAP]);
    one.push(b'\n');
    one.extend(unit(DEC_31, 1, 10));
    one.extend(b"{\"event\":\"unit\",\"records\":\"7\"\n");
    fs::write(epoch_file(&t.0, 1), &one).unwrap();
    fs::write(epoch_file(&t.0, 2), unit(DEC_31, 4, 1000)).unwrap();
    fs::write(layout::sessions_ledger(&t.0, "2026-12"), unit(DEC_31, 8, 8)).unwrap();
    fs::write(t.0.join("notes.ledger.2026-12.jsonl"), unit(DEC_31, 16, 16)).unwrap();
    let ledger = Ledger::new(&t.0, 0);
    let want = Sent {
        bytes: 1110,
        records: 7,
    };
    assert_eq!(ledger.day(at(DEC_31)), want);
    let other = Sent {
        bytes: 5000,
        records: 50,
    };
    assert_eq!(
        ledger.day(at(DEC_30)),
        other,
        "the day before, its own line"
    );
}

/// §FS-replica.7 item 1: a line longer than the cap is read to its end and
/// left empty, and the line after it is read whole.
#[test]
fn an_over_long_line_is_skipped_to_its_end() {
    let mut input = vec![b'y'; 3 * LINE_CAP + 7];
    input.extend(b"\nnext\n");
    let (mut r, mut buf) = (&input[..], Vec::new());
    assert!(next_line(&mut r, &mut buf));
    assert!(buf.is_empty());
    assert!(next_line(&mut r, &mut buf));
    assert_eq!(buf, b"next\n");
    assert!(!next_line(&mut r, &mut buf));
}

/// §FS-replica.7 item 1: a line is appended after a LF when a full device
/// cut the last one short, so neither the fragment nor a later line spoils
/// the line read back.
#[test]
fn a_fragment_left_by_a_full_device_is_closed_first() {
    let t = TempDir::new("ledger-fragment");
    let full = unit(DEC_31, 3, 30);
    fs::write(epoch_file(&t.0, 1), &full[..full.len() / 2]).unwrap();
    let ledger = Ledger::new(&t.0, 0);
    let path = epoch_file(&t.0, 1);
    append(&path, &full, ledger.cap).unwrap();
    let text = fs::read(&path).unwrap();
    assert!(text.ends_with(&full), "{}", String::from_utf8_lossy(&text));
    assert_eq!(text.len(), full.len() / 2 + 1 + full.len());
    let want = Sent {
        bytes: 30,
        records: 3,
    };
    assert_eq!(ledger.day(at(DEC_31)), want);
}

/// §FS-replica.7 items 1 and 3: a file's cap is the larger of 1 MiB and
/// `max_object_bytes`, at most 64 MiB; a line that would pass it is not
/// written, and while a file of the month is within a line of its cap the
/// day reads as spent.
#[test]
fn a_file_at_its_cap_takes_no_line_and_spends_the_day() {
    assert_eq!(Ledger::new(Path::new("/t"), 10).cap, MIN_CAP);
    assert_eq!(Ledger::new(Path::new("/t"), 5 << 20).cap, 5 << 20);
    assert_eq!(Ledger::new(Path::new("/t"), u64::MAX).cap, MAX_CAP);
    let t = TempDir::new("ledger-cap");
    let ledger = Ledger::new(&t.0, 0);
    let path = epoch_file(&t.0, 1);
    let fill = vec![b'\n'; (MIN_CAP - LINE_CAP as u64) as usize];
    fs::write(&path, &fill).unwrap();
    let one = unit(DEC_31, 1, 1);
    append(&path, &one, ledger.cap).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().len(),
        (fill.len() + one.len()) as u64
    );
    let spent = Sent {
        bytes: u64::MAX,
        records: u64::MAX,
    };
    assert_eq!(ledger.day(at(DEC_31)), spent, "within a line of the cap");
    let to_cap = MIN_CAP as usize - fill.len() - one.len() - 1;
    let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
    f.write_all(&vec![b'\n'; to_cap]).unwrap();
    assert!(append(&path, &one, ledger.cap).is_err());
    assert_eq!(
        fs::metadata(&path).unwrap().len(),
        MIN_CAP - 1,
        "no line past the cap"
    );
}

/// §FS-replica.7 item 1: a FIFO planted at a ledger's name neither blocks
/// the write nor takes the line; the line is dropped at once.
#[test]
fn a_fifo_at_a_ledger_name_takes_no_line_and_never_blocks() {
    let t = TempDir::new("ledger-fifo");
    let month = crate::store::canonical::utc_time(crate::failpoint::now())[..7].to_string();
    let path = layout::sessions_ledger(&t.0, &month);
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let (done, wait) = std::sync::mpsc::channel();
    let ledger = Ledger::new(&t.0, 0);
    std::thread::spawn(move || {
        ledger.sessions(&Event::Unenrolled { count: 1 });
        let _ = done.send(());
    });
    assert!(
        wait.recv_timeout(Duration::from_secs(5)).is_ok(),
        "the write blocked"
    );
    assert!(fs::symlink_metadata(&path).unwrap().file_type().is_fifo());
    assert!(
        append(&path, b"{}\n", MIN_CAP).is_err(),
        "no line to a FIFO"
    );
}
