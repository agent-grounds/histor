//! `histor init S [--plan-root DIR]... [--repo DIR]... [--sources
//! agents|rhei|both]`: create a scope's vault, its genesis record and its
//! scope file. Installs no hooks and writes no repository config. §FS-init

use std::fs;
use std::path::{Path, PathBuf};

use clap::ValueEnum;

use super::{authorized_scopes, scope_file_path, ErrorEnv, Global, Outcome, ResultEnv};
use crate::git;
use crate::model::ids::ScopeId;
use crate::model::policy::{self, valid_scope_name, Repository, ScopeFile, Sources};
use crate::store::vault::{default_root, Vault};
use crate::store::{chain, random_hex, Error, Store};

const OP: &str = "init";

/// `--sources`. §FS-init.1 item 4
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SourcesArg {
    Agents,
    Rhei,
    Both,
}

#[derive(clap::Args, Debug)]
pub struct Args {
    /// The scope name: lowercase letters, digits and `-`, starting with a letter.
    #[arg(value_name = "S")]
    pub scope: String,
    /// A plan root of the scope's `local` origin.
    #[arg(long = "plan-root", value_name = "DIR")]
    pub plan_root: Vec<PathBuf>,
    /// A checkout to enroll as a repository.
    #[arg(long, value_name = "DIR")]
    pub repo: Vec<PathBuf>,
    /// The sources to enroll; none without it.
    #[arg(long, value_enum)]
    pub sources: Option<SourcesArg>,
}

fn usage(detail: impl Into<String>) -> ErrorEnv {
    ErrorEnv::new(OP, "usage", detail)
}

fn conflict(detail: impl Into<String>) -> ErrorEnv {
    ErrorEnv::new(OP, "identity_conflict", detail)
}

fn store_err(e: Error) -> ErrorEnv {
    ErrorEnv::from_store(OP, e)
}

/// The settings an init requests, compared on a repeat. §FS-init.2
#[derive(Debug, PartialEq, Eq)]
struct Requested {
    sources: Sources,
    plan_roots: Vec<String>,
    repo_paths: Vec<String>,
}

fn utf8(p: &Path) -> Result<String, ErrorEnv> {
    p.to_str()
        .map(str::to_string)
        .ok_or_else(|| usage(format!("{} is not UTF-8", p.display())))
}

/// A table name for a repository, from its directory name.
fn repo_name(path: &Path, taken: &[Repository]) -> String {
    let base: String = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base = if base.starts_with(|c: char| c.is_ascii_lowercase()) {
        base
    } else {
        format!("repo-{base}")
    };
    let mut name = base.clone();
    let mut n = 2;
    while taken.iter().any(|r| r.name == name) {
        name = format!("{base}-{n}");
        n += 1;
    }
    name
}

fn requested(a: &Args) -> Result<(Requested, Vec<(PathBuf, String)>), ErrorEnv> {
    let sources = match a.sources {
        None => Sources::None,
        Some(SourcesArg::Agents) => Sources::Agents,
        Some(SourcesArg::Rhei) => Sources::Rhei,
        Some(SourcesArg::Both) => Sources::Both,
    };
    let mut plan_roots = Vec::new();
    for p in &a.plan_root {
        let abs = std::path::absolute(p).map_err(|e| usage(format!("{}: {e}", p.display())))?;
        plan_roots.push(utf8(&abs)?);
    }
    plan_roots.sort();
    plan_roots.dedup();
    let mut repos = Vec::new();
    for p in &a.repo {
        let canonical =
            fs::canonicalize(p).map_err(|e| usage(format!("--repo {}: {e}", p.display())))?;
        let format = git::cli::object_format(&canonical).map_err(|d| {
            usage(format!(
                "--repo {} is not a readable git checkout: {d}",
                p.display()
            ))
        })?;
        repos.push((canonical, format));
    }
    repos.sort();
    repos.dedup();
    let mut repo_paths = Vec::new();
    for (p, _) in &repos {
        repo_paths.push(utf8(p)?);
    }
    Ok((
        Requested {
            sources,
            plan_roots,
            repo_paths,
        },
        repos,
    ))
}

fn settings_of(f: &ScopeFile) -> Requested {
    let mut repo_paths: Vec<String> = f
        .repositories
        .iter()
        .flat_map(|r| r.paths.clone())
        .collect();
    repo_paths.sort();
    Requested {
        sources: f.sources,
        plan_roots: f.plan_roots.clone(),
        repo_paths,
    }
}

/// Writes the scope file through a staged file and a rename.
fn write_scope_file(path: &Path, text: &str) -> Result<(), ErrorEnv> {
    let dir = path.parent().ok_or_else(|| usage("no scope directory"))?;
    fs::create_dir_all(dir).map_err(|e| store_err(Error::io("scope directory", e)))?;
    let staged = dir.join(format!(".{}.tmp", random_hex(8).map_err(store_err)?));
    let write = || -> std::io::Result<()> {
        let mut f = fs::File::create(&staged)?;
        std::io::Write::write_all(&mut f, text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&staged, path)?;
        fs::File::open(dir)?.sync_all()
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&staged);
        store_err(Error::io("scope file", e))
    })
}

pub fn run(g: &Global, a: Args) -> Outcome {
    match init(g, a) {
        Ok(o) => o,
        Err(e) => Outcome::refuse(e),
    }
}

fn init(g: &Global, a: Args) -> Result<Outcome, ErrorEnv> {
    let name = a.scope.clone();
    if !valid_scope_name(&name) {
        return Err(usage(format!("invalid scope name {name:?}")));
    }
    if g.scope.as_ref().is_some_and(|s| s != &name) {
        return Err(usage("--scope names another scope than init's S"));
    }
    if std::env::var_os("HISTOR_SCOPES").is_some() && !authorized_scopes().contains(&name) {
        return Err(ErrorEnv::new(
            OP,
            "scope_forbidden",
            format!("scope {name} is not in HISTOR_SCOPES"),
        ));
    }
    let root = match &g.store {
        Some(s) => s.clone(),
        None => default_root(&name).ok_or_else(|| usage("no data home: set HOME"))?,
    };
    let file_path = scope_file_path(&name).ok_or_else(|| usage("no config home: set HOME"))?;
    let (want, repos) = requested(&a)?;

    // §FS-init.2: an existing scope file must match every requested setting.
    let mut changed = false;
    let scope_id = match fs::read_to_string(&file_path) {
        Ok(text) => {
            let existing =
                policy::parse(&text).map_err(|d| conflict(format!("existing scope file: {d}")))?;
            if existing.name != name || settings_of(&existing) != want {
                return Err(conflict(format!("scope {name} exists with other settings")));
            }
            existing.scope_id
        }
        Err(_) => {
            if Vault::exists(&root) {
                return Err(conflict(format!(
                    "a vault exists at {} without a scope file",
                    root.display()
                )));
            }
            // A plan root is a rhei source. §FS-init.1 item 3 §DF-origin-needs-rhei
            if !want.plan_roots.is_empty() && !matches!(want.sources, Sources::Rhei | Sources::Both)
            {
                return Err(usage(
                    "--plan-root needs rhei enrolled: pass --sources rhei or --sources both",
                ));
            }
            let scope_id = random_hex(16).map_err(store_err)?;
            let mut declared: Vec<Repository> = Vec::new();
            for (path, format) in &repos {
                declared.push(Repository {
                    name: repo_name(path, &declared),
                    id: format!("local:{}", random_hex(16).map_err(store_err)?),
                    aliases: Vec::new(),
                    paths: vec![utf8(path)?],
                    object_format: format.clone(),
                });
            }
            let origin_id = random_hex(16).map_err(store_err)?;
            let text = policy::render_generic(
                &scope_id,
                &name,
                want.sources,
                &origin_id,
                &want.plan_roots,
                &declared,
                std::env::var("HOME")
                    .ok()
                    .filter(|h| h.starts_with('/'))
                    .as_deref(),
            );
            write_scope_file(&file_path, &text)?;
            changed = true;
            scope_id
        }
    };
    let scope =
        ScopeId::from_hex(&scope_id).ok_or_else(|| conflict("scope_id is not 32 hex digits"))?;

    // §FS-init.1 item 1: the vault and its genesis, or the existing one matched.
    let vault = if Vault::exists(&root) {
        Vault::open(&root).map_err(store_err)?
    } else {
        changed = true;
        Vault::create(&root).map_err(store_err)?
    };
    let genesis = if vault.head_file().exists() {
        let store = Store::open(&root).map_err(store_err)?;
        let head = store.head().map_err(store_err)?;
        let chain = store.chain(&head).map_err(store_err)?;
        let (id, first) = chain
            .last()
            .ok_or_else(|| conflict("the vault has no genesis"))?;
        if first.scope != scope {
            return Err(conflict(format!(
                "the vault at {} belongs to another scope",
                root.display()
            )));
        }
        id.clone()
    } else {
        changed = true;
        chain::genesis(&vault, &scope).map_err(store_err)?
    };
    let result = if changed {
        ResultEnv::appended(OP, genesis, vec![], vec![])
    } else {
        ResultEnv::noop(OP, Some(genesis), vec![], vec![])
    };
    Ok(Outcome::changed(g, &result, None))
}
