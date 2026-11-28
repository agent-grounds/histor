//! `histor show SELECTOR [--at RECORD] [--raw]`: one record, object or
//! entity. Erased, missing or corrupt bytes refuse with exit 1. §FS-show

use serde_json::{json, Map, Value};

use super::{
    ambiguous_in, cut, emit, parse_selector, render_text, resolve_object, resolve_read,
    resolve_record, ErrorEnv, Global, Outcome,
};
use crate::model::selectors::Selector;
use crate::store::records::{self, display_map};
use crate::store::{canonical, Store};

const OP: &str = "show";

#[derive(clap::Args, Debug)]
pub struct Args {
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
    let probe = |s: &Store| {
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
        // §FS-show item 4 prints trace rows, which land with trace (T4).
        _ => {
            return Err(ErrorEnv::new(
                OP,
                "not_implemented",
                "show of an entity lands with trace",
            ))
        }
    };
    let target = resolve_read(g, OP, Some(&probe))?.ok_or_else(|| missing(what))?;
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
            let bytes = store.object(&id).map_err(|e| match e.code {
                "object_missing" => ErrorEnv::new(OP, "bytes_missing", e.detail),
                _ => ErrorEnv::from_store(OP, e),
            })?;
            if a.raw {
                return Ok(Outcome::answer(bytes));
            }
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
