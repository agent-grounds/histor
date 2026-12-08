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
use super::hold::{self, Observation, Observations};
use super::origin::Origin;
use super::proto::{parse, Head};
use super::resume::Faults;
use super::state::{ScopeState, StateDir};
use crate::store::canonical;

pub const SCHEMA: &str = "histor.replica.status.v1";

/// How much of the end of `log.jsonl` status reads for each scope's last
/// run: the log grows with every run, and status never reads it whole.
const TAIL: u64 = 1 << 20;

/// The status of each row. A state file that cannot be read or decoded is
/// `Err`, `io_failed`. `dir` is `None` for a sender that never ran.
pub fn report(
    config: &Config,
    rows: &[&Row],
    dir: Option<&StateDir>,
    now: SystemTime,
) -> Result<Vec<Value>, ()> {
    let (faults, last) = match dir {
        Some(d) => (Faults::read(d)?, last_runs(d)?),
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
    let next = obs.next(hold, now, eligible.as_ref()).map(|(o, at)| {
        json!({"seq": canonical::decimal(o.seq), "head": o.head.to_string(),
               "at": at.map(canonical::utc_time)})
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
        "intents": state.intents,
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

/// Each scope's last logged run, `{at, status, code}`, from the end of
/// `log.jsonl`; a line cut by the tail, or one that does not decode, is
/// passed over.
fn last_runs(dir: &StateDir) -> Result<BTreeMap<String, Value>, ()> {
    let Some(mut f) = dir.open_root("log.jsonl").map_err(drop)? else {
        return Ok(BTreeMap::new());
    };
    let len = f.metadata().map_err(drop)?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(TAIL)))
        .map_err(drop)?;
    let mut bytes = Vec::new();
    f.take(TAIL).read_to_end(&mut bytes).map_err(drop)?;
    let mut last = BTreeMap::new();
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        let Ok(v) = parse(line) else { continue };
        let r = &v["result"];
        if let (Some(scope), Some(at)) = (r["scope"].as_str(), v["at"].as_str()) {
            let run = json!({"at": at, "status": r["status"], "code": r["code"]});
            last.insert(scope.to_string(), run);
        }
    }
    Ok(last)
}
