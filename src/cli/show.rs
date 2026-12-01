//! `histor show SELECTOR [--at RECORD] [--raw]`: one record, object or
//! entity. Erased, missing or corrupt bytes refuse with exit 1. §FS-show

use serde_json::{json, Map, Value};

use super::trace::{prepare, resolve};
use super::{
    ambiguous_in, at_record, cut, emit, parse_selector, render_text, resolve_object, resolve_read,
    resolve_record, ErrorEnv, Global, Outcome, Target,
};
use crate::model::selectors::Selector;
use crate::store::records::{self, display_map};
use crate::store::{canonical, Store};
use crate::trace::{self, render, Walk};

const OP: &str = "show";

#[derive(clap::Args, Debug)]
pub struct Args {
    /// The record, object or entity to print.
    // §FS-cli.8 item 2
    #[arg(value_name = "SELECTOR")]
    pub selector: String,
    /// Answer from the chain prefix through this record.
    #[arg(long, value_name = "RECORD")]
    pub at: Option<String>,
    /// Emit exactly the permitted bytes; incompatible with JSON.
    #[arg(long)]
    pub raw: bool,
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match show(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

fn missing(what: &str) -> ErrorEnv {
    ErrorEnv::new(
        OP,
        "bytes_missing",
        format!("no {what} in the scope matches the selector"),
    )
}

fn show(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    if a.raw && g.json() {
        return Err(ErrorEnv::new(
            OP,
            "usage",
            "--raw is incompatible with JSON",
        ));
    }
    let sel = parse_selector(OP, &a.selector)?;
    if let Selector::BareHex(h) = &sel {
        return Err(super::bare_hex_refused(OP, h));
    }
    let probe = |_: &Target, s: &Store| {
        let Ok((_, chain)) = cut(OP, s, None) else {
            return false;
        };
        match &sel {
            Selector::Record(h) => {
                resolve_record(OP, h, &chain).map_or_else(|e| ambiguous_in(&e), |f| f.is_some())
            }
            Selector::Object(h) => {
                resolve_object(OP, h, &chain).map_or_else(|e| ambiguous_in(&e), |f| f.is_some())
            }
            _ => false,
        }
    };
    let what = match &sel {
        Selector::Record(_) => "record",
        Selector::Object(_) => "object",
        _ => return entity(g, &a, &sel),
    };
    let target =
        resolve_read(g, OP, a.at.as_deref(), Some(&probe))?.ok_or_else(|| missing(what))?;
    let store = target.open(OP)?;
    let (_, chain) = cut(OP, &store, a.at.as_deref())?;
    match &sel {
        Selector::Record(h) => {
            let id = resolve_record(OP, h, &chain)?.ok_or_else(|| missing(what))?;
            let (r, bytes) = records::read(&store.vault, &id).map_err(|(c, d)| match c {
                "record_missing" => ErrorEnv::new(OP, "bytes_missing", d),
                c => ErrorEnv::new(OP, c, d),
            })?;
            // §FS-show item 1: JSON prints the record file's exact bytes.
            if a.raw || g.json() {
                return Ok(Outcome::answer(bytes));
            }
            Ok(Outcome::answer(render_text(&Value::Object(display_map(
                &id, &r,
            )))))
        }
        _ => {
            let h = match &sel {
                Selector::Object(h) => h,
                _ => unreachable!("only records and objects reach here"),
            };
            let id = resolve_object(OP, h, &chain)?.ok_or_else(|| missing(what))?;
            let refused = |e: crate::store::Error| match e.code {
                "object_missing" => ErrorEnv::new(OP, "bytes_missing", e.detail),
                _ => ErrorEnv::from_store(OP, e),
            };
            // Checked before any byte is written, then streamed through one
            // fixed buffer. §FS-append.1 step 4
            if a.raw {
                let r = store.open_object(&id).map_err(refused)?;
                return Ok(Outcome::streamed(r));
            }
            let bytes = store.object(&id).map_err(refused)?;
            // §FS-show item 2: a structured object prints its canonical bytes.
            let structured = canonical::parse(&bytes).ok();
            if let (true, Some(_)) = (g.json(), &structured) {
                return Ok(Outcome::answer(bytes));
            }
            let kind = structured
                .as_ref()
                .and_then(|v| v.get("schema"))
                .and_then(Value::as_str)
                .unwrap_or("bytes");
            let mut m = Map::new();
            m.insert("object".into(), json!(id.to_string()));
            m.insert(
                "bytes".into(),
                json!(canonical::decimal(bytes.len() as u64)),
            );
            m.insert("kind".into(), json!(kind));
            m.insert("state".into(), json!("held"));
            Ok(Outcome::answer(emit(g, &Value::Object(m))))
        }
    }
}

/// An entity's node and the relations with it as an endpoint, exactly as its
/// trace at the same cut computes them; one no record names is
/// `bytes_missing`, and a line or a workspace, which names no node, is
/// `selector_invalid`. §FS-show item 4 §DF-artifact-paths
fn entity(g: &Global, a: &Args, sel: &Selector) -> Result<Outcome, ErrorEnv> {
    let no_node = match sel {
        Selector::Line { .. } => Some("a line names no node; trace it instead"),
        Selector::Workspace(_) => Some("a workspace names no node; trace or restore it instead"),
        _ => None,
    };
    if let Some(detail) = no_node {
        return Err(ErrorEnv::new(OP, "selector_invalid", detail));
    }
    if a.raw {
        return Err(ErrorEnv::new(
            OP,
            "usage",
            "an entity has no bytes for --raw",
        ));
    }
    // The resolution is trace's, so its refusals name this operation.
    let ours = |mut e: ErrorEnv| {
        e.operation = OP.to_string();
        e
    };
    let pre = prepare(&a.selector, None, None).map_err(ours)?;
    // `--at` is refused before any scope is probed. §FS-identifiers.2 item 4
    a.at.as_deref().map(|at| at_record(OP, at)).transpose()?;
    let probe = |t: &Target, s: &Store| {
        let Ok((_, chain)) = cut(OP, s, a.at.as_deref()) else {
            return false;
        };
        let mut w = Walk::new(Some(s), &chain);
        match resolve(&pre, &w, t.file.as_ref()) {
            Ok(q) => {
                w.start(&q.seeds);
                w.reached_any()
            }
            Err(e) => ambiguous_in(&e),
        }
    };
    let target =
        resolve_read(g, OP, a.at.as_deref(), Some(&probe))?.ok_or_else(|| missing("entity"))?;
    let store = target.open(OP)?;
    let (start, chain) = cut(OP, &store, a.at.as_deref())?;
    let mut w = Walk::new(Some(&store), &chain);
    let q = resolve(&pre, &w, target.file.as_ref()).map_err(ours)?;
    w.start(&q.seeds);
    if !w.reached_any() {
        return Err(missing("entity"));
    }
    let answer = trace::answer(&w, &q, Some(&start), None, None, true);
    let id = Value::String(q.id.clone());
    let rows = |k: &str| answer.value[k].as_array().cloned().unwrap_or_default();
    let node = rows("nodes")
        .into_iter()
        .find(|r| r["id"] == id)
        .ok_or_else(|| missing("entity"))?;
    let relations: Vec<Value> = rows("relations")
        .into_iter()
        .filter(|r| r["from"] == id || r["to"] == id)
        .collect();
    let doc = json!({"node": node, "relations": relations});
    Ok(Outcome::answer(if g.json() {
        canonical::to_bytes(&doc).expect("an entity serializes")
    } else {
        render::entity(&doc)
    }))
}
