//! The units a session sends, as the sender cuts them from the origin's
//! chain: each record, extended through the `erase-intent` and
//! `erase-complete` of every erasure that withholds an object the unit
//! names, so a `HEAD` a crash leaves is held to the last record of one.
//! §FS-replica.5 item 1 §FS-acceptance.7 item 3
#![warn(dead_code, unused_imports)]

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::common::{head, read_record};
use crate::replica_pair::Pair;

/// The origin's chain from genesis to its `HEAD`: each record's id and
/// document, at the index of its `seq`.
pub fn chain(p: &Pair) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let mut next = Some(head(&p.o.vault));
    while let Some(id) = next {
        let r = read_record(&p.o.vault, &id);
        next = r["parent"].as_str().map(String::from);
        out.push((id, r));
    }
    out.reverse();
    for (seq, (id, r)) in out.iter().enumerate() {
        assert_eq!(r["seq"], seq.to_string(), "the origin's chain at {id}");
    }
    out
}

/// The `seq` of `id` on `chain`.
pub fn seq_of(chain: &[(String, Value)], id: &str) -> Option<u64> {
    chain.iter().position(|(i, _)| i == id).map(|s| s as u64)
}

fn strings(v: &Value) -> Vec<String> {
    let all = v.as_array().into_iter().flatten();
    all.filter_map(|x| x.as_str().map(String::from)).collect()
}

/// The last record of each unit a session sends from a home whose head is
/// at `floor`, through the origin's head.
pub fn ends(chain: &[(String, Value)], floor: u64) -> BTreeSet<String> {
    // Each target with the lowest `seq` of an intent naming it, and each
    // intent with its completion's `seq`.
    let mut erased: BTreeMap<String, u64> = BTreeMap::new();
    let mut completes: BTreeMap<String, u64> = BTreeMap::new();
    for (seq, (_, r)) in chain.iter().enumerate() {
        let seq = seq as u64;
        match r["kind"].as_str() {
            Some("erase-intent") => {
                for t in strings(&r["erasure"]["targets"]) {
                    erased.entry(t).or_insert(seq);
                }
            }
            Some("erase-complete") => {
                if let Some(i) = r["erasure"]["intent"].as_str() {
                    completes.entry(i.to_string()).or_insert(seq);
                }
            }
            _ => {}
        }
    }
    let through = |s: u64| completes.get(&chain[s as usize].0).copied().unwrap_or(s);
    let last = chain.len() as u64 - 1;
    let mut out = BTreeSet::new();
    let mut first = floor + 1;
    while first <= last {
        let mut end = first;
        loop {
            let named = (first..=end).flat_map(|s| strings(&chain[s as usize].1["objects"]));
            let erasures = named.filter_map(|o| erased.get(&o).copied());
            let reach = erasures.filter(|s| *s >= first).map(through).max();
            match reach.filter(|r| *r > end) {
                Some(r) => end = r,
                None => break,
            }
        }
        out.insert(chain[end as usize].0.clone());
        first = end + 1;
    }
    out
}
