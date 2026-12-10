//! `histor replica status`: the sender's local state, one
//! `histor.replica.status.v1` per scope. It reads the state directory
//! without its lock and writes nothing, reads each origin's `HEAD` and head
//! record through the sender's opener, and starts no transport, so it runs
//! under `--offline` and with no network. It shows ids, times, counts and
//! codes only. §FS-replica.9 item 9

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::time::SystemTime;

use serde_json::{json, Value};

use super::config::{Config, Row};
use super::erasures::erasures;
use super::hold::{self, Observation, Observations};
use super::origin::Origin;
use super::proto::{parse, Head};
use super::resume::Faults;
use super::state::{ScopeState, StateDir};
use crate::store::canonical;

pub const SCHEMA: &str = "histor.replica.status.v1";

/// How much of `log.jsonl` status reads at a time, from its end back, for
/// each scope's last run: the log grows with every run, so status holds a
/// piece of it, never the whole.
const PIECE: u64 = 64 << 10;

/// The longest log line status reads; a longer one is passed over. A
/// result line is a few hundred bytes.
const LINE: usize = 64 << 10;

/// The status of each row. A state file that cannot be read or decoded is
/// `Err`, `io_failed`. `dir` is `None` for a sender that never ran.
pub fn report(
    config: &Config,
    rows: &[&Row],
    dir: Option<&StateDir>,
    now: SystemTime,
) -> Result<Vec<Value>, ()> {
    let (faults, last) = match dir {
        Some(d) => (Faults::read(d)?, last_runs(d, rows)?),
        None => (Faults::default(), BTreeMap::new()),
    };
    let faults_value: Vec<Value> = (faults.0.iter())
        .map(|e| {
            let mut v = e.to_value();
            v["id"] = Value::from(e.id().hex());
            v
        })
        .collect();
    let fault = faults.sticky().map(|(_, f)| f.hex().to_string());
    let mut out = Vec::new();
    for row in rows {
        let (state, obs) = match dir {
            Some(d) => (d.scope(&row.id)?, d.observations(&row.id)?),
            None => (ScopeState::default(), Observations::default()),
        };
        let mut v = scope(config, row, &state, &obs, now);
        v["fault"] = json!(fault);
        v["faults"] = json!(faults_value);
        v["last"] = last.get(row.id.hex()).cloned().unwrap_or(Value::Null);
        out.push(v);
    }
    Ok(out)
}

/// One scope's status, but for what the organization and the log hold.
fn scope(
    config: &Config,
    row: &Row,
    state: &ScopeState,
    obs: &Observations,
    now: SystemTime,
) -> Value {
    let hold = hold::hours(config.hold_hours);
    let head = |h: Option<&Head>| h.map(Head::to_value);
    let receipt = state.receipt.as_ref();
    let origin = origin_head(config, row);
    let eligible = obs.eligible(hold, now, |_| true);
    let past = [eligible.as_ref(), receipt];
    let next = obs.next(hold, now, &past).map(|(o, at)| {
        json!({"seq": canonical::decimal(o.seq), "head": o.head.to_string(),
               "at": at.and_then(canonical::utc_time_written)})
    });
    let gap = origin.as_ref().map(|o| {
        let past = o.seq.saturating_sub(receipt.map_or(0, |r| r.seq));
        canonical::decimal(past)
    });
    json!({
        "schema": SCHEMA,
        "scope": row.id.hex(),
        "epoch": canonical::decimal(state.epoch),
        "origin": head(origin.as_ref()),
        "observed": obs.newest().map(Observation::to_value),
        "eligible": head(eligible.as_ref()),
        "next": next,
        "regression_evidence": head(receipt),
        "sticky": state.sticky,
        "intents": erasures(state, now),
        "rejected": state.rejected,
        "record_bytes": canonical::decimal(state.record_bytes),
        "max_record_bytes": canonical::decimal(config.max_record_bytes),
        "capacity_flagged":
            u128::from(state.record_bytes) * 2 >= u128::from(config.max_record_bytes),
        "gap": {"records": gap, "since": obs.since(receipt).map(canonical::utc_time)},
        "policy": state.policy.as_ref().map(ToString::to_string),
    })
}

/// The origin's head, read as the sender reads it; `None` when it cannot be.
fn origin_head(config: &Config, row: &Row) -> Option<Head> {
    let origin = Origin::new(&row.vault, config.origin_uid, config.max_record_bytes);
    let id = origin.head().ok()?;
    let (record, _) = origin.record(&id).ok()?;
    Some(Head {
        seq: record.seq,
        head: id,
    })
}

/// Each row's last logged run, `{at, status, code}`, read from the end of
/// `log.jsonl` back, a piece at a time, until every row has one or the
/// file's start, so a scope last sent long ago still shows its run; a line
/// that does not decode, or is longer than [`LINE`], is passed over.
/// §FS-replica.9 item 9
fn last_runs(dir: &StateDir, rows: &[&Row]) -> Result<BTreeMap<String, Value>, ()> {
    let Some(mut f) = dir.open_root("log.jsonl").map_err(drop)? else {
        return Ok(BTreeMap::new());
    };
    let mut last = BTreeMap::new();
    // `pending` holds the bytes from `pos` up to what is already read: whole
    // lines but its first, which may begin before `pos`; `skipping`, that the
    // line it begins is too long to read.
    let mut pos = f.metadata().map_err(drop)?.len();
    let (mut pending, mut skipping) = (Vec::new(), false);
    loop {
        while let Some(i) = before_last(&pending) {
            take(&mut last, rows, &pending[i + 1..]);
            pending.truncate(i + 1);
        }
        if pos == 0 {
            take(&mut last, rows, &pending);
        }
        if pos == 0 || last.len() == rows.len() {
            break;
        }
        if pending.len() > LINE {
            (pending, skipping) = (Vec::new(), true);
        }
        let start = pos.saturating_sub(PIECE);
        let mut piece = vec![0; (pos - start) as usize];
        f.seek(SeekFrom::Start(start)).map_err(drop)?;
        f.read_exact(&mut piece).map_err(drop)?;
        if skipping {
            let end = piece.iter().rposition(|b| *b == b'\n');
            piece.truncate(end.map_or(0, |i| i + 1));
            skipping = end.is_none();
        }
        piece.extend_from_slice(&pending);
        (pos, pending) = (start, piece);
    }
    Ok(last)
}

/// The last line break of `bytes` before its last byte: the one after which
/// its last line begins.
fn before_last(bytes: &[u8]) -> Option<usize> {
    let body = &bytes[..bytes.len().saturating_sub(1)];
    body.iter().rposition(|b| *b == b'\n')
}

/// Keeps a log line's run for its scope, when the scope is a row's and has
/// none yet: lines come newest first.
fn take(last: &mut BTreeMap<String, Value>, rows: &[&Row], line: &[u8]) {
    let Ok(v) = parse(line) else { return };
    let r = &v["result"];
    if let (Some(scope), Some(at)) = (r["scope"].as_str(), v["at"].as_str()) {
        if rows.iter().any(|row| row.id.hex() == scope) && !last.contains_key(scope) {
            let run = json!({"at": at, "status": r["status"], "code": r["code"]});
            last.insert(scope.to_string(), run);
        }
    }
}
