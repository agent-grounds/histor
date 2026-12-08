//! A reader's check of a replica epoch's control. The scope file's
//! `[replica]` table names the epoch directory and the pinned verifier; the
//! control is read through the safe opener, verified in the reader's own
//! environment, read again unchanged and bound to the scope file's
//! `scope_id`, and its carried set is handed to the store before any read,
//! so `store`, `sources` and `restore` never learn of `replica`. A missing
//! or invalid control refuses the read; nothing falls back to the chain
//! alone. §FS-replica.11 item 5 §FS-scope-file.3 item 6 §AR-crate.3

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::ErrorEnv;
use crate::model::policy::ScopeFile;
use crate::replica::epoch::Control;
use crate::replica::state_frame::{SIG_CAP, STATEMENT_CAP};
use crate::store::safe::{self, Refusal, Rule};
use crate::store::withheld::Withheld;
use crate::store::{fsync_dir, Error};
use crate::witness::verifier::{self, Auth, Env};

/// The epoch directory's fixed names. §FS-scope-file.3 item 6
pub const CONTROL: &str = "epoch.json";
const SIG: &str = "epoch.json.sig";
/// What a package's `epoch/` holds besides the control. §FS-restore.6
const EVIDENCE: [(&str, u64); 2] = [("witness.jsonl", 64 << 20), ("manifest.json", 1 << 20)];

/// A control the reader verified, from the epoch directory `dir`, and the
/// bytes it was verified from.
pub struct Epoch {
    pub dir: PathBuf,
    pub control: Control,
    statement: Vec<u8>,
    sig: Vec<u8>,
}

/// `epoch_control_invalid`, exit 1. §FS-replica.11 item 5
pub fn invalid(op: &str, why: impl std::fmt::Display) -> ErrorEnv {
    ErrorEnv::new(
        op,
        "epoch_control_invalid",
        format!("the epoch's control is not valid: {why}"),
    )
}

/// One file of the epoch directory through the safe opener, at most `cap`
/// bytes. §FS-replica.9 item 2
fn read(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let name = path.display();
    let (f, _) = safe::open(path, Rule::default()).map_err(|r| match r {
        Refusal::Case(c) => format!("{name} is refused: {}", c.as_str()),
        Refusal::Io(e) => format!("{name}: {e}"),
    })?;
    safe::read_capped(f, cap).map_err(|e| format!("{name}: {e}"))
}

/// Checks the control a scope file's `[replica]` names, or `None` for a
/// scope file without one: both files read, the pinned verifier run on the
/// record in the caller's environment, both read again and unchanged, then
/// the record parsed and bound to `scope_id`. §FS-replica.11 item 5
pub fn check(file: &ScopeFile) -> Result<Option<Epoch>, String> {
    let Some((dir, pin)) = &file.replica else {
        return Ok(None);
    };
    let dir = PathBuf::from(dir);
    let path = dir.join(CONTROL);
    let both = || -> Result<_, String> {
        Ok((
            read(&path, STATEMENT_CAP as u64)?,
            read(&dir.join(SIG), SIG_CAP as u64)?,
        ))
    };
    let (statement, sig) = both()?;
    match verifier::run(pin, &path, Env::Inherited) {
        Auth::Accepted => {}
        Auth::Rejected => return Err("the control verifier rejected its signature".into()),
        Auth::NotRun => return Err("the control verifier never ran".into()),
    }
    if both()? != (statement.clone(), sig.clone()) {
        return Err("it changed while it was verified".into());
    }
    let control = Control::from_bytes(&statement).map_err(|m| m.0.to_string())?;
    if control.scope.hex() != file.scope_id {
        return Err("it names another scope than the scope file's scope_id".into());
    }
    Ok(Some(Epoch {
        dir,
        control,
        statement,
        sig,
    }))
}

/// The carried set every read of `file`'s vault withholds: empty without a
/// scope file or a `[replica]` table, and a refusal for a control that does
/// not verify. §FS-replica.11 items 5-6
pub fn withheld(op: &str, file: Option<&ScopeFile>) -> Result<Withheld, ErrorEnv> {
    match file.map(check).transpose() {
        Ok(e) => Ok(Withheld::verified(
            e.flatten().map(|e| e.control.carried).unwrap_or_default(),
        )),
        Err(why) => Err(invalid(op, why)),
    }
}

impl Epoch {
    /// The rest of an epoch package's control, its witness file and the
    /// signer's manifest, read through the safe opener before anything is
    /// staged: a missing one refuses the restore. §FS-restore.6
    pub fn evidence(&self, op: &str) -> Result<Vec<(&'static str, Vec<u8>)>, ErrorEnv> {
        EVIDENCE
            .iter()
            .map(|(name, cap)| Ok((*name, read(&self.dir.join(name), *cap)?)))
            .collect::<Result<_, String>>()
            .map_err(|why| invalid(op, why))
    }

    /// Writes `epoch/` into the staging `stage`: the verified control and
    /// signature, byte for byte, and the evidence. §FS-restore.6
    pub fn stage(&self, stage: &Path, evidence: &[(&str, Vec<u8>)]) -> Result<(), Error> {
        let dir = stage.join("epoch");
        fs::create_dir(&dir).map_err(|e| Error::io("create epoch", e))?;
        let files = [(CONTROL, &self.statement), (SIG, &self.sig)];
        for (name, bytes) in files
            .into_iter()
            .chain(evidence.iter().map(|(n, b)| (*n, b)))
        {
            let write = || {
                let mut f = fs::File::create_new(dir.join(name))?;
                f.write_all(bytes)?;
                f.sync_all()
            };
            write().map_err(|e| Error::io("stage epoch", e))?;
        }
        fsync_dir(&dir)
    }
}
