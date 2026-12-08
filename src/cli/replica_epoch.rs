//! A reader's check of a replica epoch's control. The scope file's
//! `[replica]` table names the epoch directory, the pinned verifier and the
//! epoch; the control is read once through the safe opener, verified as a
//! private copy in the reader's own environment, and bound to the scope
//! file's `scope_id` and epoch, and its carried set is handed to the store
//! before any read, so `store`, `sources` and `restore` never learn of
//! `replica`. A missing or invalid control refuses the read; nothing falls
//! back to the chain alone. §FS-replica.11 item 5 §FS-scope-file.3 item 6
//! §AR-crate.3

use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use super::ErrorEnv;
use crate::model::policy::ScopeFile;
use crate::replica::epoch::Control;
use crate::replica::state_frame::{SIG_CAP, STATEMENT_CAP};
use crate::store::safe::{self, Refusal, Rule};
use crate::store::withheld::Withheld;
use crate::store::{fsync_dir, random_hex, Error, Store};
use crate::witness::verifier::{self, Auth, Env};

/// The epoch directory's fixed names. §FS-scope-file.3 item 6
pub const CONTROL: &str = "epoch.json";
const SIG: &str = "epoch.json.sig";
/// What a package's `epoch/` holds besides the control. §FS-restore.6
const EVIDENCE: [&str; 2] = ["witness.jsonl", "manifest.json"];

/// A control the reader verified, from the epoch directory `dir`, and the
/// bytes it was verified from.
pub struct Epoch {
    pub dir: PathBuf,
    pub control: Control,
    statement: Vec<u8>,
    sig: Vec<u8>,
}

/// The rest of an epoch package, each file opened through the safe opener
/// before anything is staged, and streamed when it is. §FS-restore.6
pub struct Evidence(Vec<(&'static str, File)>);

/// `epoch_control_invalid`, exit 1. §FS-replica.11 item 5
pub fn invalid(op: &str, why: impl std::fmt::Display) -> ErrorEnv {
    ErrorEnv::new(
        op,
        "epoch_control_invalid",
        format!("the epoch's control is not valid: {why}"),
    )
}

/// One file of the epoch directory, opened through the safe opener: a
/// regular file, never a symlink or a FIFO. §FS-replica.9 item 2
fn open(path: &Path) -> Result<File, String> {
    let name = path.display();
    safe::open(path, Rule::default())
        .map(|(f, _)| f)
        .map_err(|r| match r {
            Refusal::Case(c) => format!("{name} is refused: {}", c.as_str()),
            Refusal::Io(e) => format!("{name}: {e}"),
        })
}

/// One file of the epoch directory, read once, at most `cap` bytes.
fn read(path: &Path, cap: usize) -> Result<Vec<u8>, String> {
    safe::read_capped(open(path)?, cap as u64).map_err(|e| format!("{}: {e}", path.display()))
}

/// A fresh directory only its owner may open, under the system's temporary
/// directory, removed when dropped. §FS-replica.11 item 5
struct Private(PathBuf);

impl Private {
    fn new() -> io::Result<Private> {
        let tag = random_hex(8).map_err(|e| io::Error::other(e.detail))?;
        let dir = std::env::temp_dir().join(format!("histor-epoch-{tag}"));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Private(dir))
    }

    /// Writes `bytes` as `name`, a new file only its owner may read.
    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let path = self.0.join(name);
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        f.write_all(bytes)?;
        Ok(path)
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs `pin` on a private copy of `statement` and `sig`, never on the
/// epoch directory, so what it authenticates is exactly what is parsed.
/// §FS-replica.11 item 5
fn verified(pin: &str, statement: &[u8], sig: &[u8]) -> Result<(), String> {
    let staged = || -> io::Result<(Private, PathBuf)> {
        let p = Private::new()?;
        let path = p.write(CONTROL, statement)?;
        p.write(SIG, sig)?;
        Ok((p, path))
    };
    let (_private, path) = staged().map_err(|e| format!("its private copy: {e}"))?;
    match verifier::run(pin, &path, Env::Inherited) {
        Auth::Accepted => Ok(()),
        Auth::Rejected => Err("the control verifier rejected its signature".into()),
        Auth::NotRun => Err("the control verifier never ran".into()),
    }
}

/// Checks the control a scope file's `[replica]` names, or `None` for a
/// scope file without one: both files read once, the pinned verifier run
/// on a private copy in the caller's environment, then exactly those bytes
/// parsed and bound to `scope_id` and to the pinned epoch.
/// §FS-replica.11 item 5 §FS-scope-file.3 item 6
pub fn check(file: &ScopeFile) -> Result<Option<Epoch>, String> {
    let Some(replica) = &file.replica else {
        return Ok(None);
    };
    let dir = replica.control.clone();
    let statement = read(&dir.join(CONTROL), STATEMENT_CAP)?;
    let sig = read(&dir.join(SIG), SIG_CAP)?;
    verified(&replica.verifier, &statement, &sig)?;
    let control = Control::from_bytes(&statement).map_err(|m| m.0.to_string())?;
    if control.scope.hex() != file.scope_id {
        return Err("it names another scope than the scope file's scope_id".into());
    }
    if control.epoch != replica.epoch {
        return Err(format!(
            "it binds epoch {}, not the scope file's epoch {}",
            control.epoch, replica.epoch
        ));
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

/// A probe's open of one scope among several: a vault that does not open
/// is passed over, but a replica epoch whose control fails refuses the
/// read, which never answers from the other scopes instead.
/// §FS-replica.11 item 5
pub fn probed(opened: Result<Store, ErrorEnv>) -> Result<Option<Store>, ErrorEnv> {
    match opened {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.code == "epoch_control_invalid" => Err(e),
        Err(_) => Ok(None),
    }
}

impl Epoch {
    /// The rest of an epoch package's control, its witness file and the
    /// signer's manifest, each opened through the safe opener before
    /// anything is staged: a missing or refused one refuses the restore.
    /// §FS-restore.6
    pub fn evidence(&self, op: &str) -> Result<Evidence, ErrorEnv> {
        let opened = EVIDENCE
            .iter()
            .map(|name| Ok((*name, open(&self.dir.join(name))?)))
            .collect::<Result<_, String>>();
        opened.map(Evidence).map_err(|why| invalid(op, why))
    }

    /// Writes `epoch/` into the staging `stage`: the verified control and
    /// signature, byte for byte, and the evidence streamed with no size
    /// limit of its own; then syncs `epoch/` and `stage`, so the rename that
    /// publishes the package carries both parts. §FS-restore.6
    pub fn stage(&self, stage: &Path, evidence: Evidence) -> Result<(), Error> {
        let dir = stage.join("epoch");
        fs::create_dir(&dir).map_err(|e| Error::io("create epoch", e))?;
        let create = |name: &str| File::create_new(dir.join(name));
        let fail = |e| Error::io("stage epoch", e);
        for (name, bytes) in [(CONTROL, &self.statement), (SIG, &self.sig)] {
            let mut f = create(name).map_err(fail)?;
            f.write_all(bytes)
                .and_then(|()| f.sync_all())
                .map_err(fail)?;
        }
        for (name, mut src) in evidence.0 {
            let mut f = create(name).map_err(fail)?;
            io::copy(&mut src, &mut f)
                .and_then(|_| f.sync_all())
                .map_err(fail)?;
        }
        fsync_dir(&dir)?;
        fsync_dir(stage)
    }
}
