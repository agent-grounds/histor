//! Vault paths, `VAULT_FORMAT`, create and open, mode 0700, and the default
//! root under `${XDG_DATA_HOME:-~/.local/share}/histor/<scope>/`.
//! §FS-vault.1 §AR-store

use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use super::{ensure_dir, fsync_dir, publish_file, Error};

/// The one vault format this version reads and writes. §FS-vault.1
pub const VAULT_FORMAT: &str = "histor.vault.v1\n";

/// A vault directory and its fixed layout.
#[derive(Clone, Debug)]
pub struct Vault {
    root: PathBuf,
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

/// The default vault of a scope name. §FS-init.1 item 1
pub fn default_root(scope: &str) -> Option<PathBuf> {
    data_home().map(|d| d.join("histor").join(scope))
}

impl Vault {
    /// A vault at `root`, unchecked; verify inspects a vault this way.
    pub fn at(root: &Path) -> Vault {
        Vault {
            root: root.to_path_buf(),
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
        let v = Vault::at(root);
        for dir in [
            root.join("objects"),
            v.objects(),
            root.join("records"),
            v.records(),
            root.join("refs"),
            v.refs_work(),
            v.index(),
            v.tmp(),
        ] {
            ensure_dir(&dir)?;
        }
        if !v.lock_file().exists() {
            publish_file(&v, &v.lock_file(), b"")?;
        }
        if !v.format_file().exists() {
            publish_file(&v, &v.format_file(), VAULT_FORMAT.as_bytes())?;
        }
        Vault::open(root)
    }
}
