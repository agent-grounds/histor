//! `histor restore`: export a recovery tree or a scope image. §FS-restore.1
//!
//! - `restore SELECTOR --to NEW-DIR [--at RECORD] [--code-base REPO]... [--allow-partial]`
//! - `restore --scope-image --to NEW-DIR [--at RECORD]`

use std::path::PathBuf;

use super::replica_epoch;
use super::trace::{prepare, resolve};
use super::{
    ambiguous_in, at_record, code_bases, cut, resolve_read, ErrorEnv, Global, Item, Outcome,
    ResultEnv, Status, Target,
};
use crate::model::ids::{ObjectId, RecordId};
use crate::replica::layout;
use crate::restore::{self, image, publish, Options};
use crate::store::withheld::Withheld;
use crate::store::{Error, Finding, Store};
use crate::trace::{self, Walk};

const OP: &str = "restore";

#[derive(clap::Args, Debug)]
#[command(group = clap::ArgGroup::new("form").required(true).multiple(false)
    .args(["selector", "scope_image"]))]
pub struct Args {
    /// The entity whose recovery tree to export.
    // §FS-cli.8 item 2
    #[arg(value_name = "SELECTOR")]
    pub selector: Option<String>,
    /// Write a same-owner replica of the vault.
    #[arg(long, conflicts_with_all = ["code_base", "allow_partial"])]
    pub scope_image: bool,
    /// A directory that must not exist yet.
    #[arg(long, value_name = "NEW-DIR")]
    pub to: PathBuf,
    /// Answer from the chain prefix through this record.
    #[arg(long, value_name = "RECORD")]
    pub at: Option<String>,
    /// A repository holding the base of a thin bundle.
    #[arg(long, value_name = "REPO")]
    pub code_base: Vec<PathBuf>,
    /// Export what is held and list what is missing, instead of refusing.
    #[arg(long)]
    pub allow_partial: bool,
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match restore(g, a) {
        Ok(o) => o,
        Err(mut e) => {
            e.operation = OP.to_string();
            Outcome::refuse(e)
        }
    }
}

fn err(e: Error) -> ErrorEnv {
    ErrorEnv::from_store(OP, e)
}

fn item(target: String, status: Status) -> Item {
    Item {
        target,
        status,
        tree: None,
        policy: None,
        dependencies: Vec::new(),
    }
}

/// Stages with `fill`, then publishes with a no-replace rename; a refusal
/// discards the staging and publishes nothing. §FS-restore.3 §FS-restore.5
fn staged<T>(
    to: &std::path::Path,
    fill: impl FnOnce(&std::path::Path) -> Result<T, Error>,
) -> Result<T, ErrorEnv> {
    let stage = publish::staging(to).map_err(err)?;
    let path = &stage.path;
    match fill(path).and_then(|t| publish::publish(path, to).map(|()| t)) {
        Ok(t) => Ok(t),
        Err(e) => {
            publish::discard(path);
            Err(err(e))
        }
    }
}

fn restore(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    // Option values are refused before any scope is probed.
    // §FS-identifiers.2 item 4 §FS-identifiers.5 item 5
    code_bases(OP, &a.code_base)?;
    a.at.as_deref().map(|at| at_record(OP, at)).transpose()?;
    if a.scope_image {
        return scope_image(g, &a);
    }
    let text = a.selector.clone().unwrap_or_default();
    let pre = prepare(&text, None, None)?;
    let probe = |_: &Target, s: &Store| {
        let Ok((_, chain)) = cut(OP, s, a.at.as_deref()) else {
            return false;
        };
        let mut w = Walk::new(Some(s), &chain);
        match resolve(&pre, &w, None) {
            Ok(q) => {
                w.start(&q.seeds);
                w.reached_any()
            }
            Err(e) => ambiguous_in(&e),
        }
    };
    let target = resolve_read(g, OP, a.at.as_deref(), Some(&probe))?
        .ok_or_else(|| ErrorEnv::new(OP, "bytes_missing", format!("no scope recorded {text}")))?;
    let store = target.open(OP)?;
    let (start, chain) = cut(OP, &store, a.at.as_deref())?;
    let full = store.chain(&store.head().map_err(err)?).map_err(err)?;
    let mut w = Walk::new(Some(&store), &chain);
    let q = resolve(&pre, &w, None)?;
    w.start(&q.seeds);
    let scope = chain.last().map(|(_, r)| r.scope.hex().to_string());
    let answer = trace::answer(
        &w,
        &q,
        Some(&start),
        trace::erasure_head(&full),
        scope.as_deref(),
        true,
    );
    // Anything held is an answer: a reached record exports its bytes whether
    // or not it reaches a work. §FS-restore.1 item 3 §DF-restore-held-bytes
    if !w.reached_any() {
        return Err(ErrorEnv::new(
            OP,
            "bytes_missing",
            format!("nothing recorded reaches {text}"),
        ));
    }
    let opts = Options {
        code_bases: &a.code_base,
        allow_partial: a.allow_partial,
    };
    let out = staged(&a.to, |stage| restore::tree(&w, &answer, &opts, stage))?;
    // A gap of the export is a finding; the query is held when none is. A
    // corrupt object's finding names the corruption, like its gap.
    // §FS-restore.5 §DF-corrupt-is-not-missing
    let findings: Vec<Finding> = out
        .gaps
        .iter()
        .map(|g| {
            let code = match g["code"].as_str() {
                Some("erased") => "erased",
                Some("object_mismatch") => "object_mismatch",
                _ => "object_missing",
            };
            let record = g["evidence"]["record"].as_str().and_then(RecordId::parse);
            let object = g["subject"].as_str().and_then(ObjectId::parse);
            let detail = g["detail"].as_str().unwrap_or_default().to_string();
            Finding::new(code, record.as_ref(), object.as_ref(), detail)
        })
        .collect();
    let status = match (findings.is_empty(), out.dependent) {
        (false, _) => Status::Unheld,
        (true, true) => Status::HeldDependent,
        (true, false) => Status::Held,
    };
    let id = answer.value["query"]["id"]
        .as_str()
        .map_or_else(|| text.clone(), str::to_string);
    let r = ResultEnv::noop(OP, Some(start), vec![item(id, status)], findings);
    Ok(Outcome::changed(g, &r, None))
}

/// The prefix through the later of the cut and the last erasure, without
/// tombstoned bytes. §FS-restore.6
fn scope_image(g: &Global, a: &Args) -> Result<Outcome, ErrorEnv> {
    let target = resolve_read(g, OP, None, None)?
        .ok_or_else(|| ErrorEnv::new(OP, "scope_unknown", "no scope"))?;
    // §FS-restore.6: an enrolled replica epoch's image is an epoch package,
    // its control and evidence checked before anything is staged.
    let epoch = target.file.as_ref().map(replica_epoch::check).transpose();
    let epoch = epoch
        .map_err(|why| replica_epoch::invalid(OP, why))?
        .flatten();
    let evidence = epoch.as_ref().map(|e| e.evidence(OP)).transpose()?;
    let carried = epoch.as_ref().map(|e| e.control.carried.clone());
    let store = Store::open(&target.root).map_err(err)?;
    let store = store.with_withheld(Withheld::verified(carried.unwrap_or_default()));
    let (start, _) = cut(OP, &store, a.at.as_deref())?;
    let scope = store.scope_id().map_err(err)?;
    let (head, _) = staged(&a.to, |stage| {
        let Some((e, evidence)) = epoch.as_ref().zip(evidence.as_ref()) else {
            return image::write(&store, &start, stage);
        };
        let vault = stage.join(layout::epoch_name(&scope, e.control.epoch));
        let out = image::write(&store, &start, &vault)?;
        e.stage(stage, evidence)?;
        failpoint!("restore.before_publish");
        Ok(out)
    })?;
    let r = ResultEnv::noop(
        OP,
        Some(head),
        vec![item(format!("scope:{}", scope.hex()), Status::Held)],
        vec![],
    );
    Ok(Outcome::changed(g, &r, None))
}
