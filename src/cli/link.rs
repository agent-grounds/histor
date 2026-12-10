//! `histor link FROM TO --as TYPE [--repo DIR] [--evidence SELECTOR]`:
//! declare a missing association. §FS-link

use std::path::PathBuf;
use std::time::SystemTime;

use clap::ValueEnum;
use serde_json::{json, Value};

use super::{
    cut, parse_selector, resolve_object, resolve_read, resolve_record, ErrorEnv, Global, Item,
    Outcome, ResultEnv, Status,
};
use crate::git::blame;
use crate::model::ids::WorkId;
use crate::model::selectors::{ForgeKind, Selector};
use crate::store::chain::{self, Draft, Plan};
use crate::store::records::Kind;
use crate::store::{canonical, Error, Store};
use crate::trace::{relation_id, relations_of, Walk};

const OP: &str = "link";

/// The seven relation types; anything else is exit 2. §FS-link item 1
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum RelationType {
    PartOf,
    Authored,
    Lands,
    Rewrites,
    Reviews,
    Supersedes,
    Answers,
}

impl RelationType {
    fn as_str(self) -> &'static str {
        match self {
            RelationType::PartOf => "part-of",
            RelationType::Authored => "authored",
            RelationType::Lands => "lands",
            RelationType::Rewrites => "rewrites",
            RelationType::Reviews => "reviews",
            RelationType::Supersedes => "supersedes",
            RelationType::Answers => "answers",
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct Args {
    /// The entity the relation goes from, as a selector.
    // §FS-cli.8 item 2
    #[arg(value_name = "FROM")]
    pub from: String,
    /// The entity the relation goes to, as a selector.
    #[arg(value_name = "TO")]
    pub to: String,
    /// The relation type.
    #[arg(long = "as", value_enum, value_name = "TYPE")]
    pub relation: RelationType,
    /// A readable checkout that resolves an abbreviated git id.
    #[arg(long, value_name = "DIR")]
    pub repo: Option<PathBuf>,
    /// A record, object or other selector that supports the declaration.
    #[arg(long, value_name = "SELECTOR")]
    pub evidence: Option<String>,
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match link(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

fn invalid(detail: impl Into<String>) -> ErrorEnv {
    ErrorEnv::new(OP, "selector_invalid", detail)
}

/// One endpoint, resolved to exactly one entity's canonical selector. A git
/// id is full or resolves in `--repo`, and forty digits without a format
/// name a retained id they begin before a SHA-1 oid; a work, or a rhei
/// root, run or review, is one a record of the scope names in the namespace (a run or review also
/// through its root); an abbreviation or a host-less forge id resolves among the retained
/// ids; any other id is its producer's name. §FS-link item 2
/// §DF-link-endpoints §DF-link-git-without-format
fn endpoint(s: &str, repo: Option<&PathBuf>, w: &Walk<'_>) -> Result<String, ErrorEnv> {
    let sel = parse_selector(OP, s)?;
    let ns = w.namespace();
    let unique = |want: &dyn Fn(&str) -> bool, what: &str| -> Result<String, ErrorEnv> {
        let hits: Vec<String> = ns.iter().filter(|x| want(x)).cloned().collect();
        match hits.len() {
            1 => Ok(hits[0].clone()),
            0 => Err(invalid(format!("{s}: {what}"))),
            _ => Err(
                ErrorEnv::new(OP, "selector_ambiguous", format!("{s} matches several ids"))
                    .with_candidates(hits),
            ),
        }
    };
    match &sel {
        Selector::Record(_)
        | Selector::Object(_)
        | Selector::Line { .. }
        | Selector::Workspace(_) => Err(invalid(format!(
            "{s}: a relation joins entities, not {}",
            sel.kind()
        ))),
        Selector::Work(work) => {
            // Recorded by a bind, capture or loss, never by a trailer, a block
            // or a declaration alone. §FS-link item 2 §DF-a-work-is-recorded-by-a-policy
            let work = work.to_string();
            if w.records.iter().any(|l| l.rec.records(&work)) {
                Ok(work)
            } else {
                Err(invalid(format!("{s}: the scope has recorded no such work")))
            }
        }
        Selector::Rhei { origin, root, sub } => {
            let id = sel.to_string();
            let root_id = Selector::Rhei {
                origin: origin.clone(),
                root: root.clone(),
                sub: None,
            }
            .to_string();
            if ns.contains(&id) || (sub.is_some() && ns.contains(&root_id)) {
                Ok(id)
            } else {
                Err(invalid(format!(
                    "{s}: the scope has recorded no such rhei root"
                )))
            }
        }
        Selector::Git { .. } | Selector::BareHex(_) => {
            let (format, hex) = match &sel {
                Selector::Git { format, hex } => (format.map(|f| f.name()), hex.clone()),
                Selector::BareHex(h) => (None, h.clone()),
                _ => unreachable!(),
            };
            if let Some(dir) = repo {
                let (oid, f) = blame::resolve(dir, &hex)
                    .map_err(|_| invalid(format!("{s}: no such revision in --repo")))?;
                return Ok(format!("git:{f}:{oid}"));
            }
            if let Selector::BareHex(_) = sel {
                return Err(invalid(format!(
                    "bare hex names a git revision only with --repo; write git:{hex}"
                )));
            }
            let named = |x: &str| {
                x.strip_prefix("git:")
                    .and_then(|r| r.split_once(':'))
                    .is_some_and(|(f, h)| format.is_none_or(|w| w == f) && h.starts_with(&hex))
            };
            match (format, hex.len()) {
                (Some("sha1"), 40) => Ok(format!("git:sha1:{hex}")),
                (Some("sha256"), 64) | (None, 64) => Ok(format!("git:sha256:{hex}")),
                // Forty digits may abbreviate a held SHA-256 id; only those
                // that name none are a SHA-1 oid. §FS-link item 2
                (None, 40) if !ns.iter().any(|x| named(x)) => Ok(format!("git:sha1:{hex}")),
                _ => unique(
                    &named,
                    "a git id is a full oid or resolves uniquely in --repo",
                ),
            }
        }
        Selector::Forge {
            kind,
            host: None,
            repo,
            number,
        } => {
            let prefix = match kind {
                ForgeKind::Pr => "pr:",
                ForgeKind::Issue => "issue:",
            };
            let tail = match repo {
                Some((o, r)) => format!("/{o}/{r}#{number}"),
                None => format!("#{number}"),
            };
            unique(
                &|x: &str| x.starts_with(prefix) && x.ends_with(&tail),
                "a forge id without a host resolves only among retained ids",
            )
        }
        other => Ok(other.to_string()),
    }
}

/// `--evidence`: a record, an object, or any other selector as the locator.
/// §FS-link item 5
fn evidence_of(s: Option<&str>, store: &Store) -> Result<Value, ErrorEnv> {
    let Some(s) = s else {
        return Ok(Value::Null);
    };
    let (_, chain) = cut(OP, store, None)?;
    Ok(match parse_selector(OP, s)? {
        Selector::Record(h) => {
            let id = resolve_record(OP, &h, &chain)?
                .ok_or_else(|| invalid("--evidence names no record of the chain"))?;
            json!({"record": id.to_string(), "object": null, "locator": null})
        }
        Selector::Object(h) => {
            let id = resolve_object(OP, &h, &chain)?
                .ok_or_else(|| invalid("--evidence names no object of the chain"))?;
            json!({"record": null, "object": id.to_string(), "locator": null})
        }
        other => json!({"record": null, "object": null, "locator": other.to_string()}),
    })
}

fn link(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    let target = resolve_read(g, OP, None, None)?
        .ok_or_else(|| ErrorEnv::new(OP, "scope_unknown", "no scope"))?;
    let store = target.open_write(OP)?;
    let (_, chain) = cut(OP, &store, None)?;
    let w = Walk::new(Some(&store), &chain);
    let from = endpoint(&a.from, a.repo.as_ref(), &w)?;
    let to = endpoint(&a.to, a.repo.as_ref(), &w)?;
    if from == to {
        // No relation joins an entity to itself. §FS-link item 2
        return Err(invalid(format!(
            "{from}: a relation joins two different entities"
        )));
    }
    let ty = a.relation.as_str();
    let evidence = evidence_of(a.evidence.as_deref(), &store)?;
    let id = relation_id(&from, ty, &to, "declared", &evidence);
    let item = Item {
        target: id.clone(),
        status: Status::Unheld,
        tree: None,
        policy: None,
        dependencies: Vec::new(),
    };
    let body = json!({
        "schema": "histor.event.v1",
        "source": {"origin": "histor", "kind": "link", "native_id": null,
                   "adapter_version": "histor-link-v1"},
        "observed_at": canonical::utc_time(SystemTime::now()),
        "source_event_id": null,
        "relations": [{"from": from, "type": ty, "to": to, "basis": "declared",
                       "evidence": evidence}],
        "coverage": [],
        "omitted": [],
        "details": {},
    });
    // One declare record per assertion; an identical one is a noop.
    // §FS-link item 3 §FS-append.3
    let appended = chain::append(&store, |txn| {
        let same = txn.find(|_, r| {
            r.kind == Kind::Declare
                && r.body.as_ref().is_some_and(|b| {
                    txn.read_object(b)
                        .ok()
                        .and_then(|bytes| canonical::parse(&bytes).ok())
                        .is_some_and(|v| relations_of(&v).iter().any(|r| r.id == id))
                })
        })?;
        if let Some(existing) = same {
            return Ok::<_, Error>(Plan::Reuse(existing));
        }
        let mut d = Draft::new(Kind::Declare);
        d.work = [&from, &to]
            .into_iter()
            .filter_map(|e| WorkId::parse(e))
            .collect();
        d.body = Some(txn.put_json(&body)?);
        if let Some(o) = evidence["object"]
            .as_str()
            .and_then(crate::model::ids::ObjectId::parse)
        {
            d.objects.push(o);
        }
        Ok(Plan::Append(d))
    })
    .map_err(|e| ErrorEnv::from_store(OP, e))?;
    let result = match appended {
        Some(r) if r.new => {
            ResultEnv::appended(OP, r.record, vec![item], vec![]).unsynced(OP, r.unsynced)
        }
        Some(r) => ResultEnv::noop(OP, Some(r.record), vec![item], vec![]),
        None => ResultEnv::noop(OP, None, vec![item], vec![]),
    };
    Ok(Outcome::changed(g, &result, None))
}
