//! The scope file's typed form, its strict key check and the generic
//! defaults `init` writes. §FS-scope-file
//!
//! The effective `histor.policy.v1` object an observation retains is built by
//! the capture code that first needs it.

use toml::{Table, Value};

pub const SCOPE_SCHEMA: &str = "histor.scope.v1";

/// The harnesses histor's session adapter knows. §FS-scope-file.2
pub const AGENT_HARNESSES: [&str; 3] = ["claude-code", "codex", "antigravity"];

/// The coverage the rhei profiles require. §FS-scope-file.2
pub const RHEI_REQUIRE: [&str; 6] = [
    "workspace",
    "rhei-prompts",
    "accounting",
    "accounting-transcripts",
    "reviewed-code",
    "produced-code",
];

/// `init --sources`. §FS-init.1 item 4
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sources {
    None,
    Agents,
    Rhei,
    Both,
}

/// One enrolled repository, as `init --repo` writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub name: String,
    pub id: String,
    /// The names `--repo` also accepts for it. §FS-identifiers.5 item 1
    pub aliases: Vec<String>,
    pub paths: Vec<String>,
    pub object_format: String,
}

/// The parts of a scope file histor's core reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeFile {
    pub scope_id: String,
    pub name: String,
    pub sources: Sources,
    /// Plan roots of every origin, sorted.
    pub plan_roots: Vec<String>,
    pub repositories: Vec<Repository>,
    pub witness_mode: String,
    /// `[witness] verifier`, `<program>@sha256:<64hex>`. §FS-witness.4
    pub witness_verifier: Option<String>,
    /// `[replica] control` and `control_verifier`: the epoch directory and
    /// its pinned verifier. §FS-scope-file.3 item 6
    pub replica: Option<(String, String)>,
}

/// `S` is lowercase ASCII letters, digits and `-`, starting with a letter.
/// §FS-init.1
pub fn valid_scope_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[derive(Clone, Copy)]
enum Ty {
    Str(&'static [&'static str]),
    Bool,
    Strings(&'static [&'static str]),
    Table(&'static [(&'static str, Ty)]),
    /// A table of named tables, each with the given keys; the names are
    /// any when the set is empty.
    Named(&'static [&'static str], &'static [(&'static str, Ty)]),
}

const ANY: &[&str] = &[];

const ORIGIN: &[(&str, Ty)] = &[
    ("id", Ty::Str(ANY)),
    ("plan_roots", Ty::Strings(ANY)),
    ("exclude", Ty::Strings(ANY)),
];
const REPOSITORY: &[(&str, Ty)] = &[
    ("id", Ty::Str(ANY)),
    ("aliases", Ty::Strings(ANY)),
    ("paths", Ty::Strings(ANY)),
    ("object_format", Ty::Str(&["sha1", "sha256"])),
];
const CUSTODIAN: &[(&str, Ty)] = &[
    ("repository", Ty::Str(ANY)),
    ("refs", Ty::Strings(ANY)),
    ("retains", Ty::Str(&["observed-ancestors"])),
    ("locator", Ty::Str(ANY)),
];
/// `[agents.<harness>]`: where a harness keeps its session files.
/// §FS-scope-file.3 item 4
const AGENT: &[(&str, Ty)] = &[("locators", Ty::Strings(ANY))];
const TOP: &[(&str, Ty)] = &[
    ("schema", Ty::Str(&[SCOPE_SCHEMA])),
    ("scope_id", Ty::Str(ANY)),
    ("name", Ty::Str(ANY)),
    ("default_forge_host", Ty::Str(ANY)),
    (
        "sources",
        Ty::Table(&[
            ("rhei", Ty::Bool),
            ("agents", Ty::Strings(&AGENT_HARNESSES)),
            ("forge", Ty::Str(&["github"])),
            ("ephor", Ty::Bool),
            ("ephor_retirement_archive", Ty::Bool),
            ("akoe", Ty::Bool),
        ]),
    ),
    (
        "enrollment",
        Ty::Table(&[
            ("origins", Ty::Strings(ANY)),
            ("sessions", Ty::Str(&["accounting"])),
            ("instruction_files", Ty::Strings(ANY)),
        ]),
    ),
    ("agents", Ty::Named(&AGENT_HARNESSES, AGENT)),
    ("origins", Ty::Named(ANY, ORIGIN)),
    ("repositories", Ty::Named(ANY, REPOSITORY)),
    (
        "coverage",
        Ty::Table(&[
            ("profile", Ty::Str(&["agents-v1", "rhei-v1", "combined-v1"])),
            ("require", Ty::Strings(ANY)),
        ]),
    ),
    (
        "revisions",
        Ty::Table(&[
            (
                "roles",
                Ty::Strings(&["reviewed", "produced", "superseded"]),
            ),
            ("on_failure", Ty::Str(&["refuse", "warn"])),
            ("bundle", Ty::Str(&["self-contained", "thin"])),
            ("custodians", Ty::Strings(ANY)),
        ]),
    ),
    ("custodians", Ty::Named(ANY, CUSTODIAN)),
    (
        "links",
        Ty::Table(&[
            ("commit_trailer", Ty::Bool),
            ("pr_description", Ty::Bool),
            ("pr_models", Ty::Bool),
            ("pr_cost", Ty::Bool),
        ]),
    ),
    (
        "witness",
        Ty::Table(&[
            ("mode", Ty::Str(&["off", "append-only", "git-backup"])),
            ("path", Ty::Str(ANY)),
            ("verifier", Ty::Str(ANY)),
        ]),
    ),
    (
        "replica",
        Ty::Table(&[
            ("control", Ty::Str(ANY)),
            ("control_verifier", Ty::Str(ANY)),
        ]),
    ),
];

/// An unknown key or value refuses. §FS-scope-file.3 item 3
fn check(table: &Table, keys: &[(&str, Ty)], at: &str) -> Result<(), String> {
    for (key, value) in table {
        let path = if at.is_empty() {
            key.clone()
        } else {
            format!("{at}.{key}")
        };
        let Some((_, ty)) = keys.iter().find(|(k, _)| k == key) else {
            return Err(format!("unknown key {path}"));
        };
        let allowed = |s: &str, set: &[&str]| set.is_empty() || set.contains(&s);
        match (*ty, value) {
            (Ty::Str(set), Value::String(s)) if allowed(s, set) => {}
            (Ty::Bool, Value::Boolean(_)) => {}
            (Ty::Strings(set), Value::Array(a))
                if a.iter()
                    .all(|v| v.as_str().is_some_and(|s| allowed(s, set))) => {}
            (Ty::Table(inner), Value::Table(t)) => check(t, inner, &path)?,
            (Ty::Named(names, inner), Value::Table(t)) => {
                for (name, v) in t {
                    if !allowed(name, names) {
                        return Err(format!("unknown key {path}.{name}"));
                    }
                    let Value::Table(entry) = v else {
                        return Err(format!("{path}.{name} is a table"));
                    };
                    check(entry, inner, &format!("{path}.{name}"))?;
                }
            }
            _ => return Err(format!("invalid value for {path}")),
        }
    }
    Ok(())
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Parses and strictly checks a scope file.
pub fn parse(text: &str) -> Result<ScopeFile, String> {
    let table: Table = text
        .parse()
        .map_err(|e| format!("scope file is not TOML: {e}"))?;
    check(&table, TOP, "")?;
    let get = |k: &str| table.get(k).and_then(Value::as_str).map(str::to_string);
    let scope_id = get("scope_id").ok_or("scope_id is required")?;
    if !(scope_id.len() == 32 && super::ids::is_lower_hex(&scope_id)) {
        return Err("scope_id is 32 lowercase hex digits".into());
    }
    if get("schema").is_none() {
        return Err("schema is required".into());
    }
    let name = get("name").ok_or("name is required")?;
    let src = table.get("sources").and_then(Value::as_table);
    let rhei = src.and_then(|s| s.get("rhei")).and_then(Value::as_bool) == Some(true);
    let agents = !strings(src.and_then(|s| s.get("agents"))).is_empty();
    let sources = match (agents, rhei) {
        (false, false) => Sources::None,
        (true, false) => Sources::Agents,
        (false, true) => Sources::Rhei,
        (true, true) => Sources::Both,
    };
    let named = |k: &str| {
        table
            .get(k)
            .and_then(Value::as_table)
            .cloned()
            .unwrap_or_default()
    };
    // An origin is a rhei source, so a scope that does not enroll rhei holds
    // no rhei root. §FS-scope-file.3 item 5 §DF-origin-needs-rhei
    let enrolled_origins = table.get("enrollment").and_then(|e| e.get("origins"));
    let declares_origin = !named("origins").is_empty() || !strings(enrolled_origins).is_empty();
    if declares_origin && !rhei {
        return Err("an origin needs [sources] rhei = true".into());
    }
    let mut plan_roots: Vec<String> = named("origins")
        .values()
        .flat_map(|o| strings(o.get("plan_roots")))
        .collect();
    plan_roots.sort();
    let repositories = named("repositories")
        .iter()
        .map(|(name, r)| Repository {
            name: name.clone(),
            id: r
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .into(),
            aliases: strings(r.get("aliases")),
            paths: strings(r.get("paths")),
            object_format: r
                .get("object_format")
                .and_then(Value::as_str)
                .unwrap_or("sha1")
                .into(),
        })
        .collect();
    let witness_mode = table
        .get("witness")
        .and_then(|w| w.get("mode"))
        .and_then(Value::as_str)
        .unwrap_or("off")
        .to_string();
    let witness_verifier = table
        .get("witness")
        .and_then(|w| w.get("verifier"))
        .and_then(Value::as_str)
        .map(str::to_string);
    // §FS-scope-file.3 item 6: both keys or neither.
    let key = |k: &str| table.get("replica")?.get(k)?.as_str().map(str::to_string);
    let replica = match (key("control"), key("control_verifier")) {
        (Some(c), Some(v)) => Some((c, v)),
        (None, None) if !table.contains_key("replica") => None,
        _ => return Err("[replica] needs both control and control_verifier".into()),
    };
    Ok(ScopeFile {
        scope_id,
        name,
        sources,
        plan_roots,
        repositories,
        witness_mode,
        witness_verifier,
        replica,
    })
}

fn toml_strings(items: &[String]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|s| Value::String(s.clone()).to_string())
        .collect();
    format!("[{}]", quoted.join(", "))
}

/// The session locators `init` writes under `home` when rhei is enrolled:
/// one per harness whose store it knows. §FS-scope-file.2
/// §DF-sessions-located-by-id
pub fn default_locators(home: &str) -> Vec<(&'static str, String)> {
    let home = home.trim_end_matches('/');
    vec![
        (
            "claude-code",
            format!("{home}/.claude*/projects/*/{{id}}.jsonl"),
        ),
        (
            "codex",
            format!("{home}/.codex/sessions/*/*/*/rollout-*-{{id}}.jsonl"),
        ),
    ]
}

/// The scope file `init` writes: the generic defaults of
/// §FS-scope-file.2, the selected sources, one `local` origin holding the
/// plan roots, one block per repository, and the session locators under
/// `home`.
pub fn render_generic(
    scope_id: &str,
    name: &str,
    sources: Sources,
    origin_id: &str,
    plan_roots: &[String],
    repositories: &[Repository],
    home: Option<&str>,
) -> String {
    let (agents, rhei) = match sources {
        Sources::None => (false, false),
        Sources::Agents => (true, false),
        Sources::Rhei => (false, true),
        Sources::Both => (true, true),
    };
    let harnesses: Vec<String> = AGENT_HARNESSES.iter().map(|s| s.to_string()).collect();
    let origins: Vec<String> = if plan_roots.is_empty() {
        vec![]
    } else {
        vec!["local".into()]
    };
    let mut out = format!(
        "schema             = \"{SCOPE_SCHEMA}\"\n\
         scope_id           = \"{scope_id}\"\n\
         name               = \"{name}\"\n\n\
         [sources]\n\
         rhei                     = {rhei}\n\
         agents                   = {}\n\
         ephor                    = false\n\
         ephor_retirement_archive = false\n\
         akoe                     = false\n\n\
         [enrollment]\n\
         origins           = {}\n\
         sessions          = \"accounting\"\n\
         instruction_files = [\"AGENTS.md\", \"CLAUDE.md\"]\n",
        toml_strings(if agents { &harnesses } else { &[] }),
        toml_strings(&origins),
    );
    if let (true, Some(home)) = (rhei, home) {
        for (harness, locator) in default_locators(home) {
            out.push_str(&format!(
                "\n[agents.{harness}]\nlocators = {}\n",
                toml_strings(&[locator])
            ));
        }
    }
    if !plan_roots.is_empty() {
        out.push_str(&format!(
            "\n[origins.local]\nid         = \"{origin_id}\"\nplan_roots = {}\nexclude    = []\n",
            toml_strings(plan_roots)
        ));
    }
    for r in repositories {
        out.push_str(&format!(
            "\n[repositories.{}]\nid            = \"{}\"\naliases       = {}\npaths         = {}\nobject_format = \"{}\"\n",
            r.name,
            r.id,
            toml_strings(&r.aliases),
            toml_strings(&r.paths),
            r.object_format
        ));
    }
    let profile = match sources {
        Sources::None => None,
        Sources::Agents => Some(("agents-v1", vec!["sessions".to_string()])),
        Sources::Rhei => Some(("rhei-v1", RHEI_REQUIRE.map(String::from).to_vec())),
        Sources::Both => Some(("combined-v1", RHEI_REQUIRE.map(String::from).to_vec())),
    };
    if let Some((profile, require)) = profile {
        out.push_str(&format!(
            "\n[coverage]\nprofile = \"{profile}\"\nrequire = {}\n",
            toml_strings(&require)
        ));
    }
    out.push_str(
        "\n[revisions]\n\
         roles      = [\"reviewed\", \"produced\", \"superseded\"]\n\
         on_failure = \"refuse\"\n\
         bundle     = \"self-contained\"\n\
         custodians = []\n\n\
         [links]\n\
         commit_trailer = true\n\
         pr_description = true\n\
         pr_models      = false\n\
         pr_cost        = false\n\n\
         [witness]\n\
         mode = \"off\"\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> Repository {
        Repository {
            name: "app".into(),
            id: format!("local:{}", "2".repeat(32)),
            aliases: Vec::new(),
            paths: vec!["/srv/work/app".into()],
            object_format: "sha1".into(),
        }
    }

    #[test]
    fn generic_file_parses_back_with_its_settings() {
        let text = render_generic(
            &"1".repeat(32),
            "example",
            Sources::Both,
            &"3".repeat(32),
            &["/srv/plans".into()],
            &[repo()],
            Some("/srv/agent"),
        );
        let f = parse(&text).unwrap();
        assert_eq!(f.name, "example");
        assert_eq!(f.sources, Sources::Both);
        assert_eq!(f.plan_roots, vec!["/srv/plans"]);
        assert_eq!(f.repositories, vec![repo()]);
        assert_eq!(f.witness_mode, "off");
        assert!(text.contains("bundle     = \"self-contained\""));
        assert!(text.contains("origins           = [\"local\"]"));
        assert!(text.contains("[agents.codex]\nlocators = [\"/srv/agent/.codex/"));
    }

    #[test]
    fn no_sources_means_none_enrolled() {
        let text = render_generic(
            &"1".repeat(32),
            "s",
            Sources::None,
            &"3".repeat(32),
            &[],
            &[],
            Some("/srv/agent"),
        );
        let f = parse(&text).unwrap();
        assert_eq!(f.sources, Sources::None);
        assert!(!text.contains("[coverage]"));
        assert!(!text.contains("[origins."));
        assert!(!text.contains("[agents."));
    }

    #[test]
    fn unknown_keys_and_values_refuse() {
        let base = render_generic(
            &"1".repeat(32),
            "s",
            Sources::None,
            &"3".repeat(32),
            &[],
            &[],
            Some("/srv/agent"),
        );
        assert!(parse(&format!("{base}\n[extra]\nx = 1\n")).is_err());
        assert!(parse(&format!(
            "{base}\n[agents.codex]\nlocators = [\"/x/{{id}}\"]\n"
        ))
        .is_ok());
        assert!(parse(&format!("{base}\n[agents.other]\nlocators = []\n")).is_err());
        assert!(parse(&base.replace("mode = \"off\"", "mode = \"sometimes\"")).is_err());
        assert!(parse(&base.replace("on_failure = \"refuse\"", "on_failure = 3")).is_err());
        assert!(parse(&base.replace(&"1".repeat(32), "xyz")).is_err());
    }

    #[test]
    fn scope_names() {
        assert!(valid_scope_name("agent-grounds"));
        assert!(valid_scope_name("s2"));
        for bad in ["", "2s", "-s", "S", "a_b", "a.b", "a/b"] {
            assert!(!valid_scope_name(bad), "{bad}");
        }
    }
}
