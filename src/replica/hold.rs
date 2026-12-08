//! Observations and the hold: each run's cut recorded with the time the
//! sender first saw it, before the transport starts; the eligible head, the
//! newest observation past genesis older than the hold, by the sender's own
//! clock and never a record's time; and the ancestry check that every
//! retained observation and the receipt are still on the chain.
//! §FS-replica.9 items 3-4 §DF-replica-hold

use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use super::cut::Chain;
use super::proto::{decimal, fields, parse, record_id, Head};
use super::state::StateDir;
use crate::model::ids::{RecordId, ScopeId};
use crate::store::canonical;

/// The most observations a scope retains. §FS-replica.9 item 4
pub const MAX: usize = 4096;

/// One observation: a head and the time the sender first saw it.
/// §FS-replica.9 item 3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    pub seq: u64,
    pub head: RecordId,
    pub first_seen: SystemTime,
}

impl Observation {
    pub fn head(&self) -> Head {
        Head {
            seq: self.seq,
            head: self.head.clone(),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "seq": canonical::decimal(self.seq),
            "head": self.head.to_string(),
            "first_seen": canonical::utc_time(self.first_seen),
        })
    }

    fn from_value(v: &Value) -> Option<Observation> {
        let m = fields(v, &["seq", "head", "first_seen"]).ok()?;
        Some(Observation {
            seq: decimal(&m["seq"]).ok()?,
            head: record_id(&m["head"]).ok()?,
            first_seen: canonical::parse_utc(m["first_seen"].as_str()?)?,
        })
    }

    /// Whether the hold has passed since it was first seen: a `first_seen`
    /// in the future has not. §FS-replica.9 item 3
    fn passed(&self, hold: Duration, now: SystemTime) -> bool {
        self.first_seen
            .checked_add(hold)
            .is_some_and(|t| t <= now && self.first_seen <= now)
    }
}

/// A scope's retained observations, in the order first seen.
/// §FS-replica.9 item 6
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observations(pub Vec<Observation>);

/// The hold as a duration.
pub fn hours(h: u64) -> Duration {
    Duration::from_secs(h.saturating_mul(3600))
}

impl Observations {
    /// Decodes `observations.json` strictly: canonical, at most [`MAX`],
    /// exactly its fields.
    pub fn from_bytes(bytes: &[u8]) -> Option<Observations> {
        let items = parse(bytes).ok()?;
        let items = items.as_array().filter(|a| a.len() <= MAX)?;
        let obs: Option<Vec<_>> = items.iter().map(Observation::from_value).collect();
        obs.map(Observations)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let v = Value::from(self.0.iter().map(Observation::to_value).collect::<Vec<_>>());
        canonical::to_bytes(&v).expect("observations serialize canonically")
    }

    /// Whether the chain left a retained observation or the receipt:
    /// `Some(truncated)`, `truncated` when every head it lost lies past the
    /// cut, so the chain was only cut short. §FS-replica.9 item 4
    pub fn rewritten(&self, receipt: Option<&Head>, chain: &Chain) -> Option<bool> {
        let cut = chain.head().seq;
        let lost: Vec<u64> = (self.0.iter().map(Observation::head))
            .chain(receipt.cloned())
            .filter(|h| !chain.holds(h))
            .map(|h| h.seq)
            .collect();
        (!lost.is_empty()).then(|| lost.iter().all(|s| *s > cut))
    }

    /// Records `cut`, unless it is already observed, which keeps its
    /// `first_seen`. Whether anything changed. §FS-replica.9 item 3
    pub fn record(&mut self, cut: &Head, now: SystemTime) -> bool {
        if self.0.iter().any(|o| o.head() == *cut) {
            return false;
        }
        self.0.push(Observation {
            seq: cut.seq,
            head: cut.head.clone(),
            first_seen: now,
        });
        true
    }

    /// Prunes the observations at or below the receipt. Whether any was.
    /// §FS-replica.9 item 4
    pub fn prune(&mut self, receipt: Option<&Head>) -> bool {
        let before = self.0.len();
        if let Some(r) = receipt {
            self.0.retain(|o| o.seq > r.seq);
        }
        self.0.len() != before
    }

    /// Merges the oldest adjacent pair while past [`MAX`], keeping the later
    /// head and the later `first_seen`, whether or not the chain still holds
    /// the older head. Whether any was. §FS-replica.9 item 4
    pub fn merge(&mut self) -> bool {
        let merged = self.0.len() > MAX;
        while self.0.len() > MAX {
            let older = self.0.remove(0);
            let later = &mut self.0[0];
            later.first_seen = later.first_seen.max(older.first_seen);
        }
        merged
    }

    /// The eligible head: the newest observation past genesis that `on`
    /// keeps and the hold has passed. §FS-replica.9 item 3
    pub fn eligible(
        &self,
        hold: Duration,
        now: SystemTime,
        on: impl Fn(&Head) -> bool,
    ) -> Option<Head> {
        (self.0.iter())
            .filter(|o| o.seq > 0 && o.passed(hold, now) && on(&o.head()))
            .max_by_key(|o| o.seq)
            .map(Observation::head)
    }

    /// The oldest observation past each head of `past` the hold has not
    /// passed, and when it does: past the eligible head and the receipt, so
    /// a record already sent never waits. §FS-replica.9 item 9
    pub fn next(
        &self,
        hold: Duration,
        now: SystemTime,
        past: &[Option<&Head>],
    ) -> Option<(&Observation, Option<SystemTime>)> {
        let past = past.iter().flatten().map(|h| h.seq).max().unwrap_or(0);
        (self.0.iter())
            .filter(|o| o.seq > past && !o.passed(hold, now))
            .min_by_key(|o| o.seq)
            .map(|o| (o, o.first_seen.checked_add(hold)))
    }

    /// The newest observation, the last first seen. §FS-replica.9 item 9
    pub fn newest(&self) -> Option<&Observation> {
        self.0.last()
    }

    /// The `first_seen` of the oldest observation past `receipt`: when the
    /// custody gap opened. §FS-replica.9 item 9
    pub fn since(&self, receipt: Option<&Head>) -> Option<SystemTime> {
        let past = receipt.map_or(0, |r| r.seq);
        (self.0.iter())
            .filter(|o| o.seq > past)
            .min_by_key(|o| o.seq)
            .map(|o| o.first_seen)
    }
}

/// What a run's start saw of one scope: whether the chain left an observed
/// head or the receipt, `truncated` or not, and the eligible head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub rewritten: Option<bool>,
    pub eligible: Option<Head>,
}

/// Checks ancestry and records the cut durably, before the transport
/// starts; a chain that left what was observed is pruned of nothing, and
/// merged past [`MAX`] all the same. A state that cannot be read or written
/// is `io_failed`.
/// §FS-replica.9 items 3-4
pub fn observe(
    dir: &StateDir,
    id: &ScopeId,
    chain: &Chain,
    receipt: Option<&Head>,
    (hold, now): (Duration, SystemTime),
) -> Result<Seen, ()> {
    let mut obs = dir.observations(id)?;
    let rewritten = obs.rewritten(receipt, chain);
    let mut changed = obs.record(&chain.head(), now);
    if rewritten.is_none() {
        changed |= obs.prune(receipt);
    }
    changed |= obs.merge();
    if changed {
        dir.store_observations(id, &obs).map_err(drop)?;
    }
    Ok(Seen {
        rewritten,
        eligible: obs.eligible(hold, now, |h| chain.holds(h)),
    })
}
