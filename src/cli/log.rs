//! `histor log [SELECTOR] [--at RECORD] [--limit N]`: the records, newest
//! first. §FS-log

use serde_json::{json, Value};

use super::trace::retained;
use super::{
    ambiguous_in, cut, emit, parse_selector, resolve_object, resolve_read, resolve_record,
    ErrorEnv, Global, Outcome, Target,
};
use crate::model::ids::{ObjectId, RecordId};
use crate::model::selectors::{HexRef, Selector};
use crate::model::trees::Tree;
use crate::store::records::Record;
use crate::store::{canonical, Store};
use crate::trace::{is_held, top_level, Walk};

const OP: &str = "log";

#[derive(clap::Args, Debug)]
pub struct Args {
    /// List only the records that mention this entity.
    #[arg(value_name = "SELECTOR")]
    pub selector: Option<String>,
    /// Start from this record instead of `HEAD`.
    #[arg(long, value_name = "RECORD")]
    pub at: Option<String>,
    /// How many records; 0 means all.
    #[arg(long, value_name = "N", default_value_t = 50)]
    pub limit: u64,
}

/// What a selector names, once abbreviations are resolved in a chain.
pub enum Wanted {
    Record(RecordId),
    /// The canonical typed selector of any other entity.
    Entity(Selector),
}

/// Resolves a selector against a chain. `Ok(None)` when an abbreviation
/// matches nothing there. A git id and a host-less forge id resolve among the
/// retained ids as trace resolves them; one that matches none is taken as
/// written. §FS-log.1 §FS-trace.10 items 1-2
pub fn resolve(
    op: &str,
    store: &Store,
    sel: &Selector,
    chain: &[(RecordId, Record)],
) -> Result<Option<Wanted>, ErrorEnv> {
    Ok(match sel {
        Selector::Record(h) => resolve_record(op, h, chain)?.map(Wanted::Record),
        Selector::Object(h) => resolve_object(op, h, chain)?
            .map(|o| Wanted::Entity(Selector::Object(HexRef::Full(o.hex().to_string())))),
        Selector::BareHex(_) => {
            return Err(ErrorEnv::new(
                op,
                "selector_invalid",
                "bare hex names a git revision only in a repository context",
            ))
        }
        sel @ (Selector::Git { .. } | Selector::Forge { host: None, .. }) => {
            match retained(op, sel, &Walk::new(Some(store), chain).namespace())? {
                Some(id) => Some(Wanted::Entity(parse_selector(op, &id)?)),
                None => Some(Wanted::Entity(sel.clone())),
            }
        }
        other => Some(Wanted::Entity(other.clone())),
    })
}

/// Whether a record's `work` array, objects (its tree and everything it
/// references), its erasure targets, the top-level directories of its tree,
/// its held items or body relations mention the entity. A keep without
/// `--work` names its targets in its tree and items. §FS-log.1 §FS-keep.4
/// §DF-erasure-audit
pub fn mentions(store: &Store, id: &RecordId, r: &Record, wanted: &Wanted) -> bool {
    let entity = match wanted {
        Wanted::Record(want) => return want == id,
        Wanted::Entity(e) => e,
    };
    match entity {
        // A keep without `--work` may still join a commit to the work through
        // a body relation, so the tree and relations are checked too.
        Selector::Work(w) if r.work.contains(w) => return true,
        Selector::Object(h) => {
            let named = |o: &ObjectId| o.hex() == h.digits();
            // An erase record names its targets only in its header. §FS-records.6
            let erased = r
                .erasure
                .as_ref()
                .is_some_and(|e| e.targets.iter().any(named));
            return r.objects.iter().any(named) || erased;
        }
        _ => {}
    }
    let name = entity.to_string();
    in_tree(store, r, &name) || in_body(store, r, &name)
}

/// Whether a top-level directory of the record's tree names the entity.
/// §FS-keep.4
fn in_tree(store: &Store, r: &Record, name: &str) -> bool {
    let Some(tree) = &r.tree else {
        return false;
    };
    let Some(tree) = store
        .object(tree)
        .ok()
        .and_then(|b| canonical::parse(&b).ok())
        .and_then(|v| Tree::from_value(&v).ok())
    else {
        return false;
    };
    tree.entries
        .iter()
        .any(|e| top_level(&e.path).as_deref() == Some(name))
}

/// Whether a relation of the record's body has the entity at either end, or
/// a held item names it: a commit held at zero distance has no tree entry.
/// §FS-log.1 §DF-zero-distance-is-reached
fn in_body(store: &Store, r: &Record, name: &str) -> bool {
    let Some(body) = &r.body else {
        return false;
    };
    let Ok(bytes) = store.object(body) else {
        return false;
    };
    let Ok(v) = canonical::parse(&bytes) else {
        return false;
    };
    let held = v["details"]["items"]
        .as_array()
        .is_some_and(|items| items.iter().any(|i| i["target"] == name && is_held(i)));
    held || v
        .get("relations")
        .and_then(Value::as_array)
        .is_some_and(|rels| {
            rels.iter().any(|rel| {
                rel.get("from").and_then(Value::as_str) == Some(name)
                    || rel.get("to").and_then(Value::as_str) == Some(name)
            })
        })
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match log(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

fn log(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    let sel = a
        .selector
        .as_deref()
        .map(|s| parse_selector(OP, s))
        .transpose()?;
    let probe = |_: &Target, s: &Store| {
        let Some(sel) = &sel else { return true };
        let Ok((_, chain)) = cut(OP, s, None) else {
            return false;
        };
        match resolve(OP, s, sel, &chain) {
            Ok(Some(w)) => chain.iter().any(|(id, r)| mentions(s, id, r, &w)),
            Ok(None) => false,
            Err(e) => ambiguous_in(&e),
        }
    };
    let Some(target) = resolve_read(g, OP, sel.as_ref().map(|_| &probe as &super::Probe<'_>))?
    else {
        return Ok(answer(g, None, None, Vec::new()));
    };
    let store = target.open(OP)?;
    let (start, chain) = cut(OP, &store, a.at.as_deref())?;
    let scope = chain.last().map(|(_, r)| r.scope.hex().to_string());
    let wanted = match &sel {
        Some(s) => match resolve(OP, &store, s, &chain)? {
            Some(w) => Some(w),
            None => return Ok(answer(g, scope, Some(start), Vec::new())),
        },
        None => None,
    };
    let limit = if a.limit == 0 {
        usize::MAX
    } else {
        a.limit as usize
    };
    let rows: Vec<(RecordId, Record)> = chain
        .into_iter()
        .filter(|(id, r)| wanted.as_ref().is_none_or(|w| mentions(&store, id, r, w)))
        .take(limit)
        .collect();
    Ok(answer(g, scope, Some(start), rows))
}

/// Text: one line per record, its id, `seq`, `kind` and works or `-`.
/// JSON: `histor.log.v1`. §FS-log.2
fn answer(
    g: &Global,
    scope: Option<String>,
    head: Option<RecordId>,
    rows: Vec<(RecordId, Record)>,
) -> Outcome {
    if !g.json() {
        let mut out = String::new();
        for (id, r) in &rows {
            let works: Vec<String> = r.work.iter().map(ToString::to_string).collect();
            let works = if works.is_empty() {
                "-".to_string()
            } else {
                works.join(",")
            };
            out.push_str(&format!("{id} {} {} {works}\n", r.seq, r.kind.as_str()));
        }
        return Outcome::answer(out.into_bytes());
    }
    let records: Vec<Value> = rows
        .iter()
        .map(|(id, r)| {
            json!({
                "record": id.to_string(),
                "seq": canonical::decimal(r.seq),
                "kind": r.kind.as_str(),
                "work": r.work.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "parent": r.parent.as_ref().map(ToString::to_string),
            })
        })
        .collect();
    let doc = json!({
        "schema": "histor.log.v1",
        "scope": scope,
        "head": head.map(|h| h.to_string()),
        "records": records,
    });
    Outcome::answer(emit(g, &doc))
}
