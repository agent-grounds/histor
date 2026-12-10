//! `refs/work/` and `index/`: derived only, rebuilt from authoritative
//! history, never establishing a fact. §FS-reindex §FS-append.3 item 3
//!
//! `index/head` holds `record:<64hex>` and a LF: the `HEAD` the derived
//! files were built from. `refs/work/<32hex>` holds the newest record whose
//! `work` array names that work.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use super::chain::walk;
use super::records::Record;
use super::vault::Vault;
use super::{ensure_dir, fsync_dir, publish_file, Error, Finding};
use crate::model::ids::{RecordId, WorkId};

fn head_file(vault: &Vault) -> PathBuf {
    vault.index().join("head")
}

fn read_index_head(vault: &Vault) -> Option<Vec<u8>> {
    fs::read(head_file(vault)).ok()
}

/// For each work, the newest record naming it, from a chain newest first.
pub fn expected(chain: &[(RecordId, Record)]) -> BTreeMap<WorkId, RecordId> {
    let mut out = BTreeMap::new();
    for (id, r) in chain {
        for w in &r.work {
            out.entry(w.clone()).or_insert_with(|| id.clone());
        }
    }
    out
}

/// What `refs/work/` holds now: work hex name to file bytes.
fn current(vault: &Vault) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(vault.refs_work()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            out.insert(name, fs::read(e.path()).unwrap_or_default());
        }
    }
    out
}

/// The `refs/work` findings with no `index/head`: an index built for any
/// record of the chain may have left an entry, so each must name a work of
/// the chain and hold a record of the chain whose `work` names it; any other
/// is inconsistent. §FS-verify.3
fn check_unbuilt(chain: &[(RecordId, Record)], have: BTreeMap<String, Vec<u8>>) -> Vec<Finding> {
    let mut held: BTreeMap<&str, BTreeSet<Vec<u8>>> = BTreeMap::new();
    for (id, r) in chain {
        for w in &r.work {
            let line = format!("{id}\n").into_bytes();
            held.entry(w.hex()).or_default().insert(line);
        }
    }
    let wrong = |name: &str, why: &str| {
        let detail = format!("refs/work/{name} {why}");
        Finding::new("index_inconsistent", None, None, detail)
    };
    have.iter()
        .filter_map(|(name, got)| match held.get(name.as_str()) {
            None => Some(wrong(name, "names no work in the chain")),
            Some(lines) if !lines.contains(got) => Some(wrong(
                name,
                "holds no record of the chain that names its work",
            )),
            Some(_) => None,
        })
        .collect()
}

/// Rebuilds `refs/work/` and `index/` for `head` from its chain. The caller
/// holds the lock; objects, records and `HEAD` are never touched.
/// §FS-reindex
pub fn rebuild(vault: &Vault, head: &RecordId, chain: &[(RecordId, Record)]) -> Result<(), Error> {
    for dir in [vault.root().join("refs"), vault.refs_work(), vault.index()] {
        ensure_dir(vault, &dir)?;
    }
    let _ = fs::remove_file(head_file(vault));
    let want = expected(chain);
    let have = current(vault);
    let mut removed = false;
    for name in have.keys() {
        let keep = WorkId::from_hex(name).is_some_and(|w| want.contains_key(&w));
        if !keep {
            fs::remove_file(vault.refs_work().join(name)).map_err(|e| Error::io("reindex", e))?;
            removed = true;
        }
    }
    if removed {
        fsync_dir(&vault.refs_work())?;
    }
    for (w, r) in &want {
        let line = format!("{r}\n").into_bytes();
        if have.get(w.hex()) != Some(&line) {
            publish_file(vault, &vault.refs_work().join(w.hex()), &line)?;
        }
    }
    publish_file(vault, &head_file(vault), format!("{head}\n").as_bytes())
}

/// Follows an append under the lock, leaving the derived files built for the
/// new `HEAD`: an index current at `old_head` moves to the new record; one a
/// crash or a hand edit left stale, missing or unreadable is rebuilt from the
/// chain, as reindex does. `index/head` is withdrawn first, so an
/// interruption leaves the index missing, never inconsistent. Failures are
/// ignored: the derived files cannot retract custody. §FS-append.1
pub fn after_append(vault: &Vault, old_head: Option<&RecordId>, new: &RecordId, record: &Record) {
    let current = read_index_head(vault);
    let was_current = match old_head {
        None => current.is_none(),
        Some(h) => current.as_deref() == Some(format!("{h}\n").as_bytes()),
    };
    if !was_current {
        if let Ok(chain) = walk(vault, new).collect::<Result<Vec<_>, _>>() {
            let _ = rebuild(vault, new, &chain);
        }
        return;
    }
    let _ = fs::remove_file(head_file(vault));
    let line = format!("{new}\n").into_bytes();
    for w in &record.work {
        if publish_file(vault, &vault.refs_work().join(w.hex()), &line).is_err() {
            return;
        }
    }
    let _ = publish_file(vault, &head_file(vault), &line);
}

/// The index findings of verify against the chain from `HEAD`, newest first:
/// `index_missing` and `index_stale` inform, `index_inconsistent` fails. A
/// derived file that is absent, `index/head` or an expected `refs/work` entry,
/// is missing; one present but wrong is inconsistent, `index/head` or not.
/// §FS-verify.3
pub fn check(vault: &Vault, chain: &[(RecordId, Record)]) -> Vec<Finding> {
    let Some(raw) = read_index_head(vault) else {
        let mut out = vec![Finding::new(
            "index_missing",
            None,
            None,
            "index/head is absent",
        )];
        out.extend(check_unbuilt(chain, current(vault)));
        return out;
    };
    let parsed = std::str::from_utf8(&raw)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .and_then(RecordId::parse);
    let Some(built) = parsed else {
        return vec![Finding::new(
            "index_inconsistent",
            None,
            None,
            "index/head is not record:<64hex> and a LF",
        )];
    };
    let Some(pos) = chain.iter().position(|(id, _)| id == &built) else {
        return vec![Finding::new(
            "index_inconsistent",
            Some(&built),
            None,
            "index/head is not in the chain",
        )];
    };
    let mut out = Vec::new();
    if pos > 0 {
        out.push(Finding::new(
            "index_stale",
            Some(&built),
            None,
            "the index was built for an older HEAD",
        ));
    }
    let want = expected(&chain[pos..]);
    let mut have = current(vault);
    for (w, r) in &want {
        let line = format!("{r}\n").into_bytes();
        let code = match have.remove(w.hex()) {
            Some(got) if got == line => continue,
            Some(_) => "index_inconsistent",
            None => "index_missing",
        };
        out.push(Finding::new(
            code,
            Some(r),
            None,
            format!("refs/work/{}", w.hex()),
        ));
    }
    for name in have.keys() {
        out.push(Finding::new(
            "index_inconsistent",
            None,
            None,
            format!("refs/work/{name} names no work in the chain"),
        ));
    }
    out
}
