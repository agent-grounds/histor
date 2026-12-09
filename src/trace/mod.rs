//! The walk, and the one answer its three renderings print. It reads
//! authoritative records and objects of the cut only, under every erasure up
//! to `HEAD`; never the index, the scope file, the clock or the network.
//! §AR-trace §FS-trace.1 §FS-trace.8

mod artifacts;
mod claims;
mod heads;
mod named;
mod parts;
pub mod render;
mod rewritten;
mod served;

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::model::ids::{hex, ObjectId, RecordId};
use crate::model::trees::{Entry, Tree};
use crate::sources::capture::merge_attributes;
use crate::store::records::{Kind, Record};
use crate::store::{canonical, objects, Store};

fn missing() -> crate::store::Error {
    crate::store::Error::new("object_missing", "no store")
}

pub const SCHEMA: &str = "histor.trace.v1";
pub const PROJECTION: &str = "1.0";

/// The seven relation types. §FS-model.4 item 1
pub const RELATION_TYPES: [&str; 7] = [
    "part-of",
    "authored",
    "lands",
    "rewrites",
    "reviews",
    "supersedes",
    "answers",
];

/// The three bases of a relation. §FS-coverage.2
pub const BASES: [&str; 3] = ["recorded", "observed", "declared"];

/// The coverage states. §FS-coverage.1
pub const STATES: [&str; 6] = [
    "present",
    "not_enrolled",
    "not_applicable",
    "gap",
    "unsupported",
    "erased",
];

/// The gap codes, each added to the spec before it is emitted. §FS-trace.6
pub const GAP_CODES: [&str; 17] = [
    "missing_required",
    "object_mismatch",
    "erased",
    "unsupported",
    "review_absent",
    "no_target",
    "no_landing_observed",
    "cause_unknown",
    "work_unknown",
    "work_unrecorded",
    "claim_unrecognized",
    "commits_undetermined",
    "editor_unavailable",
    "retired_plan_unindexed_phase1",
    "loss",
    "code_unheld",
    "record_rewritten",
];

/// The gap a corrupt object leaves: its held bytes do not hash to its id,
/// the verify finding keep and show refuse with. §FS-trace.9 item 7
/// §DF-corrupt-is-not-missing
pub fn corrupt_gap(o: &ObjectId, evidence: Value) -> Value {
    gap(
        &o.to_string(),
        "object_mismatch",
        "the bytes do not hash to the id",
        evidence,
    )
}

/// The node kind an entity id names, or `None` for anything that is not a
/// node. §FS-trace.5
pub fn node_kind(id: &str) -> Option<&'static str> {
    let (prefix, rest) = id.split_once(':')?;
    Some(match prefix {
        "histor" if rest.starts_with("v1:") => "work",
        "git" => "revision",
        "pr" => "pr",
        "issue" => "issue",
        "rhei" if rest.contains("/run/") => "run",
        "rhei" if rest.contains("/review/") => "review",
        "rhei" if rest.contains("/invocation/") => "invocation",
        "rhei" if rest.contains("/spawn/") => "spawn",
        "rhei" => "root",
        "session" => "session",
        "matter" => "matter",
        "mail" => "mail",
        _ => return None,
    })
}

/// Whether a tree's top-level directory names an entity: a node, or the
/// object a native archive is held under. §FS-trace.9 item 2
pub fn names_entity(id: &str) -> bool {
    node_kind(id).is_some() || ObjectId::parse(id).is_some()
}

/// The resolved query: its canonical identity and the entities the walk
/// starts from. §FS-trace.10
#[derive(Clone, Debug, Default)]
pub struct Query {
    pub id: String,
    pub kind: String,
    pub lines: Option<(u32, u32)>,
    pub path: Option<String>,
    pub repository: Option<String>,
    pub revision: Option<String>,
    pub seeds: Vec<String>,
    /// A line query's blame: `(start, end, revision)` runs in line order,
    /// empty when no resolver answered. §FS-trace.5 §DF-line-blame-runs
    pub blame: Vec<(u32, u32, String)>,
    /// Coverage rows and gaps the resolution itself contributes.
    pub coverage: Vec<Value>,
    pub gaps: Vec<Value>,
}

impl Query {
    /// The distinct revisions a line query resolved to, first line first.
    /// §FS-coverage.5
    pub fn blamed(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (_, _, r) in &self.blame {
            if !out.contains(r) {
                out.push(r.clone());
            }
        }
        out
    }

    /// Sets the blame runs and seeds the walk with their revisions.
    /// §FS-trace.10 item 3
    pub fn set_blame(&mut self, blame: Vec<(u32, u32, String)>) {
        self.blame = blame;
        self.seeds = self.blamed();
    }

    pub fn to_value(&self) -> Value {
        let blame: Option<Vec<Value>> = (!self.blame.is_empty()).then(|| {
            self.blame
                .iter()
                .map(|(s, e, r)| json!({"end": e, "revision": r, "start": s}))
                .collect()
        });
        json!({
            "id": self.id,
            "kind": self.kind,
            "lines": self.lines.map(|(s, e)| json!({"blame": blame, "end": e, "start": s})),
            "path": self.path,
            "repository": self.repository,
            "revision": self.revision,
        })
    }
}

/// A gap row `{subject, code, detail, evidence}`. §FS-trace.5
pub fn gap(subject: &str, code: &'static str, detail: &str, evidence: Value) -> Value {
    debug_assert!(GAP_CODES.contains(&code), "unknown gap code {code}");
    json!({"subject": subject, "code": code, "detail": detail, "evidence": evidence})
}

/// Evidence `{record, object, locator}`. §FS-coverage.2
pub fn evidence(record: Option<&RecordId>, object: Option<&ObjectId>, locator: Value) -> Value {
    json!({
        "record": record.map(ToString::to_string),
        "object": object.map(ToString::to_string),
        "locator": locator,
    })
}

/// One relation as its body holds it, with its content id.
#[derive(Clone, Debug)]
pub struct Rel {
    pub id: String,
    pub from: String,
    pub to: String,
    pub ty: String,
    pub basis: String,
    /// The evidence as written, for the id.
    pub written: Value,
}

/// The id of an assertion: the SHA-256 of canonical
/// `{basis, evidence, from, to, type}`. §FS-trace.9 item 4
pub fn relation_id(from: &str, ty: &str, to: &str, basis: &str, evidence: &Value) -> String {
    let v = json!({"basis": basis, "evidence": evidence, "from": from, "to": to, "type": ty});
    let bytes = canonical::to_bytes(&v).unwrap_or_default();
    hex(&Sha256::digest(&bytes))
}

/// Parses the well-formed relations of a body; anything else is skipped.
pub fn relations_of(body: &Value) -> Vec<Rel> {
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    body.get("relations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let (from, ty, to, basis) = (s(r, "from")?, s(r, "type")?, s(r, "to")?, s(r, "basis")?);
            if !RELATION_TYPES.contains(&ty.as_str()) || !BASES.contains(&basis.as_str()) {
                return None;
            }
            let written = r.get("evidence").cloned().unwrap_or(Value::Null);
            Some(Rel {
                id: relation_id(&from, &ty, &to, &basis, &written),
                from,
                to,
                ty,
                basis,
                written,
            })
        })
        .collect()
}

/// A body's state: absent, readable, erased or missing.
#[derive(Clone, Debug)]
pub enum Body {
    None,
    Ok(Value),
    Erased,
    Missing,
}

/// One record of the cut, its body read once.
pub struct Loaded<'a> {
    pub id: &'a RecordId,
    pub rec: &'a Record,
    pub body: Body,
    pub relations: Vec<Rel>,
    pub tree: Option<Tree>,
    /// The entities its tree's top-level directories name, its held items'
    /// targets (§FS-trace.9 item 2), and the workspaces it captured: a
    /// workspace is no node, but its selector reaches its captures.
    /// §FS-identifiers.1
    pub targets: BTreeSet<String>,
    /// For a `loss` record, the targets of its lost items. §FS-workspace.3
    pub lost: BTreeSet<String>,
    /// The targets of its unheld items: a durable unheld observation answers
    /// for what it could not hold. §FS-trace.9 item 2 §DF-unheld-is-reached
    pub unheld: BTreeSet<String>,
    /// Each held item's target and the commits its bundle carries besides it.
    /// §FS-revisions.4 item 5
    pub carried: BTreeMap<String, BTreeSet<String>>,
    /// The `head` of each workspace item, held or not: the record names it,
    /// but a head it does not hold never reaches it.
    /// §FS-workspace.2 item 3 §DF-dispose-names-unheld-head
    pub heads: BTreeSet<String>,
}

impl Loaded<'_> {
    pub fn details(&self, key: &str) -> Vec<&Value> {
        match &self.body {
            Body::Ok(b) => b
                .get("details")
                .and_then(|d| d.get(key))
                .and_then(Value::as_array)
                .map(|a| a.iter().collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    pub fn source(&self) -> Value {
        match &self.body {
            Body::Ok(b) => b.get("source").cloned().unwrap_or(Value::Null),
            _ => Value::Null,
        }
    }

    /// The default evidence of a row of this record. §FS-trace.9 item 3
    fn own_evidence(&self) -> Value {
        evidence(Some(self.id), self.rec.body.as_ref(), Value::Null)
    }

    /// A written evidence object, its missing record and body filled in.
    fn fill(&self, written: Option<&Value>) -> Value {
        let Some(Value::Object(m)) = written else {
            return self.own_evidence();
        };
        let get = |k: &str| m.get(k).cloned().unwrap_or(Value::Null);
        let (record, object) = match (get("record"), get("object")) {
            (Value::Null, Value::Null) => (
                Value::String(self.id.to_string()),
                self.rec
                    .body
                    .as_ref()
                    .map_or(Value::Null, |b| Value::String(b.to_string())),
            ),
            (Value::Null, o) => (Value::String(self.id.to_string()), o),
            (r, o) => (r, o),
        };
        json!({"record": record, "object": object, "locator": get("locator")})
    }
}

/// The top-level directory of a tree path, decoded: the target it holds.
/// §FS-keep.4
pub fn top_level(path: &[u8]) -> Option<String> {
    let first = path.split(|b| *b == b'/').next()?;
    crate::sources::capture::untop(std::str::from_utf8(first).ok()?)
}

/// Each item's target and its `carries`, for the items that have one.
/// §FS-revisions.4 item 5
fn item_carries(body: &Value) -> BTreeMap<String, BTreeSet<String>> {
    body["details"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let t = i["target"].as_str()?;
            let cs = i["carries"].as_array()?;
            let cs = cs.iter().filter_map(|c| c.as_str().map(str::to_string));
            Some((t.to_string(), cs.collect()))
        })
        .collect()
}

/// The `head` each workspace item of a body names. §FS-workspace.2 item 3
fn workspace_heads(body: &Value) -> BTreeSet<String> {
    let items = body.pointer("/details/items").and_then(Value::as_array);
    items
        .into_iter()
        .flatten()
        .filter(|i| {
            i["target"]
                .as_str()
                .is_some_and(|t| t.starts_with("workspace:"))
        })
        .filter_map(|i| i["head"].as_str().map(str::to_string))
        .collect()
}

/// Whether an item row holds its target: status `held` or `held_dependent`.
/// §FS-output.3 item 2
pub fn is_held(item: &Value) -> bool {
    matches!(item["status"].as_str(), Some("held" | "held_dependent"))
}

/// The targets of a body's items in `status`: a loss record's `loss` items
/// (§FS-workspace.3) or any record's `unheld` ones (§FS-trace.9 item 2).
fn item_targets(body: &Value, status: &str) -> BTreeSet<String> {
    body["details"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["status"] == status)
        .filter_map(|i| i["target"].as_str().map(str::to_string))
        .collect()
}

/// The walk over one cut: its records, the component and what it reached.
pub struct Walk<'a> {
    /// `None` for the empty walk of a query no authorized scope matched.
    pub store: Option<&'a Store>,
    /// The cut, oldest first.
    pub records: Vec<Loaded<'a>>,
    pub component: BTreeSet<String>,
    /// The works that rewrote an entity of the component and are not works
    /// of the query: nodes of the answer, outside the component.
    /// §FS-trace.9 item 1 §DF-rewriter-is-not-a-producer
    pub rewriters: BTreeSet<String>,
    /// The entities the query names, the only ones carriage answers for.
    /// §FS-trace.9 item 2
    seeds: BTreeSet<String>,
    pub reached: Vec<bool>,
    states: RefCell<BTreeMap<ObjectId, &'static str>>,
    /// The block lines of each pull request's newest observation that join
    /// nothing, and the newest observations that could not list their
    /// commits. §FS-revisions.8 item 7
    claims: Vec<claims::Claim>,
}

impl<'a> Walk<'a> {
    /// Loads the cut, given newest first, reading each body once.
    pub fn new(store: Option<&'a Store>, cut: &'a [(RecordId, Record)]) -> Walk<'a> {
        let mut records = Vec::with_capacity(cut.len());
        for (id, rec) in cut.iter().rev() {
            let body = match &rec.body {
                None => Body::None,
                Some(o) => match store.map_or_else(|| Err(missing()), |s| s.object(o)) {
                    Ok(bytes) => match canonical::parse(&bytes) {
                        Ok(v)
                            if v.get("schema").and_then(Value::as_str)
                                == Some("histor.event.v1") =>
                        {
                            Body::Ok(v)
                        }
                        _ => Body::Missing,
                    },
                    Err(e) if e.code == "erased" => Body::Erased,
                    Err(_) => Body::Missing,
                },
            };
            let relations = match &body {
                Body::Ok(v) => relations_of(v),
                _ => Vec::new(),
            };
            let tree = rec.tree.as_ref().and_then(|t| {
                let bytes = store?.object(t).ok()?;
                Tree::from_value(&canonical::parse(&bytes).ok()?).ok()
            });
            let mut targets: BTreeSet<String> = tree
                .iter()
                .flat_map(|t| t.entries.iter())
                .filter_map(|e| top_level(&e.path))
                .filter(|t| names_entity(t) || t.starts_with("workspace:"))
                .collect();
            // A disposal names its workspace with no file held under it, and a
            // held item its target with no tree entry, as at zero distance.
            // §FS-keep.9 item 4 §FS-trace.9 item 2 §DF-zero-distance-is-reached
            if let Body::Ok(b) = &body {
                let items = b.pointer("/details/items").and_then(Value::as_array);
                targets.extend(
                    items
                        .into_iter()
                        .flatten()
                        .filter_map(|i| {
                            let t = i.get("target").and_then(Value::as_str)?;
                            let held = is_held(i) && names_entity(t);
                            (t.starts_with("workspace:") || held).then_some(t)
                        })
                        .map(str::to_string),
                );
            }
            let lost = match &body {
                Body::Ok(v) if rec.kind == Kind::Loss => item_targets(v, "loss"),
                _ => BTreeSet::new(),
            };
            let unheld = match &body {
                Body::Ok(v) => item_targets(v, "unheld"),
                _ => BTreeSet::new(),
            };
            let carried = match &body {
                Body::Ok(v) => item_carries(v),
                _ => BTreeMap::new(),
            };
            let heads = match &body {
                Body::Ok(v) => workspace_heads(v),
                _ => BTreeSet::new(),
            };
            records.push(Loaded {
                id,
                rec,
                body,
                relations,
                tree,
                targets,
                lost,
                unheld,
                carried,
                heads,
            });
        }
        // A pull request's observed joins and commits are its newest
        // observation's. §FS-revisions.8 item 7 §DF-pr-works-follow-the-newest-observation
        let claims = claims::settle(&mut records);
        Walk {
            store,
            claims,
            reached: vec![false; records.len()],
            records,
            component: BTreeSet::new(),
            rewriters: BTreeSet::new(),
            seeds: BTreeSet::new(),
            states: RefCell::new(BTreeMap::new()),
        }
    }

    /// Walks from the seeds to the fixed point. §FS-trace.9 items 1-2
    pub fn start(&mut self, seeds: &[String]) {
        self.component = seeds.iter().cloned().collect();
        self.seeds = self.component.clone();
        self.reached = vec![false; self.records.len()];
        self.close();
    }

    /// Every entity the cut names: relation endpoints, tree targets and
    /// works. Abbreviations resolve within it. §FS-identifiers.3
    pub fn namespace(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for l in &self.records {
            for r in &l.relations {
                out.insert(r.from.clone());
                out.insert(r.to.clone());
            }
            out.extend(l.targets.iter().cloned());
            out.extend(l.carried.values().flatten().cloned());
            out.extend(l.rec.work.iter().map(ToString::to_string));
        }
        out
    }

    /// The entities one record names: its works, relation endpoints, tree
    /// targets and a disposal's head. §FS-workspace.2 item 3
    pub fn named_by(&self, l: &Loaded<'_>) -> Vec<String> {
        let mut out: Vec<String> = l.rec.work.iter().map(ToString::to_string).collect();
        for r in &l.relations {
            out.push(r.from.clone());
            out.push(r.to.clone());
        }
        out.extend(l.targets.iter().cloned());
        out.extend(l.heads.iter().cloned());
        out.sort();
        out.dedup();
        out
    }

    fn close(&mut self) {
        let seeds: Vec<String> = self.component.iter().cloned().collect();
        ((self.component, self.reached), self.rewriters) = self.reach_and_rewriters(&seeds);
    }

    /// Whether relation `r` is in the answer: both endpoints in the component,
    /// or a rewriter's `rewrites` of an entity in it. §FS-trace.9 item 1
    /// §DF-works-are-not-crossed §DF-rewriter-is-not-a-producer
    pub fn admits_relation(&self, r: &Rel) -> bool {
        let inside = |e: &String| self.component.contains(e);
        (inside(&r.from) && inside(&r.to))
            || (r.ty == "rewrites" && self.rewriters.contains(&r.from) && inside(&r.to))
    }

    /// The component and reached records of a walk from `seeds`, leaving
    /// this walk's own unchanged. A record whose bundle carries a seed is
    /// reached, but carriage never grows the component. The walk never passes
    /// through a work into another work: the query's works are those it
    /// reaches without passing through one, and no other work joins after.
    /// §FS-trace.9 items 1-2 §DF-bundle-carries §DF-works-are-not-crossed
    /// A record whose id is a seed is reached even when it names no entity,
    /// as when its tree is erased; no relation names a record, so it never
    /// grows the component. §FS-trace.10 item 4 §DF-queried-record-is-reached
    pub fn reach(&self, seeds: &[String]) -> (BTreeSet<String>, Vec<bool>) {
        self.reach_and_rewriters(seeds).0
    }

    /// [`Walk::reach`], with the works that rewrote an entity the query
    /// reached before any work: each is the rewriter, not a work of the query,
    /// so it stays out of the component and the walk goes on from it to
    /// nothing. §FS-trace.9 item 1 §DF-rewriter-is-not-a-producer
    fn reach_and_rewriters(
        &self,
        seeds: &[String],
    ) -> ((BTreeSet<String>, Vec<bool>), BTreeSet<String>) {
        let work = |e: &str| node_kind(e) == Some("work");
        // The far end is the work that rewrote the near one.
        let rewriter =
            |r: &Rel, near: &str, far: &str| work(far) && r.ty == "rewrites" && r.to == near;
        // A commit never enters a pull request that carries it, nor a work
        // one whose block names it. §FS-trace.9 item 1
        // §DF-pr-commit-is-entered-from-the-pr §DF-a-block-join-is-entered-from-the-pr
        let into_pr = claims::only_from_pr;
        let mut component: BTreeSet<String> = seeds.iter().cloned().collect();
        self.grow(&mut component, |r, near, far| {
            !(work(near) || rewriter(r, near, far) || into_pr(r, near))
        });
        let rewriters: BTreeSet<String> = self
            .records
            .iter()
            .flat_map(|l| &l.relations)
            .filter(|r| r.ty == "rewrites" && work(&r.from) && !work(&r.to))
            .filter(|r| component.contains(&r.to) && !component.contains(&r.from))
            .map(|r| r.from.clone())
            .collect();
        self.grow(&mut component, |r, near, far| {
            !(work(far) || into_pr(r, near))
        });
        // A relation reaches its record only inside the component: one into a
        // work the walk did not enter is not followed. §DF-works-are-not-crossed
        let mut reached: Vec<bool> = self
            .records
            .iter()
            .map(|l| {
                let inside = |e: &String| component.contains(e);
                l.carried.values().flatten().any(|c| seeds.contains(c))
                    || seeds.contains(&l.id.to_string())
                    || l.relations.iter().any(|r| inside(&r.from) && inside(&r.to))
                    || l.rec.work.iter().any(|w| inside(&w.to_string()))
                    || l.targets.iter().any(inside)
                    || l.lost.iter().any(inside)
                    || l.unheld.iter().any(inside)
            })
            .collect();
        // Each revision's oldest holder is reached; it adds nothing to the
        // component. §FS-trace.9 item 2 §DF-oldest-holder
        for c in &component {
            if let Some(i) = self.oldest_holder(c) {
                reached[i] = true;
            }
        }
        ((component, reached), rewriters)
    }

    /// Adds the far endpoint of every relation whose near endpoint is in the
    /// component and that `follows` from near to far, until nothing changes.
    /// §FS-trace.9 item 1
    fn grow(&self, component: &mut BTreeSet<String>, follows: impl Fn(&Rel, &str, &str) -> bool) {
        loop {
            let mut add = Vec::new();
            for r in self.records.iter().flat_map(|l| &l.relations) {
                for (near, far) in [(&r.from, &r.to), (&r.to, &r.from)] {
                    if component.contains(near) && !component.contains(far) && follows(r, near, far)
                    {
                        add.push(far.clone());
                    }
                }
            }
            if add.is_empty() {
                return;
            }
            component.extend(add);
        }
    }

    /// The index of the oldest record of the cut that holds revision `rev`:
    /// a top-level directory of its tree, or a held item's `carries`.
    /// §FS-trace.9 item 2 §DF-oldest-holder
    fn oldest_holder(&self, rev: &str) -> Option<usize> {
        if node_kind(rev) != Some("revision") {
            return None;
        }
        self.records
            .iter()
            .position(|l| l.targets.contains(rev) || l.carried.values().any(|cs| cs.contains(rev)))
    }

    /// The reached records, oldest first.
    pub fn reached(&self) -> impl Iterator<Item = &Loaded<'a>> {
        self.records
            .iter()
            .zip(&self.reached)
            .filter(|(_, r)| **r)
            .map(|(l, _)| l)
    }

    pub fn reached_any(&self) -> bool {
        self.reached.iter().any(|r| *r)
    }

    /// Whether a row naming `subject` belongs to the answer. §FS-trace.9 item 3
    fn admits(&self, row: &Value) -> bool {
        match row.get("subject").and_then(Value::as_str) {
            Some(s) => self.component.contains(s),
            None => true,
        }
    }

    /// The tree entries of a reached record that belong to the answer: those
    /// whose target is in the component or carries a seed or a revision whose
    /// oldest holder the record is, or that name no entity. §FS-trace.9 item 3
    /// §DF-bundle-carries §DF-oldest-holder
    pub fn entries<'b>(&self, l: &'b Loaded<'_>) -> Vec<&'b Entry> {
        let holds = |c: &String| {
            self.component.contains(c)
                && self
                    .oldest_holder(c)
                    .is_some_and(|i| self.records[i].id == l.id)
        };
        let carries_seed = |t: &str| {
            l.carried
                .get(t)
                .is_some_and(|cs| cs.iter().any(|c| self.seeds.contains(c) || holds(c)))
        };
        l.tree
            .iter()
            .flat_map(|t| t.entries.iter())
            .filter(|e| match top_level(&e.path) {
                Some(t) if names_entity(&t) => self.component.contains(&t) || carries_seed(&t),
                _ => true,
            })
            .collect()
    }

    /// `present`, `erased`, `corrupt` (held bytes that do not hash to the
    /// id) or `missing`, read once per object. §FS-trace.9 item 5
    /// §DF-corrupt-is-not-missing
    pub fn state(&self, o: &ObjectId) -> &'static str {
        if let Some(s) = self.states.borrow().get(o) {
            return s;
        }
        let Some(store) = self.store else {
            return "missing";
        };
        let erased = store
            .erasures()
            .map(|e| e.targets.contains(o))
            .unwrap_or(false);
        let s = if erased {
            "erased"
        } else {
            match objects::check(&store.vault, o) {
                Ok(()) => "present",
                Err(("object_mismatch", _)) => "corrupt",
                Err(_) => "missing",
            }
        };
        self.states.borrow_mut().insert(o.clone(), s);
        s
    }

    /// The gap object `o` of record `l` leaves when its bytes are erased,
    /// missing or corrupt, else `None`. §FS-trace.9 item 7 §FS-restore.5
    pub fn object_gap(&self, l: &Loaded<'_>, o: &ObjectId) -> Option<Value> {
        let ev = evidence(Some(l.id), Some(o), Value::Null);
        match self.state(o) {
            "present" => None,
            "erased" => Some(gap(&o.to_string(), "erased", "erased", ev)),
            "corrupt" => Some(corrupt_gap(o, ev)),
            _ => Some(gap(
                &o.to_string(),
                "missing_required",
                "the bytes are missing",
                ev,
            )),
        }
    }

    /// A record's own objects: its policy, tree and body.
    /// §FS-trace.9 item 7 §DF-queried-record-is-reached
    pub fn own_objects<'b>(l: &'b Loaded<'_>) -> impl Iterator<Item = &'b ObjectId> {
        [&l.rec.policy, &l.rec.tree, &l.rec.body]
            .into_iter()
            .flatten()
    }

    /// The works the answer reaches: works of the component that a reached
    /// record names, sorted. A queried work nothing retains is not one.
    pub fn works(&self) -> Vec<String> {
        self.works_in(&self.component, &self.reached)
    }

    /// The works of `component` that a record in `reached` names, sorted.
    pub fn works_in(&self, component: &BTreeSet<String>, reached: &[bool]) -> Vec<String> {
        let named: BTreeSet<String> = self
            .records
            .iter()
            .zip(reached)
            .filter(|(_, r)| **r)
            .flat_map(|(l, _)| self.named_by(l))
            .collect();
        component
            .iter()
            .filter(|c| node_kind(c) == Some("work") && named.contains(*c))
            .cloned()
            .collect()
    }

    /// The policy retained by the newest reached record that names one of
    /// `works` and has a policy, parsed. §FS-trace.9 item 6
    pub fn policy(&self, works: &[String]) -> Option<(&Loaded<'a>, Value)> {
        let l = self
            .reached()
            .filter(|l| l.rec.policy.is_some())
            .filter(|l| l.rec.work.iter().any(|w| works.contains(&w.to_string())))
            .last()?;
        let bytes = self.store?.object(l.rec.policy.as_ref()?).ok()?;
        Some((l, canonical::parse(&bytes).ok()?))
    }
}

/// The links policy the PR block follows. §FS-trace.7
#[derive(Clone, Copy, Debug)]
pub struct Links {
    pub pr_description: bool,
    pub pr_models: bool,
    pub pr_cost: bool,
}

/// The computed answer: its JSON projection and what the renderings need.
pub struct Answer {
    pub value: Value,
    pub status: &'static str,
    pub works: Vec<String>,
    pub links: Links,
    /// Every revision that `lands` in the answer, in selector order.
    /// §FS-trace.7 item 2 §DF-every-landed-revision-is-named
    pub landed: Vec<String>,
}

/// Sorts rows by their key, `null` before any value, then by canonical row
/// bytes; identical rows collapse. §FS-trace.5
fn sort_rows(rows: &mut Vec<Value>, key: &[&[&str]]) {
    let k = |row: &Value| -> Vec<Option<String>> {
        key.iter()
            .map(|path| {
                let mut v = row;
                for p in *path {
                    v = v.get(*p).unwrap_or(&Value::Null);
                }
                match v {
                    Value::Null => None,
                    Value::String(s) => Some(s.clone()),
                    other => Some(canonical::to_line(other).unwrap_or_default()),
                }
            })
            .collect()
    };
    let bytes = |row: &Value| canonical::to_bytes(row).unwrap_or_default();
    rows.sort_by(|a, b| match k(a).cmp(&k(b)) {
        Ordering::Equal => bytes(a).cmp(&bytes(b)),
        o => o,
    });
    rows.dedup();
}

fn field(row: &Value, k: &str) -> Value {
    row.get(k).cloned().unwrap_or(Value::Null)
}

fn shaped(row: &Value, keys: &[&str], ev: Value) -> Value {
    let mut m = Map::new();
    for k in keys {
        m.insert((*k).to_string(), field(row, k));
    }
    m.insert("evidence".into(), ev);
    Value::Object(m)
}

/// Computes the answer of a walk. `head` is the cut, `erasure_head` the
/// newest erasure record up to `HEAD`, `scope` the chain's scope id; an
/// unqualified query that reached nothing discloses none of them.
/// §FS-trace.2 §FS-trace.5 §FS-trace.9
pub fn answer(
    w: &Walk<'_>,
    q: &Query,
    head: Option<&RecordId>,
    erasure_head: Option<&RecordId>,
    scope: Option<&str>,
    qualified: bool,
) -> Answer {
    let mut relations: BTreeMap<String, Value> = BTreeMap::new();
    let mut coverage: Vec<Value> = q.coverage.clone();
    let mut gaps: Vec<Value> = q.gaps.clone();
    let mut model_rows: BTreeMap<String, (usize, Vec<Value>)> = BTreeMap::new();
    let mut reviews: Vec<Value> = Vec::new();
    let mut candidates: Vec<Value> = Vec::new();
    let mut artifacts = artifacts::Artifacts::default();
    let mut attributes: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    // Coverage rows per (subject, source), with the record that observed them.
    let mut observed: BTreeMap<(String, String), (usize, Vec<Value>)> = BTreeMap::new();
    let mut retired: Vec<(String, usize, &Loaded<'_>)> = Vec::new();
    let mut launches: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut served = served::Served::default();
    let mut held = rewritten::Held::default();
    let mut empty = named::Empty::default();
    let mut seen_gaps: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut push_gap = |gaps: &mut Vec<Value>, g: Value| {
        let key = (
            g["subject"].as_str().unwrap_or_default().to_string(),
            g["code"].as_str().unwrap_or_default().to_string(),
            g["detail"].as_str().unwrap_or_default().to_string(),
        );
        if seen_gaps.insert(key) {
            gaps.push(g);
        }
    };

    for (i, l) in w.records.iter().enumerate() {
        if !w.reached[i] {
            continue;
        }
        for r in &l.relations {
            // One into a work the walk did not enter is not in the answer.
            // §FS-trace.9 item 1 §DF-works-are-not-crossed
            if !w.admits_relation(r) {
                continue;
            }
            relations.entry(r.id.clone()).or_insert_with(|| {
                json!({"id": r.id, "from": r.from, "to": r.to, "type": r.ty,
                       "basis": r.basis, "evidence": l.fill(Some(&r.written))})
            });
        }
        // The record's own objects: a missing, corrupt or erased one is a
        // gap. §FS-trace.9 item 7
        let entries = w.entries(l);
        let needed = Walk::own_objects(l).chain(entries.iter().filter_map(|e| e.object.as_ref()));
        for g in needed.filter_map(|o| w.object_gap(l, o)) {
            push_gap(&mut gaps, g);
        }
        artifacts.add(i, w, l);
        // An invocation record held with other bytes before. §DF-held-record-is-not-rewritten
        for g in held.read(i, w, l, &entries) {
            push_gap(&mut gaps, g);
        }
        empty.read(&entries);
        let Body::Ok(body) = &l.body else {
            continue;
        };
        for row in body
            .get("coverage")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let state = row.get("state").and_then(Value::as_str).unwrap_or_default();
            if STATES.contains(&state) && w.admits(row) {
                let keys = ["subject", "profile", "source", "state", "reason"];
                let key = (
                    field(row, "subject").to_string(),
                    field(row, "source").to_string(),
                );
                // A newer record's rows replace an older one's. §FS-trace.9 item 3
                let slot = observed.entry(key).or_insert((i, Vec::new()));
                if slot.0 != i {
                    *slot = (i, Vec::new());
                }
                slot.1.push(shaped(row, &keys, l.fill(row.get("evidence"))));
            }
        }
        if let Some(Value::Object(a)) = body.get("details").and_then(|d| d.get("attributes")) {
            for (id, attrs) in a {
                if let (true, Value::Object(m)) = (w.component.contains(id), attrs) {
                    let slot = attributes.entry(id.clone()).or_default();
                    merge_attributes(slot, m);
                }
            }
        }
        // A bind record is one launch of its work. §FS-begin.1 item 3
        if l.rec.kind == Kind::Bind {
            let d = body.get("details");
            let field = |k: &str| d.and_then(|d| d.get(k)).cloned().unwrap_or(Value::Null);
            let launch = json!({"record": l.id.to_string(), "repository": field("repository"),
                                "root": field("root"), "worktree": field("worktree")});
            for wk in l.rec.work.iter().map(ToString::to_string) {
                if w.component.contains(&wk) {
                    launches.entry(wk).or_default().push(launch.clone());
                }
            }
        }
        served.read(w, l);
        for row in l.details("models") {
            // A newer capture of a root replaces its older rows; an older row
            // names its root as `subject`. §FS-coverage.6 item 4
            // §DF-models-from-accounting §DF-model-row-names-its-run
            let root = row.get("root").or_else(|| row.get("subject"));
            let root = root.and_then(Value::as_str);
            if root.is_some_and(|r| !w.component.contains(r)) {
                continue;
            }
            let root = root.map_or(l.id.to_string(), String::from);
            // Rows read after a rewrite are not the root's. §DF-held-record-is-not-rewritten
            if held.after_rewrite(&root, i) {
                continue;
            }
            let slot = model_rows.entry(root).or_insert((i, Vec::new()));
            if slot.0 != i {
                *slot = (i, Vec::new());
            }
            let keys = [
                "subject",
                "model",
                "harness",
                "role",
                "invocations",
                "source_unit",
                "known_micro_usd",
                "unknown_count",
            ];
            let mut m = shaped(row, &keys, l.fill(row.get("evidence")));
            for k in ["prompts", "transcripts"] {
                let refs = row.get(k).filter(|v| v.is_array()).cloned();
                m[k] = refs.unwrap_or_else(|| json!([]));
            }
            slot.1.push(m);
        }
        // A review row answers for the commit it reviewed. §FS-trace.5
        let reviewed = |r: &&Value| {
            r["reviewed_oid"]
                .as_str()
                .is_none_or(|o| w.component.contains(o))
        };
        for row in l.details("reviews").into_iter().filter(reviewed) {
            let keys = ["review_id", "reviewed_oid", "verdict", "landed_oid"];
            reviews.push(shaped(row, &keys, l.fill(row.get("evidence"))));
        }
        for row in l.details("candidates").into_iter().filter(|r| w.admits(r)) {
            let keys = ["kind", "id", "reason"];
            candidates.push(shaped(row, &keys, l.fill(row.get("evidence"))));
        }
        // A durable loss reached through a lost target or the record's work.
        // §FS-trace.9 item 7 §FS-workspace.3
        let by_work = l
            .rec
            .work
            .iter()
            .any(|w2| w.component.contains(&w2.to_string()));
        let reason = body["details"]["reason"].as_str().unwrap_or_default();
        for t in l
            .lost
            .iter()
            .filter(|t| by_work || w.component.contains(*t))
        {
            push_gap(&mut gaps, gap(t, "loss", reason, l.own_evidence()));
        }
        for root in l.details("retired").into_iter().filter_map(Value::as_str) {
            if w.component.contains(root) {
                retired.push((root.to_string(), i, l));
            }
        }
    }
    coverage.extend(observed.into_values().flat_map(|(_, rows)| rows));
    // A session held as no bytes. §DF-held-transcript-is-judged
    empty.apply(&mut coverage);
    let mut models: Vec<Value> = model_rows.into_values().flat_map(|(_, r)| r).collect();
    // Each row names the model that served it. §FS-sources.8 §DF-served-models
    served.apply(&mut models);
    // A session the accounting names is graded even if no capture holds it.
    // §FS-trace.9 item 6 §DF-named-session-is-graded
    let unkept = named::unkept(&models, &coverage);
    coverage.extend(unkept);
    // Each work's launches, in chain order. §FS-trace.9 item 3
    for (wk, list) in launches {
        let slot = attributes.entry(wk).or_default();
        slot.insert("launches".into(), Value::Array(list));
    }
    let relations: Vec<Value> = relations.into_values().collect();
    let rel = |r: &Value, k: &str| r[k].as_str().unwrap_or_default().to_string();

    // A review row keeps the reviewed oid apart from the landed one; with no
    // landed oid of its own it takes the one revision that lands. §FS-trace.5
    let landed: BTreeSet<String> = relations
        .iter()
        .filter(|r| rel(r, "type") == "lands" && node_kind(&rel(r, "from")) == Some("revision"))
        .map(|r| rel(r, "from"))
        .collect();
    for r in &mut reviews {
        if r["landed_oid"].is_null() && landed.len() == 1 {
            r["landed_oid"] = json!(landed.iter().next());
        }
        if r["reviewed_oid"].is_null() {
            let subject = r["review_id"].as_str().unwrap_or("review").to_string();
            let ev = r["evidence"].clone();
            push_gap(
                &mut gaps,
                gap(
                    &subject,
                    "no_target",
                    "the review names no reviewed oid",
                    ev,
                ),
            );
        }
    }

    // Requirements come from each work's retained policy, whose scope tables
    // nest under `scope`. §FS-trace.9 item 6
    let works = w.works();
    let held = coverage.len();
    // A produced revision no superseded row names is a head: approval of its
    // predecessor never transfers, so `reviewed-code` grades it on its own.
    // §FS-trace.9 item 6 §FS-revisions.1 item 2
    let named_by = |source: &str| -> BTreeSet<&str> {
        coverage[..held]
            .iter()
            .filter(|r| r["source"] == source)
            .filter_map(|r| r["subject"].as_str())
            .collect()
    };
    let owned = |source: &str| -> BTreeSet<String> {
        named_by(source).into_iter().map(String::from).collect()
    };
    let (produced, superseded) = (owned("produced-code"), owned("superseded-code"));
    let mut heads: Vec<String> = produced.difference(&superseded).cloned().collect();
    // A pull request's head is a head of every work it is part-of, held or
    // not, superseded or not. §FS-trace.9 item 6 §DF-pr-head-is-a-head
    let pr_heads = heads::of_prs(&relations, &attributes);
    let unbound: Vec<String> = pr_heads
        .keys()
        .filter(|h| !heads.contains(h))
        .cloned()
        .collect();
    heads.extend(unbound);
    // Each entry of `through` is a group of revisions that covers its key once
    // every one of them is covered.
    let mut through: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    // A revision that lands a pull request is the forge's copy of that pull
    // request's head, so its review is graded through the head it merged
    // from. §FS-trace.9 item 6 §DF-landed-copy-is-graded-through-its-head

    // A commit part-of a pull request is below its head, whose review saw it.
    // §DF-pr-commits-are-part-of-it
    let in_pr = |r: &&Value| {
        rel(r, "type") == "lands"
            || (rel(r, "type") == "part-of"
                && node_kind(&rel(r, "from")) == Some("revision")
                && node_kind(&rel(r, "to")) == Some("pr"))
    };
    for r in relations.iter().filter(in_pr) {
        let (from, pr) = (rel(r, "from"), rel(r, "to"));
        let head = attributes.get(&pr).and_then(|a| a.get("head_oid"));
        if let (Some((format, _)), Some(oid)) =
            (from.rsplit_once(':'), head.and_then(Value::as_str))
        {
            let head = format!("{format}:{oid}");
            through.entry(from).or_default().push(vec![head]);
        }
    }
    // A revision that lands a work copies that work's code, so it is graded
    // through every head part-of the work other than the copies that land it.
    // §FS-trace.9 item 6 §DF-work-landing-is-graded-through-its-heads
    for r in relations.iter().filter(|r| rel(r, "type") == "lands") {
        let (from, work) = (rel(r, "from"), rel(r, "to"));
        if node_kind(&work) != Some("work") {
            continue;
        }
        let lands_work = |c: &str| {
            relations
                .iter()
                .any(|x| rel(x, "type") == "lands" && rel(x, "from") == c && rel(x, "to") == work)
        };
        // The work's heads are those part-of it and its pull requests'.
        // §DF-pr-head-is-a-head
        let mut group: BTreeSet<String> = relations
            .iter()
            .filter(|x| rel(x, "type") == "part-of" && rel(x, "to") == work)
            .map(|x| rel(x, "from"))
            .collect();
        group.extend(
            pr_heads
                .iter()
                .filter(|(_, works)| works.contains(&work))
                .map(|(h, _)| h.clone()),
        );
        let group: Vec<String> = group
            .into_iter()
            .filter(|h| heads.contains(h) && !lands_work(h))
            .collect();
        if !group.is_empty() {
            through.entry(from).or_default().push(group);
        }
    }
    // A commit a held bundle carries below its target is part of the code a
    // review of that target saw, so it is graded through that target.
    // §FS-trace.9 item 6 §DF-carried-commit-is-graded-through-its-head
    for l in w.reached() {
        for (target, carried) in &l.carried {
            for c in carried {
                through
                    .entry(c.clone())
                    .or_default()
                    .push(vec![target.clone()]);
            }
        }
    }
    // A sibling's subject is graded under the sibling's policy alone, so its
    // gaps never cite this work's. §DF-each-work-is-graded-on-its-own
    let graded = works
        .iter()
        .filter(|wk| w.policy(std::slice::from_ref(*wk)).is_some());
    let owners = parts::owners(&relations, &pr_heads, graded);
    for work in &works {
        let Some((pl, policy)) = w.policy(std::slice::from_ref(work)) else {
            // A work with no policy to be graded by is a gap, never skipped:
            // a declare's work array records nothing. §FS-trace.9 item 6
            // §DF-each-work-is-graded-on-its-own §DF-a-work-is-recorded-by-a-policy
            let binding = w.reached().filter(|l| l.rec.records(work)).last();
            let g = match binding {
                None => gap(
                    work,
                    "work_unrecorded",
                    "no retained bind, capture or loss names the work in its work \
                     array, so nothing this scope bound says what it requires",
                    Value::Null,
                ),
                Some(l) => gap(
                    work,
                    "missing_required",
                    "the policy retained for the work cannot be read, so nothing \
                     says what it requires",
                    evidence(Some(l.id), l.rec.policy.as_ref(), Value::Null),
                ),
            };
            push_gap(&mut gaps, g);
            continue;
        };
        // The rows of its own parts and heads are the work's: a sibling
        // work's never stand in for them. §DF-each-work-is-graded-on-its-own
        let own = &owners[work];
        let theirs = |x: &str| !own.contains(x) && owners.values().any(|o| o.contains(x));
        let required = &policy["scope"]["coverage"];
        let profile = required["profile"].clone();
        let require: Vec<String> = required
            .get("require")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_string))
            .collect();
        // With no producer source enrolled, nothing can say how code was
        // produced. §FS-trace.9 item 6 §FS-scope-file.2
        let sources = &policy["scope"]["sources"];
        let producer = sources["rhei"].as_bool() == Some(true)
            || sources["agents"].as_array().is_some_and(|a| !a.is_empty());
        if !producer {
            let ev = evidence(Some(pl.id), pl.rec.policy.as_ref(), Value::Null);
            coverage.push(json!({
                "subject": work, "profile": profile, "source": "producer-sources",
                "state": "not_enrolled", "reason": "the policy enrolls no producer source",
                "evidence": ev,
            }));
            let d = "required source producer-sources is not_enrolled";
            push_gap(&mut gaps, gap(work, "missing_required", d, ev));
        }
        for s in require {
            let ev = evidence(Some(pl.id), pl.rec.policy.as_ref(), Value::Null);
            // Each subject a retained row names is graded on its own rows;
            // with none, the work is the subject. §FS-trace.9 item 6
            let mut subjects: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
            for r in coverage[..held]
                .iter()
                .filter(|r| r["source"] == s.as_str())
            {
                let subject = r["subject"].as_str().unwrap_or(work);
                let state = r["state"].as_str().unwrap_or_default();
                subjects.entry(subject).or_default().push(state);
            }
            if s == "reviewed-code" {
                for h in &heads {
                    subjects.entry(h).or_default();
                }
            }
            let named = subjects.keys().any(|s| own.contains(*s));
            let covers = |st: &[&str]| {
                st.iter()
                    .any(|t| matches!(*t, "present" | "not_applicable"))
            };
            let via_head = |subject: &str| {
                s == "reviewed-code"
                    && through.get(subject).into_iter().flatten().any(|g| {
                        g.iter()
                            .all(|h| subjects.get(h.as_str()).is_some_and(|st| covers(st)))
                    })
            };
            let graded: Vec<(String, Option<String>)> = subjects
                .iter()
                .filter(|(subject, st)| !covers(st) && !via_head(subject) && !theirs(subject))
                .map(|(subject, st)| (subject.to_string(), st.first().map(|t| t.to_string())))
                .collect();
            let mut uncovered: Vec<(String, String)> = Vec::new();
            for (subject, state) in graded {
                // A head no review row names gets its own gap row.
                let unseen =
                    |r: &Value| r["subject"] != subject.as_str() || r["source"] != s.as_str();
                if state.is_none() && coverage.iter().all(unseen) {
                    let reason = match produced.contains(&subject) {
                        true => "no retained review of this produced revision",
                        false => "no retained review of this pull request head",
                    };
                    coverage.push(json!({
                        "subject": subject, "profile": profile, "source": s, "state": "gap",
                        "reason": reason, "evidence": ev,
                    }));
                }
                uncovered.push((subject, state.unwrap_or_else(|| "gap".into())));
            }
            if !named {
                coverage.push(json!({
                    "subject": work, "profile": profile, "source": s, "state": "gap",
                    "reason": "no retained observation covers it", "evidence": ev,
                }));
                uncovered.push((work.to_string(), "gap".to_string()));
            }
            for (subject, state) in uncovered {
                let code = match state.as_str() {
                    "erased" => "erased",
                    "unsupported" => "unsupported",
                    _ if s == "reviewed-code" => "review_absent",
                    _ => "missing_required",
                };
                let detail = format!("required source {s} is {state}");
                push_gap(&mut gaps, gap(&subject, code, &detail, ev.clone()));
            }
        }
    }

    // A merged pull request with no or an undetermined landing, or a closed
    // one whose work no pull request landed. §FS-trace.9 item 7
    // §DF-abandoned-work §DF-landing-without-base
    let lands = |pr: &str| {
        relations
            .iter()
            .any(|r| rel(r, "type") == "lands" && rel(r, "to") == pr)
    };
    let works_of = |pr: &str| -> BTreeSet<String> {
        relations
            .iter()
            .filter(|r| rel(r, "type") == "part-of" && rel(r, "from") == pr)
            .map(|r| rel(r, "to"))
            .collect()
    };
    for (id, a) in &attributes {
        if node_kind(id) != Some("pr") {
            continue;
        }
        let state = a.get("state").and_then(Value::as_str);
        let merged = state == Some("merged") || a.get("merged") == Some(&Value::Bool(true));
        let landed = lands(id);
        let d = if merged && !landed {
            "the pull request merged and no landing revision is retained"
        } else if merged && !a.get("merge_style").is_some_and(Value::is_string) {
            "merge_style is null: the landing of commits other than the merge commit is undetermined"
        } else if !merged && !landed && state == Some("closed") {
            let mine = works_of(id);
            let landed = attributes
                .keys()
                .any(|o| node_kind(o) == Some("pr") && lands(o) && !works_of(o).is_disjoint(&mine));
            if landed {
                continue;
            }
            "the pull request closed and no landing of its work is retained"
        } else {
            continue;
        };
        push_gap(&mut gaps, gap(id, "no_landing_observed", d, Value::Null));
    }

    // A block line that joins nothing, or commits a keep could not list, is
    // named on its pull request. §FS-revisions.8 item 7
    // §DF-pr-works-follow-the-newest-observation §DF-unlisted-commits-are-a-gap
    for c in w.claims.iter().filter(|c| w.component.contains(&c.pr)) {
        let ev = evidence(Some(&c.record), c.object.as_ref(), json!("pull.json"));
        push_gap(&mut gaps, gap(&c.pr, c.code, &c.detail, ev));
    }

    // A line's editor needs a recorded or observed authored relation.
    // §FS-coverage.5
    let blamed = q.blamed();
    for rev in &blamed {
        let known = relations.iter().any(|r| {
            rel(r, "type") == "authored"
                && &rel(r, "to") == rev
                && matches!(rel(r, "basis").as_str(), "recorded" | "observed")
        });
        if !known {
            let d = "no recorded or observed authored relation";
            push_gap(&mut gaps, gap(rev, "editor_unavailable", d, Value::Null));
        }
    }

    // A retired root with no later capture. §FS-workspace.5 item 1
    for (root, at, l) in &retired {
        let later = w.records.iter().skip(at + 1).any(|o| {
            o.rec.kind == Kind::Capture
                && (o.targets.contains(root)
                    || o.relations.iter().any(|r| &r.from == root || &r.to == root))
        });
        if !later {
            let d = "retired after its last capture; later edits stay in ephor's archive";
            let ev = evidence(Some(l.id), l.rec.body.as_ref(), Value::Null);
            push_gap(&mut gaps, gap(root, "retired_plan_unindexed_phase1", d, ev));
        }
    }

    // Anything held is an answer: a reached record without a work is
    // partial, and only a query nothing held matches is no_record.
    // §FS-trace.9 item 7 §FS-trace.9 item 8 §DF-held-is-an-answer
    let reached_any = w.reached_any();
    // A line query grades each blamed revision by its own walk. §DF-line-blame-runs
    let graded: Vec<(String, bool, bool)> = match blamed.as_slice() {
        [] => vec![(q.id.clone(), reached_any, !works.is_empty())],
        [one] => vec![(one.clone(), reached_any, !works.is_empty())],
        many => many
            .iter()
            .map(|rev| {
                let (component, reached) = w.reach(std::slice::from_ref(rev));
                let any = reached.iter().any(|r| *r);
                let work = !w.works_in(&component, &reached).is_empty();
                (rev.clone(), any, work)
            })
            .collect(),
    };
    for (subject, any, work) in graded {
        if !any {
            let d = "no retained record is reached";
            push_gap(&mut gaps, gap(&subject, "cause_unknown", d, Value::Null));
        } else if !work {
            // Reached, not held: an unheld observation holds nothing. §FS-trace.9 item 7
            let d = "the reached records lead to no work";
            push_gap(&mut gaps, gap(&subject, "work_unknown", d, Value::Null));
        }
    }
    let status = if !reached_any {
        "no_record"
    } else if gaps.is_empty() {
        "complete"
    } else {
        "partial"
    };

    let mut nodes: Vec<Value> = w
        .component
        .iter()
        .chain(&w.rewriters)
        .filter_map(|id| {
            let kind = node_kind(id)?;
            let attrs = attributes.get(id).cloned().unwrap_or_default();
            Some(json!({"id": id, "kind": kind, "attributes": attrs}))
        })
        .collect();
    let mut relations = relations;
    let mut artifacts: Vec<Value> = artifacts.rows();
    sort_rows(&mut nodes, &[&["id"]]);
    sort_rows(
        &mut relations,
        &[&["from"], &["type"], &["to"], &["basis"], &["id"]],
    );
    sort_rows(&mut coverage, &[&["subject"], &["source"]]);
    sort_rows(&mut gaps, &[&["subject"], &["code"], &["detail"]]);
    sort_rows(
        &mut models,
        &[
            &["role"],
            &["model"],
            &["harness"],
            &["source_unit"],
            &["subject"],
        ],
    );
    sort_rows(
        &mut reviews,
        &[&["review_id"], &["reviewed_oid"], &["evidence", "record"]],
    );
    sort_rows(&mut artifacts, &[&["path"], &["kind"], &["object"]]);
    sort_rows(&mut candidates, &[&["kind"], &["id"]]);

    let disclose = qualified || reached_any;
    let links = links(w, &works);
    let value = json!({
        "artifacts": artifacts,
        "candidates": candidates,
        "coverage": coverage,
        "erasure_head": if disclose { erasure_head.map(ToString::to_string) } else { None },
        "gaps": gaps,
        "head": if disclose { head.map(ToString::to_string) } else { None },
        "models": models,
        "nodes": nodes,
        "projection": PROJECTION,
        "query": q.to_value(),
        "relations": relations,
        "reviews": reviews,
        "schema": SCHEMA,
        "scope": if disclose { scope } else { None },
        "status": status,
    });
    Answer {
        value,
        status,
        works,
        links,
        landed: landed.into_iter().collect(),
    }
}

/// The retained `[links]` policy, the policy object's `scope.links`: both
/// carriers on and models and cost off unless a retained policy says
/// otherwise. §FS-scope-file.1 §FS-scope-file.2 item 4 §FS-trace.7 item 3
fn links(w: &Walk<'_>, works: &[String]) -> Links {
    let policy = w.policy(works).map(|(_, p)| p);
    let flag = |k: &str, default: bool| {
        policy
            .as_ref()
            .and_then(|p| p.get("scope"))
            .and_then(|s| s.get("links"))
            .and_then(|l| l.get(k))
            .and_then(Value::as_bool)
            .unwrap_or(default)
    };
    Links {
        pr_description: flag("pr_description", true),
        pr_models: flag("pr_models", false),
        pr_cost: flag("pr_cost", false),
    }
}

/// The newest erasure record of a chain given newest first.
pub fn erasure_head(full: &[(RecordId, Record)]) -> Option<&RecordId> {
    full.iter()
        .find(|(_, r)| matches!(r.kind, Kind::EraseIntent | Kind::EraseComplete))
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_kinds_follow_the_selector_prefix() {
        assert_eq!(node_kind("histor:v1:00"), Some("work"));
        assert_eq!(node_kind("git:sha1:ab"), Some("revision"));
        assert_eq!(node_kind("rhei:o/r/run/x"), Some("run"));
        assert_eq!(node_kind("rhei:o/r/review/t/1"), Some("review"));
        assert_eq!(node_kind("rhei:o/r/invocation/x"), Some("invocation"));
        assert_eq!(node_kind("rhei:o/r/spawn/x"), Some("spawn"));
        assert_eq!(node_kind("rhei:o/r"), Some("root"));
        assert_eq!(node_kind("object:aa"), None);
    }

    #[test]
    fn rows_sort_null_first_then_by_bytes() {
        let mut rows = vec![
            json!({"a": "y", "b": 1}),
            json!({"a": null, "b": 2}),
            json!({"a": "x", "b": 3}),
            json!({"a": "x", "b": 3}),
        ];
        sort_rows(&mut rows, &[&["a"]]);
        assert_eq!(
            rows,
            vec![
                json!({"a": null, "b": 2}),
                json!({"a": "x", "b": 3}),
                json!({"a": "y", "b": 1})
            ]
        );
    }

    #[test]
    fn a_relation_id_ignores_nothing_but_time() {
        let a = relation_id("x", "lands", "y", "declared", &Value::Null);
        assert_eq!(a, relation_id("x", "lands", "y", "declared", &Value::Null));
        assert_ne!(a, relation_id("x", "lands", "y", "observed", &Value::Null));
        assert_eq!(a.len(), 64);
    }
}
