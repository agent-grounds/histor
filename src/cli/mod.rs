//! The shared surface every verb uses: global options and the format rules,
//! the authorized-scope view, the outcome type with its exit code, and the
//! `histor.result.v1` and `histor.error.v1` envelopes with their text form.
//! §AR-cli §FS-cli §FS-output

pub mod begin;
mod capture;
pub mod erase;
pub mod hook;
pub mod init;
pub mod keep;
pub mod link;
pub mod log;
pub mod reindex;
pub mod replica;
mod replica_epoch;
mod replica_receive;
pub mod restore;
pub mod show;
pub mod trace;
pub mod verify;
mod verify_objects;
mod verify_reads;

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use clap::{ColorChoice, CommandFactory, Parser, Subcommand, ValueEnum};
use serde_json::{json, Value};

use crate::model::ids::{match_prefix, Match, ObjectId, RecordId};
use crate::model::policy::{self, valid_scope_name, ScopeFile};
use crate::model::selectors::{self, HexRef, Selector};
use crate::store::records::Record;
use crate::store::vault::{config_home, default_root};
use crate::store::{canonical, Error, Finding, Store};

/// `histor`: thirteen verbs and four global options. §FS-cli
#[derive(Parser, Debug)]
#[command(name = "histor", version, color = ColorChoice::Never)]
#[command(about = "The witness of how each change was made")]
pub struct Cli {
    /// The scope, by name.
    // §FS-cli.2 item 1, its help free of spec points: §FS-cli.8 item 3
    #[arg(long, global = true, value_name = "S")]
    pub scope: Option<String>,
    /// A vault directory, such as a replica.
    // §FS-cli.2 item 2
    #[arg(long, global = true, value_name = "DIR")]
    pub store: Option<PathBuf>,
    /// Forbid every network access.
    // §FS-cli.2 item 3
    #[arg(long, global = true)]
    pub offline: bool,
    /// The output form; `pr` is accepted only by `trace`.
    // §FS-cli.2 item 4
    #[arg(long, global = true, value_enum)]
    pub format: Option<Format>,
    /// The same as `--format json`; giving both is exit 2.
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub verb: Verb,
}

/// The output forms. §FS-output
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Text,
    Json,
    Pr,
}

/// The thirteen verbs, each with the line `histor --help` gives it. §FS-cli.1 §FS-cli.8 item 1
#[derive(Subcommand, Debug)]
pub enum Verb {
    /// Create a scope and its vault.
    Init(init::Args),
    /// Bind a work to a launch, optionally running a command under it.
    Begin(begin::Args),
    /// Hold rhei roots, sessions, pull requests and git revisions durably.
    Keep(keep::Args),
    /// Declare an association the record is missing.
    Link(link::Args),
    /// Walk back from a revision, lines, a work or a pull request to how it was made.
    Trace(trace::Args),
    /// List the records, newest first.
    Log(log::Args),
    /// Print one record, object or entity.
    Show(show::Args),
    /// Export a recovery tree, or a replica of the vault.
    Restore(restore::Args),
    /// Check a vault locally.
    Verify(verify::Args),
    /// Erase an object's bytes everywhere they are held, leaving a tombstone.
    Erase(erase::Args),
    /// Rebuild what is derived from the record chain.
    Reindex(reindex::Args),
    /// The git hooks: the commit trailer and pre-push custody.
    Hook(hook::Args),
    /// Keep a custody copy of an origin's scopes at an enrolled home.
    Replica(replica::Args),
}

impl Verb {
    pub fn name(&self) -> &'static str {
        match self {
            Verb::Init(_) => "init",
            Verb::Begin(_) => "begin",
            Verb::Keep(_) => "keep",
            Verb::Link(_) => "link",
            Verb::Trace(_) => "trace",
            Verb::Log(_) => "log",
            Verb::Show(_) => "show",
            Verb::Restore(_) => "restore",
            Verb::Verify(_) => "verify",
            Verb::Erase(_) => "erase",
            Verb::Reindex(_) => "reindex",
            Verb::Hook(_) => "hook",
            Verb::Replica(_) => "replica",
        }
    }
}

const VERBS: [&str; 13] = [
    "init", "begin", "keep", "link", "trace", "log", "show", "restore", "verify", "erase",
    "reindex", "hook", "replica",
];

/// The resolved global options a verb runs with.
#[derive(Clone, Debug)]
pub struct Global {
    pub scope: Option<String>,
    pub store: Option<PathBuf>,
    pub offline: bool,
    pub format: Format,
}

impl Global {
    pub fn json(&self) -> bool {
        self.format == Format::Json
    }
}

/// Parses the command line. A clap refusal is exit 2 with `usage`;
/// `--help` and `--version` print and exit 0. §FS-cli.4
#[allow(clippy::result_large_err)] // called once per process
pub fn parse<I: IntoIterator<Item = OsString>>(args: I) -> Result<Cli, Outcome> {
    let args: Vec<OsString> = args.into_iter().collect();
    Cli::try_parse_from(&args).map_err(|e| {
        use clap::error::ErrorKind;
        if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
            return Outcome::answer(e.render().to_string().into_bytes());
        }
        let op = selected_verb(&args);
        // §FS-output.5: the detail says what is needed, so it is clap's whole
        // first paragraph on one line: the missing argument names or the
        // possible values follow the line that announces them.
        let rendered = e.render().to_string();
        let detail = rendered
            .lines()
            .take_while(|l| !l.trim().is_empty())
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ");
        let detail = detail.trim_start_matches("error: ");
        let detail = if detail.is_empty() {
            "usage error"
        } else {
            detail
        };
        Outcome::refuse(ErrorEnv::new(op, "usage", detail))
    })
}

/// The verb a command line selects: its first argument that is neither an
/// option nor the value of a global option that takes one, or `histor` when
/// that is no verb, so a scope named `show` never names the operation.
/// §FS-output.5
fn selected_verb(args: &[OsString]) -> &'static str {
    use std::os::unix::ffi::OsStrExt;
    let cli = Cli::command();
    let valued: Vec<String> = cli
        .get_arguments()
        .filter(|a| a.get_action().takes_values())
        .filter_map(|a| a.get_long().map(|l| format!("--{l}")))
        .collect();
    let mut rest = args.iter().skip(1);
    while let Some(a) = rest.next() {
        if valued.iter().any(|v| a.as_os_str() == v.as_str()) {
            rest.next();
        } else if !a.as_bytes().starts_with(b"-") {
            return VERBS
                .into_iter()
                .find(|v| a.as_os_str() == *v)
                .unwrap_or("histor");
        }
    }
    "histor"
}

/// Resolves the global options and runs the selected verb.
pub fn dispatch(cli: Cli) -> Outcome {
    let op = cli.verb.name();
    if let Verb::Replica(a) = &cli.verb {
        if let Some(e) = replica::refuse_globals(a, &cli) {
            return Outcome::refuse(e);
        }
    }
    let format = match (cli.json, cli.format) {
        (true, Some(_)) => {
            return Outcome::refuse(ErrorEnv::new(
                op,
                "usage",
                "--json and --format are exclusive",
            ))
        }
        (true, None) => Format::Json,
        (false, f) => f.unwrap_or(Format::Text),
    };
    if format == Format::Pr && op != "trace" {
        return Outcome::refuse(ErrorEnv::new(
            op,
            "usage",
            "--format pr is accepted only by trace",
        ));
    }
    // §FS-cli.2 item 2: a relative `--store` resolves against the current
    // directory once, so no later step (a bundle's alternates file, a
    // subprocess run elsewhere) reads it against another directory.
    let store = match cli.store.map(std::path::absolute).transpose() {
        Ok(s) => s,
        Err(e) => return Outcome::refuse(ErrorEnv::new(op, "usage", format!("--store: {e}"))),
    };
    let g = Global {
        scope: cli.scope,
        store,
        offline: cli.offline,
        format,
    };
    match cli.verb {
        Verb::Init(a) => init::run(&g, a),
        Verb::Begin(a) => begin::run(&g, a),
        Verb::Keep(a) => keep::run(&g, a),
        Verb::Link(a) => link::run(&g, a),
        Verb::Trace(a) => trace::run(&g, a),
        Verb::Log(a) => log::run(&g, a),
        Verb::Show(a) => show::run(&g, a),
        Verb::Restore(a) => restore::run(&g, a),
        Verb::Verify(a) => verify::run(&g, a),
        Verb::Erase(a) => erase::run(&g, a),
        Verb::Reindex(a) => reindex::run(&g, a),
        Verb::Hook(a) => hook::run(&g, a),
        Verb::Replica(a) => replica::run(&g, a),
    }
}

/// The error codes of §FS-cli.6, besides verify finding codes; the
/// replica's sixteen last, all exit 1.
pub const ERROR_CODES: [&str; 36] = [
    "usage",
    "selector_invalid",
    "selector_ambiguous",
    "work_unrecorded",
    "path_missing",
    "scope_forbidden",
    "scope_unknown",
    "identity_conflict",
    "destination_exists",
    "custody_refused",
    "ownership_unknown",
    "inventory_changed",
    "bytes_missing",
    "disk_full",
    "io_failed",
    "loss_write_failed",
    "lock_failed",
    "source_unavailable",
    "witness_failed",
    "not_implemented",
    "replica_behind",
    "replica_diverged",
    "replica_home_regressed",
    "replica_refused",
    "origin_rewritten",
    "transport_failed",
    "protocol_unsupported",
    "protocol_violation",
    "policy_unpinned",
    "budget_exceeded",
    "unit_too_large",
    "epoch_control_invalid",
    "epoch_unaccepted",
    "record_rejected",
    "home_suspended",
    "origin_file_refused",
];

/// The usage codes, exit 2; every other error is exit 1. `scope_unknown` is
/// operational, a missing vault, except for an unknown name, which
/// [`named_target`] refuses with exit 2. §FS-cli.4 §FS-cli.3 item 4
pub fn exit_for(code: &str) -> i32 {
    match code {
        "usage" | "selector_invalid" | "selector_ambiguous" | "work_unrecorded"
        | "path_missing" | "scope_forbidden" | "identity_conflict" | "destination_exists" => 2,
        _ => 1,
    }
}

/// `histor.error.v1`: `{schema, operation, exit_code, code, detail,
/// candidates}`, on stderr in canonical JSON whatever `--format` says.
/// §FS-output.5
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorEnv {
    pub operation: String,
    pub exit_code: i32,
    pub code: &'static str,
    pub detail: String,
    pub candidates: Vec<String>,
}

impl ErrorEnv {
    pub fn new(operation: &str, code: &'static str, detail: impl Into<String>) -> ErrorEnv {
        debug_assert!(
            ERROR_CODES.contains(&code)
                || crate::store::FAILING.contains(&code)
                || crate::store::INFORMATIONAL.contains(&code),
            "unknown error code {code}"
        );
        ErrorEnv {
            operation: operation.to_string(),
            exit_code: exit_for(code),
            code,
            detail: detail.into(),
            candidates: Vec::new(),
        }
    }

    pub fn from_store(operation: &str, e: Error) -> ErrorEnv {
        ErrorEnv::new(operation, e.code, e.detail)
    }

    /// The same refusal under another exit, for a code whose exit depends on
    /// the case. §FS-cli.3 item 4
    pub fn with_exit(mut self, exit_code: i32) -> ErrorEnv {
        self.exit_code = exit_code;
        self
    }

    /// Authorized typed selectors for an ambiguous or malformed selector.
    pub fn with_candidates(mut self, mut candidates: Vec<String>) -> ErrorEnv {
        candidates.sort();
        candidates.dedup();
        self.candidates = candidates;
        self
    }

    pub fn to_value(&self) -> Value {
        json!({
            "schema": "histor.error.v1",
            "operation": self.operation,
            "exit_code": self.exit_code,
            "code": self.code,
            "detail": self.detail,
            "candidates": self.candidates,
        })
    }
}

/// The status of a result or of one item. §FS-output.3 item 2
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    // Declared weakest first, so the minimum is the weakest.
    Loss,
    Unheld,
    HeldDependent,
    Held,
    Noop,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Loss => "loss",
            Status::Unheld => "unheld",
            Status::HeldDependent => "held_dependent",
            Status::Held => "held",
            Status::Noop => "noop",
        }
    }

    fn holds(self) -> bool {
        matches!(self, Status::Held | Status::HeldDependent)
    }
}

/// A dependency row `{custodian, repository, base}`. §FS-output.3 item 5
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub custodian: String,
    pub repository: String,
    pub base: String,
}

/// An item row `{target, status, tree, policy, dependencies}`.
/// §FS-output.3 item 5
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub target: String,
    pub status: Status,
    pub tree: Option<ObjectId>,
    pub policy: Option<ObjectId>,
    pub dependencies: Vec<Dependency>,
}

/// `histor.result.v1`: `{schema, operation, status, record, receipt, items,
/// omitted, findings}`. §FS-output.3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultEnv {
    pub operation: String,
    pub status: Status,
    pub record: Option<RecordId>,
    pub receipt: Option<RecordId>,
    pub items: Vec<Item>,
    /// The record's omitted parts, as its body lists them. §FS-output.3 item 7
    pub omitted: Vec<Value>,
    pub findings: Vec<Finding>,
    /// The error of a `HEAD` that moved but could not be fsynced, reported
    /// beside this result. §FS-append.2 item 4
    pub unsynced: Option<ErrorEnv>,
}

impl ResultEnv {
    /// A call that appended `record`: the weakest item status, or `unheld`
    /// when no item holds bytes; the receipt only when every item holds.
    /// §FS-output.3 items 2-4 §DF-receipt-is-a-record
    pub fn appended(
        op: &str,
        record: RecordId,
        items: Vec<Item>,
        findings: Vec<Finding>,
    ) -> ResultEnv {
        let status = items
            .iter()
            .map(|i| i.status)
            .min()
            .unwrap_or(Status::Unheld);
        let receipt = (status.holds()).then(|| record.clone());
        ResultEnv::build(op, status, Some(record), receipt, items, findings)
    }

    /// A call that appended nothing: `record` names the existing record it
    /// matched, if any, and `receipt` is that record by the rule `appended`
    /// uses, so a result without items names none. §FS-output.3 items 2 and 4
    /// §DF-noop-receipt
    pub fn noop(
        op: &str,
        matched: Option<RecordId>,
        items: Vec<Item>,
        findings: Vec<Finding>,
    ) -> ResultEnv {
        let holds = !items.is_empty() && items.iter().all(|i| i.status.holds());
        let receipt = matched.clone().filter(|_| holds);
        ResultEnv::build(op, Status::Noop, matched, receipt, items, findings)
    }

    fn build(
        op: &str,
        status: Status,
        record: Option<RecordId>,
        receipt: Option<RecordId>,
        mut items: Vec<Item>,
        mut findings: Vec<Finding>,
    ) -> ResultEnv {
        items.sort_by(|a, b| a.target.cmp(&b.target));
        crate::store::sort_findings(&mut findings);
        ResultEnv {
            operation: op.to_string(),
            status,
            record,
            receipt,
            items,
            omitted: Vec::new(),
            findings,
            unsynced: None,
        }
    }

    /// The same result listing `omitted`, the record body's rows.
    /// §FS-output.3 item 7 §DF-receipt-lists-omissions
    pub fn with_omitted(mut self, omitted: Vec<Value>) -> ResultEnv {
        self.omitted = omitted;
        self
    }

    /// The same result reporting what the call enrolls and could not hold,
    /// each a `bytes_missing` finding; any one withholds the receipt.
    /// §FS-output.3 item 4 §FS-keep.7 item 4
    pub fn missing(mut self, findings: Vec<Finding>) -> ResultEnv {
        if !findings.is_empty() {
            self.receipt = None;
        }
        self.noting(findings)
    }

    /// The same result with findings that withhold nothing, such as a pull
    /// request's landing its checkout could not tell. §FS-output.3 item 6
    /// §FS-revisions.7 item 1
    pub fn noting(mut self, findings: Vec<Finding>) -> ResultEnv {
        self.findings.extend(findings);
        crate::store::sort_findings(&mut self.findings);
        self
    }

    /// The result of an append whose `HEAD` moved but could not be fsynced:
    /// the record stays named, the receipt is withheld, and the error goes
    /// beside it. §FS-append.2 item 4 §FS-output.3 item 4
    pub fn unsynced(mut self, op: &str, e: Option<Error>) -> ResultEnv {
        if let Some(e) = e {
            self.receipt = None;
            self.unsynced = Some(ErrorEnv::from_store(op, e));
        }
        self
    }

    pub fn to_value(&self) -> Value {
        let id = |o: &Option<ObjectId>| o.as_ref().map(ToString::to_string);
        let items: Vec<Value> = self
            .items
            .iter()
            .map(|i| {
                json!({
                    "target": i.target,
                    "status": i.status.as_str(),
                    "tree": id(&i.tree),
                    "policy": id(&i.policy),
                    "dependencies": i.dependencies.iter().map(|d| json!({
                        "custodian": d.custodian, "repository": d.repository, "base": d.base,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({
            "schema": "histor.result.v1",
            "operation": self.operation,
            "status": self.status.as_str(),
            "record": self.record.as_ref().map(ToString::to_string),
            "receipt": self.receipt.as_ref().map(ToString::to_string),
            "items": items,
            "omitted": self.omitted,
            "findings": self.findings.iter().map(Finding::to_value).collect::<Vec<_>>(),
        })
    }
}

/// What a verb returns: an exit code, the stdout bytes and an optional
/// error envelope for stderr. §AR-cli.2 item 3
#[derive(Debug)]
pub struct Outcome {
    pub exit: i32,
    pub stdout: Vec<u8>,
    /// Bytes copied to stdout after `stdout`, through one fixed buffer, as
    /// `show --raw` answers with an object's bytes. §FS-append.1 step 4
    pub stream: Option<Stream>,
    pub error: Option<ErrorEnv>,
    /// One line for stderr on success, outside the answer. §FS-cli.5 item 3
    pub note: Option<String>,
}

/// A reader an answer streams to stdout instead of holding.
pub struct Stream(Box<dyn std::io::Read>);

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Stream")
    }
}

impl Outcome {
    /// An answered read, exit 0.
    pub fn answer(stdout: Vec<u8>) -> Outcome {
        Outcome {
            exit: 0,
            stdout,
            stream: None,
            error: None,
            note: None,
        }
    }

    /// An answered read whose bytes are copied from `r` as they are written,
    /// never held whole. §FS-append.1 step 4
    pub fn streamed(r: impl std::io::Read + 'static) -> Outcome {
        Outcome {
            stream: Some(Stream(Box::new(r))),
            ..Outcome::answer(Vec::new())
        }
    }

    /// An error with nothing changed: stdout stays empty. §FS-cli.5 item 2
    pub fn refuse(e: ErrorEnv) -> Outcome {
        Outcome {
            exit: e.exit_code,
            stdout: Vec::new(),
            stream: None,
            error: Some(e),
            note: None,
        }
    }

    /// A call that changed the store always prints its result, receipt
    /// included, even when a later step failed. §FS-cli.5 item 1
    pub fn changed(g: &Global, result: &ResultEnv, later: Option<ErrorEnv>) -> Outcome {
        let later = result.unsynced.clone().or(later);
        Outcome {
            exit: later.as_ref().map_or(0, |e| e.exit_code.max(1)),
            stdout: emit(g, &result.to_value()),
            stream: None,
            error: later,
            note: None,
        }
    }

    /// Writes stdout, then the error envelope to stderr, and returns the exit.
    pub fn emit(self) -> i32 {
        let mut out = std::io::stdout().lock();
        let wrote = out
            .write_all(&self.stdout)
            .and_then(|_| match self.stream {
                Some(Stream(mut r)) => std::io::copy(&mut r, &mut out).map(drop),
                None => Ok(()),
            })
            .and_then(|_| out.flush());
        if let Some(e) = &self.error {
            let bytes = canonical::to_bytes(&e.to_value()).unwrap_or_default();
            let _ = std::io::stderr().write_all(&bytes);
        } else if let Some(n) = &self.note {
            let _ = writeln!(std::io::stderr(), "{n}");
        }
        if wrote.is_err() && self.exit == 0 {
            return 1;
        }
        self.exit
    }
}

/// Serializes a document in the selected form. §FS-output.1 §FS-output.2
pub fn emit(g: &Global, v: &Value) -> Vec<u8> {
    match g.format {
        Format::Json => canonical::to_bytes(v).expect("histor documents serialize canonically"),
        _ => render_text(v),
    }
}

/// An envelope as text: one `<field> <value>` line per scalar field in key
/// order, then one line per array row, the array's name and the row's
/// canonical JSON. §FS-output.1
pub fn render_text(v: &Value) -> Vec<u8> {
    let mut out = String::new();
    let Some(m) = v.as_object() else {
        out.push_str(&scalar(v));
        out.push('\n');
        return out.into_bytes();
    };
    let mut keys: Vec<&String> = m.keys().collect();
    keys.sort();
    for k in keys.iter().filter(|k| !m[k.as_str()].is_array()) {
        out.push_str(&format!("{k} {}\n", scalar(&m[k.as_str()])));
    }
    for k in keys.iter().filter(|k| m[k.as_str()].is_array()) {
        for row in m[k.as_str()].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "{k} {}\n",
                canonical::to_line(row).unwrap_or_default()
            ));
        }
    }
    out.into_bytes()
}

/// A string prints as itself unless it holds a control character; anything
/// else prints as canonical JSON.
fn scalar(v: &Value) -> String {
    match v {
        Value::String(s) if !s.chars().any(char::is_control) => s.clone(),
        _ => canonical::to_line(v).unwrap_or_default(),
    }
}

/// `${XDG_CONFIG_HOME:-~/.config}/histor/scopes/<name>.toml`. §FS-scope-file.1
pub fn scope_file_path(name: &str) -> Option<PathBuf> {
    config_home().map(|c| c.join("histor").join("scopes").join(format!("{name}.toml")))
}

/// The authorized scopes: `HISTOR_SCOPES`, comma-separated, or every scope
/// file when it is unset. Routing, not confinement. §FS-cli.3 item 1
pub fn authorized_scopes() -> Vec<String> {
    let mut out: Vec<String> = match std::env::var("HISTOR_SCOPES") {
        Ok(list) => list
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        Err(_) => config_home()
            .map(|c| c.join("histor").join("scopes"))
            .and_then(|d| std::fs::read_dir(d).ok())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".toml").map(str::to_string)
            })
            .filter(|n| valid_scope_name(n))
            .collect(),
    };
    out.sort();
    out.dedup();
    out
}

/// One resolved scope: its name, vault root and scope file, when known.
#[derive(Clone, Debug)]
pub struct Target {
    #[allow(dead_code)] // read by the verbs that need the scope file (T3)
    pub name: Option<String>,
    pub root: PathBuf,
    pub file: Option<ScopeFile>,
}

impl Target {
    /// Opens the vault withholding the carried set of the epoch control
    /// the scope file's `[replica]` names, verified before any read.
    /// §FS-replica.11 items 5-6
    pub fn open(&self, op: &str) -> Result<Store, ErrorEnv> {
        let withheld = replica_epoch::withheld(op, self.file.as_ref())?;
        let store = Store::open(&self.root).map_err(|e| ErrorEnv::from_store(op, e))?;
        Ok(store.with_withheld(withheld))
    }

    /// Opens the vault a write appends to: one whose `HEAD` carries the scope
    /// file's `scope_id`, or `scope_mismatch` before anything is read or
    /// appended. An unreadable `HEAD` is left to the append to report.
    /// §FS-cli.2 item 2 §DF-store-scope
    pub fn open_write(&self, op: &str) -> Result<Store, ErrorEnv> {
        let store = self.open(op)?;
        if let (Some(f), Ok(id)) = (&self.file, store.scope_id()) {
            if id.hex() != f.scope_id {
                return Err(ErrorEnv::new(
                    op,
                    "scope_mismatch",
                    format!(
                        "{} holds scope {}, not {}'s {}",
                        self.root.display(),
                        id.hex(),
                        f.name,
                        f.scope_id
                    ),
                ));
            }
        }
        Ok(store)
    }
}

pub fn named_target(g: &Global, op: &str, name: &str) -> Result<Target, ErrorEnv> {
    if !valid_scope_name(name) {
        return Err(ErrorEnv::new(
            op,
            "usage",
            format!("invalid scope name {name:?}"),
        ));
    }
    let root = match &g.store {
        Some(s) => s.clone(),
        None => default_root(name)
            .ok_or_else(|| ErrorEnv::new(op, "usage", "no data home: set HOME"))?,
    };
    let path = scope_file_path(name);
    // Neither a scope file nor a vault: the name is unknown, a usage error
    // asked before authorization. §FS-cli.3 item 4
    if !path.as_ref().is_some_and(|p| p.exists()) && !root.exists() {
        return Err(ErrorEnv::new(
            op,
            "scope_unknown",
            format!("unknown scope {name}: no scope file and no vault"),
        )
        .with_exit(2));
    }
    if !authorized_scopes().iter().any(|s| s == name) {
        return Err(ErrorEnv::new(
            op,
            "scope_forbidden",
            format!("scope {name} is not authorized"),
        ));
    }
    let file = match path.map(std::fs::read_to_string) {
        Some(Ok(text)) => Some(
            policy::parse(&text)
                .map_err(|d| ErrorEnv::new(op, "usage", format!("scope file {name}: {d}")))?,
        ),
        _ => None,
    };
    Ok(Target {
        name: Some(name.to_string()),
        root,
        file,
    })
}

/// Whether a scope's vault matches an unqualified read, given its target.
pub type Probe<'a> = dyn Fn(&Target, &Store) -> bool + 'a;

/// Resolves the one scope a read answers from. `--scope` names it, `--store`
/// names a vault directly; otherwise exactly one authorized scope must
/// match, and `probe` (when given) decides which scopes match. `Ok(None)`
/// means no authorized scope matched. An `at` cut that no probed chain holds
/// is refused as it is under `--scope`, never read as absence.
/// §FS-cli.3 §FS-identifiers.7 item 3
pub fn resolve_read(
    g: &Global,
    op: &str,
    at: Option<&str>,
    probe: Option<&Probe<'_>>,
) -> Result<Option<Target>, ErrorEnv> {
    if let Some(name) = &g.scope {
        return named_target(g, op, name).map(Some);
    }
    if let Some(store) = &g.store {
        return Ok(Some(Target {
            name: None,
            root: store.clone(),
            file: None,
        }));
    }
    let scopes = authorized_scopes();
    match (scopes.len(), probe) {
        (0, _) => Err(ErrorEnv::new(
            op,
            "scope_unknown",
            "no authorized scope; run histor init",
        )),
        (1, _) => named_target(g, op, &scopes[0]).map(Some),
        (_, None) => Err(ErrorEnv::new(
            op,
            "usage",
            "several authorized scopes: name one with --scope",
        )),
        (_, Some(probe)) => {
            let mut hits = Vec::new();
            let mut at_held = at.is_none();
            for name in &scopes {
                // An unknown name among several matches nothing. §FS-cli.3 item 3
                let t = match named_target(g, op, name) {
                    Err(e) if e.code == "scope_unknown" => continue,
                    t => t?,
                };
                // A failing epoch control refuses, never passed over. §FS-replica.11 item 5
                let Some(s) = replica_epoch::probed(t.open(op))? else {
                    continue;
                };
                // Only a chain that holds the cut is probed. §FS-identifiers.7 item 3
                if at.is_some() && cut(op, &s, at).is_err_and(|e| e.code == "selector_invalid") {
                    continue;
                }
                at_held = true;
                if probe(&t, &s) {
                    hits.push(t);
                }
            }
            match hits.len() {
                0 if !at_held => Err(unheld_cut(op)),
                0 => Ok(None),
                1 => Ok(hits.pop()),
                // The candidates are the matching scopes, the names --scope
                // takes, as keep names them. §FS-identifiers.7 item 1
                _ => Err(ErrorEnv::new(
                    op,
                    "selector_ambiguous",
                    "the selector matches in several scopes: name one with --scope",
                )
                .with_candidates(hits.into_iter().filter_map(|t| t.name).collect())),
            }
        }
    }
}

/// Whether a read probe's refusal still names the scope: a selector that is
/// ambiguous there must be refused with its candidates, exit 2, not read as
/// absent because several scopes are authorized. §FS-identifiers.7 item 1
pub fn ambiguous_in(e: &ErrorEnv) -> bool {
    e.code == "selector_ambiguous"
}

/// Parses a selector, refusing with exit 2 and typed candidates.
pub fn parse_selector(op: &str, s: &str) -> Result<Selector, ErrorEnv> {
    selectors::parse(s)
        .map_err(|r| ErrorEnv::new(op, "selector_invalid", r.detail).with_candidates(r.candidates))
}

/// Bare hex refused by a command that takes no `--repo`, so the hint is the
/// typed form alone. §FS-identifiers.3 item 3 §DF-selector-hints
pub fn bare_hex_refused(op: &str, hex: &str) -> ErrorEnv {
    ErrorEnv::new(
        op,
        "selector_invalid",
        format!("bare hex is no {op} selector; write git:{hex}"),
    )
}

/// Parses the value of an option that takes one selector form, `form` as a
/// refusal names it. Any other value is refused naming that form, never with
/// the positional selector's hints; a value `typed` as the form keeps its own
/// reason after it. §FS-identifiers.2 item 4
pub fn option_value<T>(
    op: &str,
    flag: &str,
    form: &str,
    text: &str,
    typed: bool,
    pick: impl FnOnce(Selector) -> Option<T>,
) -> Result<T, ErrorEnv> {
    let refuse =
        |why: String| ErrorEnv::new(op, "selector_invalid", format!("{flag} takes {form}{why}"));
    match selectors::parse(text) {
        Ok(sel) => pick(sel).ok_or_else(|| refuse(format!(", not {text:?}"))),
        Err(r) if typed => Err(refuse(format!(": {}", r.detail))),
        Err(_) => Err(refuse(format!(", not {text:?}"))),
    }
}

/// `--at`'s value: a record id, abbreviated to no fewer than 12 digits.
/// §FS-trace.3 §FS-identifiers.2 item 4
pub fn at_record(op: &str, at: &str) -> Result<HexRef, ErrorEnv> {
    let typed = at.starts_with("record:");
    option_value(
        op,
        "--at",
        "record:<12-64 lowercase hex>",
        at,
        typed,
        |s| match s {
            Selector::Record(h) => Some(h),
            _ => None,
        },
    )
}

/// Each `--code-base` names a readable git repository, checked before
/// anything is read or written. §FS-identifiers.5 item 5
pub fn code_bases(op: &str, bases: &[PathBuf]) -> Result<(), ErrorEnv> {
    match bases
        .iter()
        .find(|b| crate::git::cli::run(b, &["rev-parse", "--git-dir"]).is_err())
    {
        Some(b) => Err(ErrorEnv::new(
            op,
            "usage",
            format!("--code-base {b:?} is no readable git repository"),
        )),
        None => Ok(()),
    }
}

/// Resolves a record selector within a chain, newest first: a full id or a
/// unique abbreviation. `Ok(None)` when nothing matches. §FS-identifiers.3
pub fn resolve_record(
    op: &str,
    h: &HexRef,
    chain: &[(RecordId, Record)],
) -> Result<Option<RecordId>, ErrorEnv> {
    let ids = chain.iter().map(|(id, _)| id.hex());
    match match_prefix(h.digits(), ids) {
        Match::One(hex) => Ok(RecordId::from_hex(&hex)),
        Match::Nothing => Ok(None),
        Match::Ambiguous(all) => Err(ambiguous(
            op,
            all.iter().map(|h| format!("record:{h}")).collect(),
        )),
    }
}

/// Resolves an object selector among the objects a chain references.
pub fn resolve_object(
    op: &str,
    h: &HexRef,
    chain: &[(RecordId, Record)],
) -> Result<Option<ObjectId>, ErrorEnv> {
    let referenced = Store::referenced(chain);
    match match_prefix(h.digits(), referenced.iter().map(ObjectId::hex)) {
        Match::One(hex) => Ok(ObjectId::from_hex(&hex)),
        Match::Nothing => Ok(None),
        Match::Ambiguous(all) => Err(ambiguous(
            op,
            all.iter().map(|h| format!("object:{h}")).collect(),
        )),
    }
}

fn ambiguous(op: &str, candidates: Vec<String>) -> ErrorEnv {
    ErrorEnv::new(
        op,
        "selector_ambiguous",
        "the abbreviation matches several ids",
    )
    .with_candidates(candidates)
}

/// The refusal of an `--at` that names no record of the chain, with or
/// without `--scope`. §FS-trace.3 §FS-identifiers.7 item 3
fn unheld_cut(op: &str) -> ErrorEnv {
    ErrorEnv::new(op, "selector_invalid", "--at names no record of the chain")
}

/// The chain a read answers from: `HEAD`, or the `--at` cut, which must be
/// a record of the chain. Returns the start and the chain, newest first.
/// §FS-trace.3
pub fn cut(
    op: &str,
    store: &Store,
    at: Option<&str>,
) -> Result<(RecordId, Vec<(RecordId, Record)>), ErrorEnv> {
    let head = store.head().map_err(|e| ErrorEnv::from_store(op, e))?;
    let chain = store
        .chain(&head)
        .map_err(|e| ErrorEnv::from_store(op, e))?;
    let Some(at) = at else {
        return Ok((head, chain));
    };
    let h = at_record(op, at)?;
    let start = resolve_record(op, &h, &chain)?.ok_or_else(|| unheld_cut(op))?;
    let pos = chain.iter().position(|(id, _)| id == &start).unwrap_or(0);
    Ok((start, chain[pos..].to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rid(c: char) -> RecordId {
        RecordId::from_hex(&c.to_string().repeat(64)).unwrap()
    }

    fn item(t: &str, status: Status) -> Item {
        Item {
            target: t.into(),
            status,
            tree: None,
            policy: None,
            dependencies: vec![],
        }
    }

    #[test]
    fn result_status_is_the_weakest_item_and_receipt_needs_custody() {
        let r = ResultEnv::appended(
            "keep",
            rid('a'),
            vec![item("b", Status::Held), item("a", Status::HeldDependent)],
            vec![],
        );
        assert_eq!(
            (r.status, r.receipt.clone()),
            (Status::HeldDependent, Some(rid('a')))
        );
        assert_eq!(r.items[0].target, "a", "items sort by target");
        let r = ResultEnv::appended(
            "keep",
            rid('a'),
            vec![item("a", Status::Held), item("b", Status::Loss)],
            vec![],
        );
        assert_eq!((r.status, r.receipt), (Status::Loss, None));
        let r = ResultEnv::appended("init", rid('a'), vec![], vec![]);
        assert_eq!((r.status, r.receipt), (Status::Unheld, None));
        let r = ResultEnv::noop("reindex", Some(rid('b')), vec![], vec![]);
        assert_eq!((r.status, r.receipt.clone()), (Status::Noop, None));
        let r = ResultEnv::noop(
            "keep",
            Some(rid('c')),
            vec![item("a", Status::Held)],
            vec![],
        );
        assert_eq!(
            (r.status, r.receipt.clone()),
            (Status::Noop, Some(rid('c')))
        );
        let r = ResultEnv::noop("reindex", Some(rid('b')), vec![], vec![]);
        let v = r.to_value();
        assert_eq!(v["schema"], "histor.result.v1");
        assert_eq!(v["record"], json!(rid('b').to_string()));
    }

    #[test]
    fn exit_codes_follow_the_error_class() {
        for c in [
            "usage",
            "selector_invalid",
            "selector_ambiguous",
            "identity_conflict",
            "scope_forbidden",
        ] {
            assert_eq!(exit_for(c), 2, "{c}");
        }
        for c in [
            "not_implemented",
            "bytes_missing",
            "record_hash_mismatch",
            "lock_failed",
            "scope_unknown",
        ] {
            assert_eq!(exit_for(c), 1, "{c}");
        }
        let e = ErrorEnv::new("show", "selector_invalid", "x")
            .with_candidates(vec!["pr:#1".into(), "issue:#1".into()]);
        assert_eq!(
            String::from_utf8(canonical::to_bytes(&e.to_value()).unwrap()).unwrap(),
            "{\"candidates\":[\"issue:#1\",\"pr:#1\"],\"code\":\"selector_invalid\",\"detail\":\"x\",\"exit_code\":2,\"operation\":\"show\",\"schema\":\"histor.error.v1\"}\n"
        );
    }

    #[test]
    fn text_prints_scalars_then_array_rows() {
        let v = json!({"b": [{"x": 1}, "y"], "a": "plain", "c": null, "d": "line\nbreak"});
        assert_eq!(
            String::from_utf8(render_text(&v)).unwrap(),
            "a plain\nc null\nd \"line\\nbreak\"\nb {\"x\":1}\nb \"y\"\n"
        );
    }

    #[test]
    fn a_changed_store_prints_its_result_even_on_error() {
        let g = Global {
            scope: None,
            store: None,
            offline: false,
            format: Format::Json,
        };
        let r = ResultEnv::appended("keep", rid('c'), vec![item("t", Status::Held)], vec![]);
        let o = Outcome::changed(&g, &r, Some(ErrorEnv::new("keep", "witness_failed", "x")));
        assert_eq!(o.exit, 1);
        assert!(!o.stdout.is_empty());
        assert!(Outcome::refuse(ErrorEnv::new("keep", "usage", "x"))
            .stdout
            .is_empty());
    }

    #[test]
    fn global_format_rules() {
        let run = |args: &[&str]| match parse(args.iter().map(OsString::from)) {
            Ok(cli) => dispatch(cli),
            Err(o) => o,
        };
        let o = run(&["histor", "--json", "--format", "json", "reindex"]);
        assert_eq!((o.exit, o.error.unwrap().code), (2, "usage"));
        let o = run(&["histor", "log", "--format", "pr"]);
        assert_eq!((o.exit, o.error.unwrap().code), (2, "usage"));
        let o = run(&["histor", "log", "--kind", "capture"]);
        assert_eq!((o.exit, o.error.clone().unwrap().code), (2, "usage"));
        assert_eq!(o.error.unwrap().operation, "log");
        let o = run(&[
            "histor",
            "erase",
            &format!("record:{}", "a".repeat(64)),
            "--reason",
            "x",
        ]);
        // Refused before any scope is read. §FS-erase.1 item 1
        assert_eq!((o.exit, o.error.unwrap().code), (2, "selector_invalid"));
    }
}
