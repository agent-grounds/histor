//! `histor erase object:<64hex> --reason TEXT [--reason-code CODE]
//! [--dry-run]`: container-aware erasure with a tombstone. §FS-erase

use std::time::SystemTime;

use clap::ValueEnum;
use serde_json::json;

use super::{cut, resolve_read, ErrorEnv, Global, Item, Outcome, ResultEnv, Status};
use crate::model::ids::ObjectId;
use crate::store::erasure::{self, Closure};
use crate::store::{canonical, objects, Finding};

const OP: &str = "erase";

/// The reason codes. §FS-erase.1 item 2
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "snake_case")]
pub enum ReasonCode {
    OwnerRequest,
    SecretExposure,
    PrivacyRemoval,
    RetentionRequest,
}

impl ReasonCode {
    fn as_str(self) -> &'static str {
        match self {
            ReasonCode::OwnerRequest => "owner_request",
            ReasonCode::SecretExposure => "secret_exposure",
            ReasonCode::PrivacyRemoval => "privacy_removal",
            ReasonCode::RetentionRequest => "retention_request",
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct Args {
    /// One full 64-digit object id.
    #[arg(value_name = "object:<64hex>")]
    pub target: String,
    /// Why the bytes are erased, kept as an object the erasure records.
    // §FS-cli.8 item 2
    #[arg(long, value_name = "TEXT")]
    pub reason: String,
    #[arg(long, value_enum, value_name = "CODE", default_value = "owner_request")]
    pub reason_code: ReasonCode,
    /// Print the closure and the blast radius, changing nothing.
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match erase(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

fn items(c: &Closure, status: Status, radius: bool) -> Vec<Item> {
    let item = |target: String| Item {
        target,
        status,
        tree: None,
        policy: None,
        dependencies: Vec::new(),
    };
    let mut out: Vec<Item> = c.objects.iter().map(|o| item(o.to_string())).collect();
    if radius {
        out.extend(c.radius.iter().map(|r| item(r.to_string())));
    }
    out
}

fn erase(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    // A full, typed object id only: never a record or an abbreviation.
    // §FS-erase.1 item 1
    let target = ObjectId::parse(&a.target).ok_or_else(|| {
        ErrorEnv::new(
            OP,
            "selector_invalid",
            "erase takes one full object:<64hex>, never a record or an abbreviation",
        )
    })?;
    let t = resolve_read(g, OP, None, None)?
        .ok_or_else(|| ErrorEnv::new(OP, "scope_unknown", "no scope"))?;
    let store = t.open_write(OP)?;
    let (_, chain) = cut(OP, &store, None)?;
    // Held or registered (§FS-erase.4); bytes a crash left in `objects/` are
    // held too, and an erased target's repeat answers its completion. §FS-erase.1 item 1
    let read = |o: &ObjectId| store.object(o).ok();
    let reach = erasure::closure(&chain, read, &target);
    let erasures = store.erasures().map_err(|e| ErrorEnv::from_store(OP, e))?;
    let leftover = objects::path(&store.vault, &target).is_file();
    // Only the chain's own intents erase: a carried target the chain
    // references stays natively erasable. §FS-replica.11 item 5
    if reach.radius.is_empty() && !leftover && !erasures.own(&target) {
        return Err(ErrorEnv::new(
            OP,
            "selector_invalid",
            format!("this scope neither holds, references nor registers {target}"),
        ));
    }
    if erasures.own(&target) {
        // Already erased: the completion is the matched record. A pending
        // intent falls through and is resumed. §FS-erase.3 item 2
        let done = erasures
            .intents
            .iter()
            .filter(|(_, t)| t.contains(&target))
            .find_map(|(i, _)| erasures.completions.iter().find(|(_, c)| c == i));
        if let Some((complete, _)) = done {
            let r = ResultEnv::noop(OP, Some(complete.clone()), vec![], vec![]);
            return Ok(Outcome::changed(g, &r, None));
        }
    }
    if a.dry_run {
        // The closure and its blast radius, changing nothing. §FS-erase.1 item 3
        let r = ResultEnv::noop(OP, None, items(&reach, Status::Noop, true), vec![]);
        return Ok(Outcome::changed(g, &r, None));
    }
    let code = a.reason_code.as_str();
    let body = |reason: &ObjectId| {
        json!({
            "schema": "histor.event.v1",
            "source": {"origin": "histor", "kind": "erase", "native_id": null,
                       "adapter_version": "histor-erase-v1"},
            "observed_at": canonical::utc_time(SystemTime::now()),
            "source_event_id": null,
            "relations": [],
            "coverage": [],
            "omitted": [],
            "details": {"reason": reason.to_string()},
        })
    };
    let done = erasure::erase(&store, &target, code, body, a.reason.as_bytes())
        .map_err(|e| ErrorEnv::from_store(OP, e))?;
    let rows = items(&done.closure, Status::Unheld, false);
    match done.complete {
        Ok(c) if c.new => Ok(Outcome::changed(
            g,
            &ResultEnv::appended(OP, c.record, rows, vec![]).unsynced(OP, c.unsynced),
            None,
        )),
        Ok(c) => Ok(Outcome::changed(
            g,
            &ResultEnv::noop(OP, Some(c.record), rows, vec![]),
            None,
        )),
        // A retry that fails appends nothing: nothing changed, so stdout
        // stays empty. §FS-erase.3 item 1 §FS-cli.5 item 2
        Err(e) if !done.intent_new => Err(ErrorEnv::from_store(OP, e)),
        // The intent is durable and withholds the bytes; the erasure is
        // pending until a retry completes it. §FS-erase.3 item 1
        Err(e) => {
            let pending: Vec<Finding> = done
                .closure
                .objects
                .iter()
                .map(|o| {
                    Finding::new(
                        "erase_pending",
                        Some(&done.intent),
                        Some(o),
                        "erase-intent without erase-complete",
                    )
                })
                .collect();
            let r = ResultEnv::appended(OP, done.intent, rows, pending);
            Ok(Outcome::changed(g, &r, Some(ErrorEnv::from_store(OP, e))))
        }
    }
}
