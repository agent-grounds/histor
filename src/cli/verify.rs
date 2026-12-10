//! `histor verify [SELECTOR] [--at RECORD] [--witness-file FILE]
//! [--require-witness] [--code-base REPO]...`: check a vault, read-only and
//! local-only. Its answer is a pure function of local bytes. §FS-verify

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::log::{mentions, resolve};
use super::replica_epoch;
use super::trace::{prepare, resolve as resolve_walk};
use super::verify_objects::{
    check_archives, check_bundles, check_carried, check_erasures, check_objects,
};
use super::{
    at_record, code_bases, emit, parse_selector, resolve_read, resolve_record, ErrorEnv, Global,
    Outcome,
};
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::store::chain::{self, Erasures};
use crate::store::records::{self, Record};
use crate::store::vault::{Vault, VAULT_FORMAT};
use crate::store::withheld::Withheld;
use crate::store::{index, kinds, objects, sort_findings, Finding, Store};
use crate::trace::Walk;
use crate::witness::checkpoint;

const OP: &str = "verify";

#[derive(clap::Args, Debug)]
pub struct Args {
    /// Restrict the object checks to this entity's closure.
    #[arg(value_name = "SELECTOR")]
    pub selector: Option<String>,
    /// Check the chain from this record instead of `HEAD`.
    #[arg(long, value_name = "RECORD")]
    pub at: Option<String>,
    /// A witness checkpoint fetched by the caller.
    #[arg(long, value_name = "FILE")]
    pub witness_file: Option<PathBuf>,
    /// Fail unless the witness is an authenticated, independent `equal`.
    #[arg(long)]
    pub require_witness: bool,
    /// A repository holding the base of a thin bundle.
    #[arg(long, value_name = "REPO")]
    pub code_base: Vec<PathBuf>,
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match verify(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

/// The objects to check and, for each, the newest record naming it: every
/// record's, or with a selector only those of the records it selects.
fn closure(
    cut: &[(RecordId, Record)],
    selected: Option<&BTreeSet<RecordId>>,
) -> BTreeMap<ObjectId, RecordId> {
    let mut out = BTreeMap::new();
    for (id, r) in cut {
        if selected.is_some_and(|s| !s.contains(id)) {
            continue;
        }
        for o in &r.objects {
            out.entry(o.clone()).or_insert_with(|| id.clone());
        }
    }
    out
}

/// The records a selector selects: those `log` lists for it and those the
/// walk trace and restore make for it reaches, resolved as restore resolves
/// it. So verify checks at least the objects trace and restore read for the
/// same selector. §FS-verify.2 item 3 §FS-log.1 §FS-trace.9 items 1-2
/// §FS-trace.10 §DF-verify-covers-the-walk
fn selected(
    store: &Store,
    cut: &[(RecordId, Record)],
    wanted: &super::log::Wanted,
    text: &str,
) -> Result<BTreeSet<RecordId>, ErrorEnv> {
    let ours = |mut e: ErrorEnv| {
        e.operation = OP.to_string();
        e
    };
    let pre = prepare(text, None, None).map_err(ours)?;
    let mut w = Walk::new(Some(store), cut);
    let q = resolve_walk(&pre, &w, None).map_err(ours)?;
    w.start(&q.seeds);
    let mut out: BTreeSet<RecordId> = w.reached().map(|l| l.id.clone()).collect();
    out.extend(
        cut.iter()
            .filter(|(id, r)| mentions(store, id, r, wanted))
            .map(|(id, _)| id.clone()),
    );
    Ok(out)
}

/// Leftovers that confer nothing: staged files in `tmp/`, record files the
/// chain does not reach, and objects no record references.
/// §FS-append.2 item 1
fn check_leftovers(
    vault: &Vault,
    full: &[(RecordId, Record)],
    erasures: &Erasures,
    findings: &mut Vec<Finding>,
) {
    for e in fs::read_dir(vault.tmp()).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        findings.push(Finding::new(
            "orphan_staging",
            None,
            None,
            format!("tmp/{name}"),
        ));
    }
    let reached: BTreeSet<&RecordId> = full.iter().map(|(id, _)| id).collect();
    for id in records::list(vault)
        .iter()
        .filter(|id| !reached.contains(id))
    {
        findings.push(Finding::new(
            "orphan_staging",
            Some(id),
            None,
            "a record HEAD does not reach",
        ));
    }
    let referenced = Store::referenced(full);
    for o in objects::list(vault) {
        if !referenced.contains(&o) && !erasures.targets.contains(&o) {
            findings.push(Finding::new(
                "unreferenced_object",
                None,
                Some(&o),
                "no record references it",
            ));
        }
    }
}

fn verify(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    code_bases(OP, &a.code_base)?;
    let sel = a
        .selector
        .as_deref()
        .map(|s| parse_selector(OP, s))
        .transpose()?;
    let target = resolve_read(g, OP, None, None)?
        .ok_or_else(|| ErrorEnv::new(OP, "scope_unknown", "no scope"))?;
    // §FS-vault.1: an empty directory is no vault, as a missing path is.
    if !Vault::exists(&target.root) {
        return Err(ErrorEnv::new(
            OP,
            "scope_unknown",
            format!("no vault at {}", target.root.display()),
        ));
    }
    let vault = Vault::at(&target.root);
    let expected = target
        .file
        .as_ref()
        .and_then(|f| ScopeId::from_hex(&f.scope_id));
    let mode = target
        .file
        .as_ref()
        .map_or("off", |f| f.witness_mode.as_str())
        .to_string();
    let verifier = target
        .file
        .as_ref()
        .and_then(|f| f.witness_verifier.as_deref());
    let mut findings = Vec::new();
    // A given checkpoint is always read and placed as far as the chain
    // allows; `full` empty means no readable `HEAD` record. §FS-witness.4
    let report = |mut findings: Vec<Finding>,
                  scope: Option<&ScopeId>,
                  head: Option<&RecordId>,
                  full: &[(RecordId, Record)]| {
        let witness = checkpoint::compare(a.witness_file.as_deref(), verifier, &mode, scope, full);
        findings.extend(witness.finding());
        finish(g, findings, scope, head, witness, a.require_witness)
    };

    // §FS-verify.2 item 5: a replica epoch's control before anything else,
    // and a failing one verify's only finding: no witness is compared.
    let withheld = match target.file.as_ref().map(replica_epoch::check).transpose() {
        Ok(e) => Withheld::verified(e.flatten().map(|e| e.control.carried).unwrap_or_default()),
        Err(why) => {
            let why = format!("the epoch's control is not valid: {why}");
            findings.push(Finding::new("epoch_control_invalid", None, None, why));
            let witness = checkpoint::compare(None, verifier, &mode, None, &[]);
            let scope = expected.as_ref();
            return Ok(finish(g, findings, scope, None, witness, a.require_witness));
        }
    };
    // §FS-verify.2 item 2: the format first; another version is not read on,
    // but `head` still names what a well-formed `HEAD` names. §FS-output.4
    if fs::read(vault.format_file()).ok().as_deref() != Some(VAULT_FORMAT.as_bytes()) {
        findings.push(Finding::new(
            "unsupported_version",
            None,
            None,
            "VAULT_FORMAT is not histor.vault.v1",
        ));
        let head = chain::read_head(&vault).ok();
        return Ok(report(findings, expected.as_ref(), head.as_ref(), &[]));
    }
    let head = match chain::read_head(&vault) {
        Ok(h) => h,
        Err(e) => {
            // No HEAD, no chain: `--store` alone has no identity to report.
            findings.push(Finding::new("head_missing", None, None, e.detail));
            return Ok(report(findings, expected.as_ref(), None, &[]));
        }
    };

    // §FS-verify.2 items 1-2: the chain from HEAD, or from the --at cut,
    // against the configured scope or the genesis's.
    let scope = expected.or_else(|| chain::identity(&vault, &head));
    let (full, chain_findings) = chain::check(&vault, &head, scope.as_ref());
    if full.is_empty() {
        // HEAD names no readable record, so nothing is reachable to judge
        // leftovers by; HEAD still names it. §FS-output.4
        findings.extend(chain_findings);
        return Ok(report(findings, scope.as_ref(), Some(&head), &[]));
    }
    let cut = match &a.at {
        None => {
            findings.extend(chain_findings);
            full.clone()
        }
        Some(at) => {
            let h = at_record(OP, at)?;
            let start = resolve_record(OP, &h, &full)?.ok_or_else(|| {
                ErrorEnv::new(OP, "selector_invalid", "--at names no record of the chain")
            })?;
            let (cut, at_findings) = chain::check(&vault, &start, scope.as_ref());
            findings.extend(at_findings);
            cut
        }
    };
    // The kind rules that need no pin. §FS-verify.2 item 1
    findings.extend(kinds::check(&cut));

    let store = Store::open(&target.root).map_err(|e| ErrorEnv::from_store(OP, e))?;
    let store = store.with_withheld(withheld.clone());
    let erasures = Erasures::of(&full, &withheld);
    // §FS-verify.2 item 3: with a selector, only that entity's closure.
    let wanted = match &sel {
        Some(s) => Some(resolve(OP, &store, s, &cut)?.ok_or_else(|| {
            ErrorEnv::new(
                OP,
                "bytes_missing",
                "nothing in the chain matches the selector",
            )
        })?),
        None => None,
    };
    let selected = match (&wanted, &a.selector) {
        (Some(w), Some(text)) => Some(selected(&store, &cut, w, text)?),
        _ => None,
    };
    let closure = closure(&cut, selected.as_ref());
    // An object that cannot be read once its check passed refuses verify.
    // §FS-verify.2 item 3
    let refuse = |e| ErrorEnv::from_store(OP, e);
    let sound = check_objects(&vault, &cut, &closure, &erasures, &mut findings).map_err(refuse)?;
    check_bundles(&vault, &cut, &sound, &a.code_base, &mut findings).map_err(refuse)?;
    check_archives(&vault, &cut, &sound, &erasures, &mut findings).map_err(refuse)?;
    check_erasures(&vault, &erasures, &mut findings);
    check_carried(&full, &erasures, &mut findings);
    if a.at.is_none() && sel.is_none() {
        check_leftovers(&vault, &full, &erasures, &mut findings);
    }
    if a.at.is_none() {
        findings.extend(index::check(&vault, &full));
    }
    Ok(report(findings, scope.as_ref(), Some(&head), &full))
}

/// `histor.verify.v1` on stdout; status `failed` and exit 1 when a failing
/// finding exists, or when `--require-witness` lacks an authenticated,
/// independent `equal`. §FS-verify.4 §FS-output.4
fn finish(
    g: &Global,
    mut findings: Vec<Finding>,
    scope: Option<&ScopeId>,
    head: Option<&RecordId>,
    witness: checkpoint::State,
    require_witness: bool,
) -> Outcome {
    sort_findings(&mut findings);
    let failing = findings.iter().find(|f| f.failing()).cloned();
    // Only an authenticated equal satisfies it. §FS-witness.4
    let witness_short = require_witness && !(witness.state == "equal" && witness.authenticated);
    let failed = failing.is_some() || witness_short;
    let doc = json!({
        "schema": "histor.verify.v1",
        "scope": scope.map(|s| s.hex().to_string()),
        "head": head.map(ToString::to_string),
        "status": if failed { "failed" } else { "ok" },
        "findings": findings.iter().map(Finding::to_value).collect::<Vec<Value>>(),
        "witness": witness.to_value(),
    });
    let error = match (failing, witness_short) {
        (Some(f), _) => Some(ErrorEnv::new(OP, f.code, f.detail)),
        (None, true) => Some(ErrorEnv::new(
            OP,
            "witness_failed",
            format!(
                "--require-witness: the witness is {}, not an authenticated, independent equal",
                witness.state
            ),
        )),
        (None, false) => None,
    };
    Outcome {
        exit: if failed { 1 } else { 0 },
        stdout: emit(g, &doc),
        stream: None,
        error,
        note: None,
    }
}
