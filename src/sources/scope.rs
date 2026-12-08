//! The capture declarations of one scope file: origins, repositories,
//! custodians, links and witness, and the effective `histor.policy.v1` object
//! every observation retains. §FS-scope-file.3 §FS-scope-file.1 §AR-sources

use serde_json::{json, Map, Value as Json};
use toml::{Table, Value};

use crate::model::policy;

/// One origin of plan roots. §FS-scope-file.3
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub name: String,
    pub id: String,
    pub plan_roots: Vec<String>,
    pub exclude: Vec<String>,
}

/// One enrolled repository. §FS-scope-file.4 item 2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub name: String,
    pub id: String,
    pub aliases: Vec<String>,
    pub paths: Vec<String>,
    pub object_format: String,
}

/// One custodian declaration, in `[revisions] custodians` order.
/// §FS-revisions.4 item 2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Custodian {
    pub name: String,
    pub repository: String,
    pub refs: Vec<String>,
    /// Where the custodian's refs are listed; `None` reads the repository's
    /// own. §FS-revisions.5 item 1
    pub locator: Option<String>,
}

/// What capture reads from a scope file.
#[derive(Clone, Debug, PartialEq)]
pub struct Declarations {
    pub name: String,
    pub scope_id: String,
    pub default_forge_host: Option<String>,
    pub origins: Vec<Origin>,
    pub repositories: Vec<Repo>,
    /// `[enrollment] sessions = "accounting"`. §FS-sources.3
    pub sessions_enrolled: bool,
    /// `[sources] forge`: a forge source is enrolled. §FS-keep.7 item 1
    pub forge_enrolled: bool,
    /// `[agents.<harness>] locators`, by harness. §FS-scope-file.3 item 4
    pub session_locators: Vec<(String, Vec<String>)>,
    /// `[revisions] on_failure = "warn"`. §FS-keep.5
    pub warn: bool,
    /// `[revisions] bundle = "thin"`. §FS-revisions.4
    pub thin: bool,
    pub custodians: Vec<Custodian>,
    /// `[links] commit_trailer`, on unless set false. §FS-hook.1
    pub commit_trailer: bool,
    pub witness_mode: String,
    pub witness_path: Option<String>,
    /// The effective `histor.policy.v1` object. §FS-scope-file.1
    pub policy: Json,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn to_json(v: &Value) -> Json {
    match v {
        Value::String(s) => Json::String(s.clone()),
        Value::Boolean(b) => Json::Bool(*b),
        Value::Array(a) => Json::Array(a.iter().map(to_json).collect()),
        Value::Table(t) => Json::Object(t.iter().map(|(k, v)| (k.clone(), to_json(v))).collect()),
        // The strict check admits no other value; keep any as its text.
        other => Json::String(other.to_string()),
    }
}

/// Parses a scope file after the strict check of §FS-scope-file.3 item 3.
pub fn parse(text: &str) -> Result<Declarations, String> {
    policy::parse(text)?;
    let table: Table = text.parse().map_err(|e| format!("{e}"))?;
    let get = |t: &Table, k: &str| t.get(k).and_then(Value::as_str).map(String::from);
    let sub = |k: &str| {
        table
            .get(k)
            .and_then(Value::as_table)
            .cloned()
            .unwrap_or_default()
    };
    let mut origins: Vec<Origin> = sub("origins")
        .iter()
        .filter_map(|(name, o)| {
            let o = o.as_table()?;
            Some(Origin {
                name: name.clone(),
                id: get(o, "id").unwrap_or_default(),
                plan_roots: strings(o.get("plan_roots")),
                exclude: strings(o.get("exclude")),
            })
        })
        .collect();
    origins.sort_by(|a, b| a.name.cmp(&b.name));
    let repositories = sub("repositories")
        .iter()
        .filter_map(|(name, r)| {
            let r = r.as_table()?;
            Some(Repo {
                name: name.clone(),
                id: get(r, "id").unwrap_or_default(),
                aliases: strings(r.get("aliases")),
                paths: strings(r.get("paths")),
                object_format: get(r, "object_format").unwrap_or_else(|| "sha1".into()),
            })
        })
        .collect();
    let session_locators = sub("agents")
        .iter()
        .map(|(h, a)| (h.clone(), strings(a.get("locators"))))
        .collect();
    let revisions = sub("revisions");
    let declared = sub("custodians");
    let mut custodians = Vec::new();
    for name in strings(revisions.get("custodians")) {
        let c = declared
            .get(&name)
            .and_then(Value::as_table)
            .ok_or_else(|| format!("custodian {name} has no [custodians.{name}] block"))?;
        custodians.push(Custodian {
            name: name.clone(),
            repository: get(c, "repository").unwrap_or_default(),
            refs: strings(c.get("refs")),
            locator: get(c, "locator"),
        });
    }
    let links = sub("links");
    let witness = sub("witness");
    let enrollment = sub("enrollment");
    let mut scope = Map::new();
    for (k, v) in &table {
        scope.insert(k.clone(), to_json(v));
    }
    Ok(Declarations {
        name: get(&table, "name").unwrap_or_default(),
        scope_id: get(&table, "scope_id").unwrap_or_default(),
        default_forge_host: get(&table, "default_forge_host"),
        origins,
        repositories,
        sessions_enrolled: get(&enrollment, "sessions").as_deref() == Some("accounting"),
        forge_enrolled: get(&sub("sources"), "forge").is_some(),
        session_locators,
        warn: get(&revisions, "on_failure").as_deref() == Some("warn"),
        thin: get(&revisions, "bundle").as_deref() == Some("thin"),
        custodians,
        commit_trailer: links.get("commit_trailer").and_then(Value::as_bool) != Some(false),
        witness_mode: get(&witness, "mode").unwrap_or_else(|| "off".into()),
        witness_path: get(&witness, "path"),
        policy: json!({"schema": "histor.policy.v1", "scope": Json::Object(scope)}),
    })
}

impl Declarations {
    /// The session locators declared for a harness. §FS-scope-file.3 item 4
    pub fn locators(&self, harness: &str) -> &[String] {
        self.session_locators
            .iter()
            .find(|(h, _)| h == harness)
            .map_or(&[], |(_, l)| l)
    }

    /// The repository whose declared id this is.
    pub fn repository(&self, id: &str) -> Option<&Repo> {
        self.repositories.iter().find(|r| r.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
schema = "histor.scope.v1"
scope_id = "0123456789abcdef0123456789abcdef"
name = "example"

[sources]
rhei = true

[origins.plans]
id = "00000000000000000000000000000001"
plan_roots = ["/srv/work/*/panta"]
exclude = []

[repositories.app]
id = "local:00000000000000000000000000000002"
aliases = ["forge.example/acme/app"]
paths = ["/srv/work/app/main"]
object_format = "sha1"

[revisions]
on_failure = "warn"
bundle = "thin"
custodians = ["app-main"]

[custodians.app-main]
repository = "local:00000000000000000000000000000002"
refs = ["refs/heads/main"]
retains = "observed-ancestors"

[links]
commit_trailer = false
"#;

    #[test]
    fn reads_the_capture_declarations() {
        let d = parse(FILE).unwrap();
        assert_eq!(d.origins[0].plan_roots, vec!["/srv/work/*/panta"]);
        assert!(d.warn && d.thin && !d.commit_trailer && !d.sessions_enrolled);
        assert_eq!(d.custodians[0].refs, vec!["refs/heads/main"]);
        assert_eq!(d.policy["schema"], "histor.policy.v1");
        assert_eq!(d.policy["scope"]["revisions"]["bundle"], "thin");
        assert!(d
            .repository("local:00000000000000000000000000000002")
            .is_some());
    }

    /// §FS-scope-file.3 item 6: `[replica]` enters the policy object of the
    /// scope file that carries it, so a restored origin's re-enrollment pins
    /// the policy that names its epoch directory.
    #[test]
    fn the_replica_table_enters_the_policy() {
        let text =
            format!("{FILE}\n[replica]\ncontrol = \"/e\"\ncontrol_verifier = \"/v\"\nepoch = 2\n");
        let d = parse(&text).unwrap();
        assert_eq!(d.policy["scope"]["replica"]["control"], "/e");
        assert_ne!(d.policy, parse(FILE).unwrap().policy);
    }

    #[test]
    fn an_undeclared_custodian_refuses() {
        let text = FILE.replace("[custodians.app-main]", "[custodians.other]");
        assert!(parse(&text).unwrap_err().contains("app-main"));
    }
}
