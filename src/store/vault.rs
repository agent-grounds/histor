//! Vault paths, `VAULT_FORMAT`, create and open, mode 0700, and the default
//! root under `${XDG_DATA_HOME:-~/.local/share}/histor/<scope>/`; a replica
//! vault's creation with its explicit modes. §FS-vault.1 §AR-store

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use super::{ensure_dir, fsync_dir, publish_file, Error};
use crate::model::ids::ScopeId;

/// The one vault format this version reads and writes. §FS-vault.1
pub const VAULT_FORMAT: &str = "histor.vault.v1\n";

/// The modes a replica vault creates every directory and file with,
/// explicitly and whatever the umask. §FS-replica.3 item 5
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modes {
    pub dir: u32,
    pub file: u32,
}

impl Modes {
    /// Directories 0750, which read 02750 under the site's setgid tree,
    /// and files 0640. §FS-replica.3 item 5
    pub const REPLICA: Modes = Modes {
        dir: 0o750,
        file: 0o640,
    };
}

/// A vault directory and its fixed layout. A replica vault carries its
/// modes; a local vault's files and directories follow the umask.
#[derive(Clone, Debug)]
pub struct Vault {
    root: PathBuf,
    modes: Option<Modes>,
}

/// `$XDG_DATA_HOME` when absolute, else `~/.local/share`.
pub fn data_home() -> Option<PathBuf> {
    xdg_home("XDG_DATA_HOME", ".local/share")
}

/// `$XDG_CONFIG_HOME` when absolute, else `~/.config`.
pub fn config_home() -> Option<PathBuf> {
    xdg_home("XDG_CONFIG_HOME", ".config")
}

fn xdg_home(var: &str, fallback: &str) -> Option<PathBuf> {
    match std::env::var_os(var).map(PathBuf::from) {
        Some(p) if p.is_absolute() => Some(p),
        _ => std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|h| h.is_absolute())
            .map(|h| h.join(fallback)),
    }
}

/// A replica epoch's vault in a receiving tree, `<tree>/<scope_id>.e<N>`:
/// the full 32-hex scope id, so two ids sharing a prefix never share a
/// directory, and the epoch's decimal number. §FS-replica.3 item 1
pub fn replica_root(tree: &Path, scope: &ScopeId, epoch: u64) -> PathBuf {
    tree.join(format!("{}.e{epoch}", scope.hex()))
}

/// The default vault of a scope name. §FS-init.1 item 1
pub fn default_root(scope: &str) -> Option<PathBuf> {
    data_home().map(|d| d.join("histor").join(scope))
}

impl Vault {
    /// A vault at `root`, unchecked; verify inspects a vault this way.
    pub fn at(root: &Path) -> Vault {
        Vault {
            root: root.to_path_buf(),
            modes: None,
        }
    }

    /// This vault, whose writers create every file and directory with
    /// `modes`. §FS-replica.3 item 5
    pub fn with_modes(self, modes: Modes) -> Vault {
        Vault {
            modes: Some(modes),
            ..self
        }
    }

    /// The explicit modes of a replica vault; `None` for a local one.
    pub fn modes(&self) -> Option<Modes> {
        self.modes
    }

    /// Creates or truncates a file to write, with the replica's file mode
    /// when set, as `File::create` does otherwise. §FS-replica.3 item 5
    pub fn create_file(&self, path: &Path) -> io::Result<File> {
        let mut o = OpenOptions::new();
        o.write(true).create(true).truncate(true);
        if let Some(m) = self.modes {
            o.mode(m.file);
        }
        o.open(path)
    }

    /// Creates one directory, with the replica's directory mode when set,
    /// as `fs::create_dir` does otherwise. §FS-replica.3 item 5
    pub fn create_dir(&self, path: &Path) -> io::Result<()> {
        match self.modes {
            Some(m) => fs::DirBuilder::new().mode(m.dir).create(path),
            None => fs::create_dir(path),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn format_file(&self) -> PathBuf {
        self.root.join("VAULT_FORMAT")
    }
    pub fn lock_file(&self) -> PathBuf {
        self.root.join("lock")
    }
    pub fn head_file(&self) -> PathBuf {
        self.root.join("HEAD")
    }
    pub fn objects(&self) -> PathBuf {
        self.root.join("objects").join("sha256")
    }
    pub fn records(&self) -> PathBuf {
        self.root.join("records").join("sha256")
    }
    pub fn refs_work(&self) -> PathBuf {
        self.root.join("refs").join("work")
    }
    pub fn index(&self) -> PathBuf {
        self.root.join("index")
    }
    pub fn tmp(&self) -> PathBuf {
        self.root.join("tmp")
    }

    /// Whether `root` holds a vault at all: `VAULT_FORMAT` or `HEAD`. A path
    /// holding neither, an empty directory included, is no vault.
    /// §FS-vault.1 §DF-no-vault
    pub fn exists(root: &Path) -> bool {
        root.join("VAULT_FORMAT").exists() || root.join("HEAD").exists()
    }

    /// Opens an existing vault of this format. No vault at `root` is
    /// `scope_unknown`; a vault with any other or no `VAULT_FORMAT` is
    /// `unsupported_version`. §FS-vault.1
    pub fn open(root: &Path) -> Result<Vault, Error> {
        let v = Vault::at(root);
        match fs::read(v.format_file()) {
            Ok(b) if b == VAULT_FORMAT.as_bytes() => Ok(v),
            Ok(_) => Err(Error::new(
                "unsupported_version",
                format!(
                    "{} is not {:?}",
                    v.format_file().display(),
                    VAULT_FORMAT.trim_end()
                ),
            )),
            Err(_) if !Vault::exists(root) => Err(Error::new(
                "scope_unknown",
                format!("no vault at {}", root.display()),
            )),
            Err(e) => Err(Error::new(
                "unsupported_version",
                format!("{}: {e}", v.format_file().display()),
            )),
        }
    }

    /// Creates the vault layout, mode 0700, with every directory durable.
    /// Genesis and `HEAD` are written by [`super::chain::genesis`].
    pub fn create(root: &Path) -> Result<Vault, Error> {
        let parent = root.parent().unwrap_or(Path::new("/"));
        fs::create_dir_all(parent).map_err(|e| Error::io("create vault parent", e))?;
        match fs::DirBuilder::new().mode(0o700).create(root) {
            Ok(()) => fsync_dir(parent)?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Error::io("create vault", e)),
        }
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))
            .map_err(|e| Error::io("chmod vault", e))?;
        Vault::at(root).lay_out()?;
        Vault::open(root)
    }

    /// Creates a replica epoch's vault at `root`, in a receiving tree that
    /// already exists: every directory with `modes.dir` and every file with
    /// `modes.file`, and no `chmod`, so the tree's setgid bit and group pass
    /// down. A retry after a crash completes what is there. Genesis and
    /// `HEAD` follow from the pinned scope id through
    /// [`super::chain::genesis`]. §FS-replica.3 items 1 and 5 §FS-vault.1
    pub fn create_replica(root: &Path, modes: Modes) -> Result<Vault, Error> {
        Vault::create_replica_root(root, modes)?;
        let v = Vault::at(root).with_modes(modes);
        v.lay_out()?;
        failpoint!("epoch.after_vault_create");
        Ok(Vault::open(root)?.with_modes(modes))
    }

    /// Creates a replica epoch's vault directory with `modes.dir`, durable
    /// in its parent: `true` when this call created it, `false` when it was
    /// there, so a refused first commit removes only a directory it made.
    /// §FS-replica.6 item 7
    pub fn create_replica_root(root: &Path, modes: Modes) -> Result<bool, Error> {
        match Vault::at(root).with_modes(modes).create_dir(root) {
            Ok(()) => match fsync_dir(root.parent().unwrap_or(Path::new("/"))) {
                Ok(()) => Ok(true),
                Err(e) => {
                    let _ = fs::remove_dir(root);
                    Err(e)
                }
            },
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(Error::io("create replica vault", e)),
        }
    }

    /// The layout below the root, each piece made only when missing.
    fn lay_out(&self) -> Result<(), Error> {
        for dir in [
            self.root.join("objects"),
            self.objects(),
            self.root.join("records"),
            self.records(),
            self.root.join("refs"),
            self.refs_work(),
            self.index(),
            self.tmp(),
        ] {
            ensure_dir(self, &dir)?;
        }
        if !self.lock_file().exists() {
            publish_file(self, &self.lock_file(), b"")?;
        }
        if !self.format_file().exists() {
            publish_file(self, &self.format_file(), VAULT_FORMAT.as_bytes())?;
        }
        Ok(())
    }
}
