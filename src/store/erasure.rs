//! Container-aware erasure: the registered closure, the intent that
//! withholds it at once, the deletion and the completion, and an intent's
//! `targets_digest`. §FS-erase §FS-replica.10 item 3

use std::collections::BTreeSet;
use std::fs;
use std::io;

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::chain::{self, Draft, Plan};
use super::records::{ErasureHeader, Kind, Record};
use super::vault::Vault;
use super::{canonical, fsync_dir, objects, Error, Store};
use crate::model::ids::{hex, ObjectId, RecordId, WorkId};

/// An intent's `targets_digest`: `sha256:` and the lowercase hex SHA-256 of
/// the canonical JSON bytes, trailing LF included, of its sorted
/// `erasure.targets` array, as the host's checks and signer compute it.
/// §FS-replica.10 item 3 §FS-canonical-json.1
pub fn targets_digest(targets: &[ObjectId]) -> String {
    let mut sorted: Vec<String> = targets.iter().map(ToString::to_string).collect();
    sorted.sort();
    let bytes = canonical::to_bytes(&Value::from(sorted)).expect("strings serialize");
    format!("sha256:{}", hex(&Sha256::digest(&bytes)))
}

/// What erasing one object reaches: the closure, the records that reference
/// a closure object (the blast radius) and their works. §FS-erase.4
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Closure {
    pub objects: BTreeSet<ObjectId>,
    pub radius: BTreeSet<RecordId>,
    pub works: BTreeSet<WorkId>,
}

/// The registered containment and derived-copy closure of `target` over a
/// chain: every container of a member in it, whole, and both sides of every
/// derived copy that touches it. §FS-erase.2 step 1 §FS-erase.4
pub fn closure<F>(chain: &[(RecordId, Record)], read: F, target: &ObjectId) -> Closure
where
    F: Fn(&ObjectId) -> Option<Vec<u8>>,
{
    let mut contains: Vec<(ObjectId, ObjectId)> = Vec::new();
    let mut derived: Vec<(ObjectId, ObjectId)> = Vec::new();
    for (_, r) in chain {
        let Some(body) = r.body.as_ref().and_then(&read) else {
            continue;
        };
        let Ok(v) = canonical::parse(&body) else {
            continue;
        };
        let pairs = |key: &str, a: &str, b: &str| -> Vec<(ObjectId, ObjectId)> {
            v.get("details")
                .and_then(|d| d.get(key))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|row| {
                    let id = |k| row.get(k).and_then(Value::as_str).and_then(ObjectId::parse);
                    Some((id(a)?, id(b)?))
                })
                .collect()
        };
        contains.extend(pairs("contains", "container", "member"));
        derived.extend(pairs("derived", "from", "to"));
    }
    let mut set = BTreeSet::from([target.clone()]);
    loop {
        let before = set.len();
        for (c, m) in &contains {
            if set.contains(m) {
                set.insert(c.clone());
            }
        }
        for (f, t) in &derived {
            if set.contains(f) || set.contains(t) {
                set.insert(f.clone());
                set.insert(t.clone());
            }
        }
        if set.len() == before {
            break;
        }
    }
    let mut out = Closure {
        objects: set,
        ..Closure::default()
    };
    for (id, r) in chain {
        if r.objects.iter().any(|o| out.objects.contains(o)) {
            out.radius.insert(id.clone());
            out.works.extend(r.work.iter().cloned());
        }
    }
    out
}

/// The outcome of [`erase`]: the intent and, once the bytes are gone, the
/// completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Erased {
    pub closure: Closure,
    pub intent: RecordId,
    pub intent_new: bool,
    pub complete: Result<chain::Appended, Error>,
}

/// Runs the sequence: under the lock the closure and a durable
/// `erase-intent`, which withholds the closure from every reader at once;
/// then, under the lock again, the deletion with fsync and `erase-complete`.
/// A pending intent for the target is resumed rather than repeated.
/// §FS-erase.2 §FS-erase.3 item 1
pub fn erase(
    store: &Store,
    target: &ObjectId,
    reason_code: &str,
    body: impl FnOnce(&ObjectId) -> Value,
    reason: &[u8],
) -> Result<Erased, Error> {
    let mut found = Closure::default();
    let intent = chain::append(store, |txn| {
        let pending = txn
            .erasures()
            .pending()
            .find(|(_, t)| t.contains(target))
            .map(|(id, _)| id.clone());
        if let Some(id) = pending {
            let r = txn.find(|i, _| *i == id)?;
            if let Some(id) = r {
                found = intent_closure(store, &id)?;
                return Ok::<_, Error>(Plan::Reuse(id));
            }
        }
        let mut all = Vec::new();
        txn.find(|id, r| {
            all.push((id.clone(), r.clone()));
            false
        })?;
        found = closure(&all, |o| txn.read_object(o).ok(), target);
        let reason = txn.put_object(reason)?;
        let mut d = Draft::new(Kind::EraseIntent);
        d.work = found.works.iter().cloned().collect();
        d.body = Some(txn.put_json(&body(&reason))?);
        d.objects.push(reason);
        d.erasure = Some(ErasureHeader {
            targets: found.objects.iter().cloned().collect(),
            reason_code: reason_code.to_string(),
            authority_ref: None,
            intent: None,
        });
        Ok(Plan::Append(d))
    })?
    .ok_or_else(|| Error::new("io_failed", "the erase-intent was not appended"))?;
    // Nothing is deleted under an intent that is not yet durable; the erasure
    // stays pending. §FS-append.2 item 4 §FS-erase.3 item 1
    let complete = match intent.unsynced {
        Some(e) => Err(e),
        None => complete(store, &intent.record, &found),
    };
    Ok(Erased {
        closure: found,
        intent: intent.record,
        intent_new: intent.new,
        complete,
    })
}

/// The closure an existing intent names, from its header and the radius.
fn intent_closure(store: &Store, intent: &RecordId) -> Result<Closure, Error> {
    let r = store.record(intent)?;
    let targets: BTreeSet<ObjectId> = r
        .erasure
        .map(|h| h.targets.into_iter().collect())
        .unwrap_or_default();
    let mut out = Closure {
        objects: targets,
        ..Closure::default()
    };
    for (id, rec) in store.chain(&store.head()?)? {
        if rec.objects.iter().any(|o| out.objects.contains(o)) {
            out.radius.insert(id);
            out.works.extend(rec.work.iter().cloned());
        }
    }
    Ok(out)
}

/// Deletes the closure's bytes with fsync and appends `erase-complete`.
/// §FS-erase.2 steps 4-5
fn complete(store: &Store, intent: &RecordId, c: &Closure) -> Result<chain::Appended, Error> {
    let header = store
        .record(intent)?
        .erasure
        .ok_or_else(|| Error::new("record_invalid", "an erase-intent without its header"))?;
    chain::append(store, |txn| {
        if let Some((done, _)) = txn.erasures().completions.iter().find(|(_, i)| i == intent) {
            return Ok::<_, Error>(Plan::Reuse(done.clone()));
        }
        delete(&store.vault, &header.targets, |_| {}).1?;
        let mut d = Draft::new(Kind::EraseComplete);
        d.work = c.works.iter().cloned().collect();
        d.erasure = Some(ErasureHeader {
            intent: Some(intent.clone()),
            ..header.clone()
        });
        Ok(Plan::Append(d))
    })?
    .ok_or_else(|| Error::new("io_failed", "the erase-complete was not appended"))
}

/// Deletes the object files of `targets` with an fsync of each one's shard
/// directory, a file already gone counting as deleted; `after` runs after
/// each file it deletes, with the count so far. How many it deleted, and
/// the first error, after which it deletes nothing more. §FS-erase.2 step 4
/// §FS-erase.3 item 1
pub(super) fn delete(
    vault: &Vault,
    targets: &[ObjectId],
    mut after: impl FnMut(usize),
) -> (usize, Result<(), Error>) {
    let mut deleted = 0;
    for o in targets {
        let p = objects::path(vault, o);
        let gone = match fs::remove_file(&p) {
            Ok(()) => true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return (deleted, Err(Error::io("delete erased bytes", e))),
        };
        // A member held only inside its archive never had a shard of its
        // own: nothing to delete, nothing to sync. §FS-erase.4
        if let Some(dir) = p.parent().filter(|d| d.is_dir()) {
            if let Err(e) = fsync_dir(dir) {
                return (deleted + usize::from(gone), Err(e));
            }
        }
        if gone {
            deleted += 1;
            after(deleted);
        }
    }
    (deleted, Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{Duration, Instant};

    fn oid(c: char) -> ObjectId {
        ObjectId::from_hex(&c.to_string().repeat(64)).unwrap()
    }

    fn rid(n: u64) -> RecordId {
        RecordId::from_hex(&format!("{n:064x}")).unwrap()
    }

    /// xorshift64: random pairs with no crate.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    /// `pending` answers what the nested scan it replaced answered, on random
    /// intents and completions, strays among them, and in linear time, so a
    /// forged chain of many pairs no longer stalls every reader.
    /// §FS-erase.3 item 1 §FS-verify.2 item 4
    #[test]
    fn pending_matches_the_nested_scan_and_is_linear() {
        let scan = |e: &chain::Erasures| -> Vec<RecordId> {
            e.intents
                .iter()
                .filter(|(i, _)| !e.completions.iter().any(|(_, c)| c == i))
                .map(|(i, _)| i.clone())
                .collect()
        };
        let mut state = 0x9e37_79b9_7f4a_7c15;
        for _ in 0..500 {
            let mut e = chain::Erasures::default();
            for i in 0..next(&mut state) % 40 {
                e.intents.push((rid(i), vec![oid('a')]));
            }
            for k in 0..next(&mut state) % 50 {
                let intent = rid(next(&mut state) % 60);
                e.completions.push((rid(1000 + k), intent));
            }
            let got: Vec<RecordId> = e.pending().map(|(i, _)| i.clone()).collect();
            assert_eq!(got, scan(&e));
        }

        let n = 100_000;
        let mut e = chain::Erasures::default();
        for i in 0..n {
            e.intents.push((rid(i), Vec::new()));
            e.completions.push((rid(2 * n + i), rid(n - 1 - i)));
        }
        e.intents.push((rid(n), Vec::new()));
        let start = Instant::now();
        let left: Vec<&RecordId> = e.pending().map(|(i, _)| i).collect();
        let took = start.elapsed();
        assert_eq!(left, vec![&rid(n)]);
        // The scan took 10^10 comparisons here; the set takes 2 * 10^5.
        assert!(took < Duration::from_secs(5), "{took:?}");
    }

    #[test]
    fn the_closure_takes_whole_containers_and_derived_copies() {
        let body = json!({"details": {
            "contains": [{"container": oid('a').to_string(), "member": oid('b').to_string()}],
            "derived": [{"from": oid('b').to_string(), "to": oid('c').to_string()}],
        }});
        let bytes = canonical::to_bytes(&body).unwrap();
        let rid = RecordId::from_hex(&"1".repeat(64)).unwrap();
        let mut r = Record::genesis(crate::model::ids::ScopeId::from_hex(&"0".repeat(32)).unwrap());
        r.body = Some(oid('f'));
        r.objects = vec![oid('a'), oid('f')];
        let chain = vec![(rid.clone(), r)];
        let c = closure(&chain, |_| Some(bytes.clone()), &oid('c'));
        assert_eq!(
            c.objects,
            BTreeSet::from([oid('a'), oid('b'), oid('c')]),
            "the member's container and the copy's origin join"
        );
        assert_eq!(c.radius, BTreeSet::from([rid]));
        let c = closure(&chain, |_| Some(bytes.clone()), &oid('a'));
        assert_eq!(
            c.objects,
            BTreeSet::from([oid('a')]),
            "a container's members stay"
        );
    }
}
