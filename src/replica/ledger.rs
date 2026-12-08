//! The home's ledger, `histor.replica.ledger.v1`: canonical lines of at most
//! 4 KiB, appended `O_APPEND` to one file per epoch vault per UTC month and
//! a sessions file per tree and month. Lines hold typed ids, heads, counts
//! and codes only, never a peer's text or an unenrolled scope. It is written
//! after `HEAD` and at a scope's end, so `HEAD` never depends on it, and a
//! line that cannot be written changes nothing else. Each file is capped
//! below the site's file-size limit, however many sessions a peer opens: a
//! line that would pass the cap goes on in the month's next file, so none is
//! dropped for its size. It is an untrusted report; the day's budget is read
//! back from it. §FS-replica.7

use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{json, Map, Value};

use super::hello::Sticky;
use super::layout;
use super::limits::Sent;
use super::proto::{Code, Detail, Head};
use super::state_frame::Verdict;
use crate::model::ids::{RecordId, ScopeId};
use crate::model::trees::parse_decimal;
use crate::store::canonical;
use crate::store::safe::{self, Rule};
use crate::store::vault::Modes;

pub const SCHEMA: &str = "histor.replica.ledger.v1";

/// The longest line, its LF included. §FS-replica.7 item 1
pub const LINE_CAP: usize = 4096;

/// A file's cap is the larger of this and `max_object_bytes`, at most
/// [`MAX_CAP`]: below the site's limit of `max_object_bytes` plus 1 MiB.
/// §FS-replica.7 item 1
pub const MIN_CAP: u64 = 1 << 20;
pub const MAX_CAP: u64 = 64 << 20;

/// One line's event and its fields. §FS-replica.7 item 2
#[derive(Clone, Debug)]
pub enum Event<'a> {
    /// An offered enrolled scope: its state frame, and the hello's origin
    /// and sticky.
    Offered {
        verdict: Verdict,
        code: Option<Code>,
        head: Option<&'a Head>,
        origin: Option<&'a Head>,
        sticky: Option<&'a Sticky>,
    },
    /// An admitted unit.
    Unit {
        head: &'a Head,
        records: u64,
        objects: u64,
        bytes: u64,
        record_bytes: u64,
        half: bool,
    },
    /// A repair batch that replaced `objects` objects.
    Repaired { objects: u64 },
    /// An `erase-confirm` of `intent` that deleted every target.
    EraseConfirmed { intent: &'a RecordId },
    /// A refusal: of a scope, with the first `seq` of the unit it cut, in
    /// the epoch's file; of the session, `seq` none, in the sessions file.
    Refused {
        code: Code,
        detail: Option<&'a Detail>,
        seq: Option<Option<u64>>,
    },
    /// How many offered scopes home has not enrolled, named by none.
    Unenrolled { count: u64 },
}

fn dec(n: u64) -> Value {
    Value::from(canonical::decimal(n))
}

/// The line of `e` at `at`, canonical; `None` past the cap, which no
/// event's typed fields reach. §FS-replica.7 items 1-2
pub fn line(at: SystemTime, e: &Event<'_>) -> Option<Vec<u8>> {
    let (event, fields) = match e {
        Event::Offered {
            verdict,
            code,
            head,
            origin,
            sticky,
        } => (
            "offered",
            json!({
                "verdict": verdict.as_str(),
                "code": code.map(Code::to_value),
                "head": head.map(Head::to_value),
                "origin": origin.map(Head::to_value),
                "sticky": sticky.map(|s| s.code.to_value()),
                "fault": sticky.and_then(|s| s.fault.as_ref()).map(|f| f.hex().to_string()),
            }),
        ),
        Event::Unit {
            head,
            records,
            objects,
            bytes,
            record_bytes,
            half,
        } => (
            "unit",
            json!({
                "head": head.to_value(), "records": dec(*records), "objects": dec(*objects),
                "bytes": dec(*bytes), "record_bytes": dec(*record_bytes), "half": half,
            }),
        ),
        Event::Repaired { objects } => ("repaired", json!({"objects": dec(*objects)})),
        Event::EraseConfirmed { intent } => {
            ("erase_confirmed", json!({"intent": intent.to_string()}))
        }
        Event::Refused { code, detail, seq } => {
            let mut m = json!({"code": code.to_value(), "detail": detail.map(Detail::to_value)});
            if let Some(seq) = seq {
                m["seq"] = seq.map_or(Value::Null, dec);
            }
            ("refused", m)
        }
        Event::Unenrolled { count } => ("unenrolled", json!({"count": dec(*count)})),
    };
    let mut m: Map<String, Value> = fields.as_object().cloned().unwrap_or_default();
    m.insert("schema".into(), Value::from(SCHEMA));
    m.insert("at".into(), Value::from(canonical::utc_time(at)));
    m.insert("event".into(), Value::from(event));
    let bytes = canonical::to_bytes(&Value::Object(m)).ok()?;
    (bytes.len() <= LINE_CAP).then_some(bytes)
}

/// The UTC month `YYYY-MM` of `at`.
fn month(at: SystemTime) -> String {
    canonical::utc_time(at)[..7].to_string()
}

/// Appends one line, creating the file `O_NOFOLLOW|O_NONBLOCK` with the
/// replica's file mode, so a FIFO planted at its name never blocks; written
/// only to a regular file, and after a LF when a line a full device cut
/// short left the file without one. `false`, writing nothing, when the line
/// would take the file past `cap`. §FS-replica.7 item 1 §FS-replica.3 item 5
pub(super) fn append(path: &Path, line: &[u8], cap: u64) -> io::Result<bool> {
    let f = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .mode(Modes::REPLICA.file)
        .open(path)?;
    let m = f.metadata()?;
    if !m.is_file() {
        return Err(io::Error::other("a ledger is a regular file"));
    }
    let out = after_lf(&f, m.len(), line)?;
    if m.len().saturating_add(out.len() as u64) > cap {
        return Ok(false);
    }
    (&f).write_all(&out).map(|()| true)
}

/// `lines` as they go on the end of `f`, `len` bytes long: after a LF when
/// a line a full device or a kill cut short left the file without one, so
/// it never joins the first of them. §FS-replica.7 item 1 §FS-replica.9 item 6
pub(super) fn after_lf(f: &fs::File, len: u64, lines: &[u8]) -> io::Result<Vec<u8>> {
    let mut last = *b"\n";
    if len > 0 {
        f.read_exact_at(&mut last, len - 1)?;
    }
    let mut out = Vec::with_capacity(lines.len() + 1);
    if last[0] != b'\n' {
        out.push(b'\n');
    }
    out.extend_from_slice(lines);
    Ok(out)
}

/// The `k`-th file, from 1, of the month's ledger file `path`: the first is
/// `path` itself, the k-th has `.<k>` before `.jsonl`. §FS-replica.7 item 1
pub fn part(path: &Path, k: u32) -> PathBuf {
    match k {
        1 => path.to_path_buf(),
        _ => path.with_extension(format!("{k}.jsonl")),
    }
}

/// Whether the tree entry `name` is one of the files of an epoch's ledger
/// for `month`, its first or its k-th, k from 2. §FS-replica.7 items 1 and 3
fn epoch_file(name: &str, month: &str) -> bool {
    let Some((epoch, rest)) = name.split_once(format!(".ledger.{month}").as_str()) else {
        return false;
    };
    let k = rest
        .strip_suffix(".jsonl")
        .map(|k| match k.strip_prefix('.') {
            Some(k) => parse_decimal(k).is_some_and(|k| k >= 2),
            None => k.is_empty(),
        });
    k == Some(true) && layout::parse_epoch_name(epoch).is_some()
}

/// A tree's ledger, written at the clock the run reads, each file within
/// its cap.
#[derive(Clone, Debug)]
pub struct Ledger {
    pub tree: PathBuf,
    pub cap: u64,
}

impl Ledger {
    /// The ledger of `tree` for an entry of `max_object_bytes`.
    /// §FS-replica.7 item 1
    pub fn new(tree: &Path, max_object_bytes: u64) -> Ledger {
        Ledger {
            tree: tree.to_path_buf(),
            cap: max_object_bytes.clamp(MIN_CAP, MAX_CAP),
        }
    }

    /// Writes the line of `e` to the first of the month's files of `path`
    /// it fits in; a line that cannot be written leaves the rest as it was.
    pub(super) fn write(&self, path: PathBuf, at: SystemTime, e: &Event<'_>) {
        let Some(line) = line(at, e) else {
            return;
        };
        for k in 1u32.. {
            if !matches!(append(&part(&path, k), &line, self.cap), Ok(false)) {
                return;
            }
        }
    }

    /// A line of one epoch's file. §FS-replica.7 item 1
    pub fn epoch(&self, scope: &ScopeId, epoch: u64, e: &Event<'_>) {
        let at = crate::failpoint::now();
        let path = layout::ledger(&self.tree, scope, epoch, &month(at));
        self.write(path, at, e);
    }

    /// A line of the tree's sessions file. §FS-replica.7 item 1
    pub fn sessions(&self, e: &Event<'_>) {
        let at = crate::failpoint::now();
        self.write(layout::sessions_ledger(&self.tree, &month(at)), at, e);
    }

    /// What the `unit` lines of the day of `at` spent, over every file of
    /// every epoch's ledger of the tree for its month, each read to at most
    /// [`MAX_CAP`], whatever the cap is now; any other line, or one that
    /// does not parse, adds nothing. §FS-replica.7 item 3
    pub fn day(&self, at: SystemTime) -> Sent {
        let (month, today) = (month(at), canonical::utc_time(at)[..10].to_string());
        let mut spent = Sent::default();
        for entry in fs::read_dir(&self.tree).into_iter().flatten().flatten() {
            if !epoch_file(&entry.file_name().to_string_lossy(), &month) {
                continue;
            }
            let Ok((file, _)) = safe::open(&entry.path(), Rule::default()) else {
                continue;
            };
            let (mut r, mut buf) = (BufReader::new(file.take(MAX_CAP)), Vec::new());
            while next_line(&mut r, &mut buf) {
                let Ok(v) = canonical::parse(&buf) else {
                    continue;
                };
                let on = |k: &str| v.get(k).and_then(Value::as_str);
                if on("event") != Some("unit") || !on("at").is_some_and(|a| a.starts_with(&today)) {
                    continue;
                }
                let n = |k: &str| on(k).and_then(parse_decimal).unwrap_or(0);
                spent.bytes = spent.bytes.saturating_add(n("bytes"));
                spent.records = spent.records.saturating_add(n("records"));
            }
        }
        spent
    }
}

/// A repair batch's `repaired` line, owed once it has replaced an object:
/// written at the batch's end, or by the cut that ends the batch first.
/// §FS-replica.8 item 3 §FS-replica.13 item 1
#[derive(Clone, Debug)]
pub struct Owed {
    pub ledger: Ledger,
    pub scope: ScopeId,
    pub epoch: u64,
    pub objects: u64,
}

impl Owed {
    pub fn write(&self) {
        let e = Event::Repaired {
            objects: self.objects,
        };
        self.ledger.epoch(&self.scope, self.epoch, &e);
    }
}

/// Reads one line of at most [`LINE_CAP`] bytes into `buf`; a longer one is
/// read to its end and left empty. `false` at the end of the file.
pub(super) fn next_line(r: &mut impl BufRead, buf: &mut Vec<u8>) -> bool {
    buf.clear();
    let mut over = false;
    loop {
        let start = buf.len();
        match r.by_ref().take(LINE_CAP as u64).read_until(b'\n', buf) {
            Ok(0) if start == 0 && !over => return false,
            Ok(0) => return true,
            Ok(_) if buf.ends_with(b"\n") => {
                if over {
                    buf.clear();
                }
                return true;
            }
            Ok(_) => {
                over = true;
                buf.clear();
            }
            Err(_) => return false,
        }
    }
}
