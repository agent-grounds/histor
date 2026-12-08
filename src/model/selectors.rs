//! The selector grammar of §FS-identifiers.1: every typed form, the line
//! shorthand, forge-id refusals (§FS-identifiers.4) and abbreviation rules
//! (§FS-identifiers.3). Parsing is pure; resolving a prefix, a default forge
//! host or a repository context is the caller's, against its authorized view.

use std::fmt;

use super::ids::{decode_component, encode_component, is_lower_hex, WorkId, MIN_PREFIX};

/// A `record` or `object` id: all 64 digits, or an abbreviation of at least
/// [`MIN_PREFIX`]. §FS-identifiers.3
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HexRef {
    Full(String),
    Prefix(String),
}

impl HexRef {
    pub fn digits(&self) -> &str {
        match self {
            HexRef::Full(h) | HexRef::Prefix(h) => h,
        }
    }
}

/// A git object format, as `git:sha1:` and `git:sha256:` name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitFormat {
    Sha1,
    Sha256,
}

impl GitFormat {
    pub fn len(self) -> usize {
        match self {
            GitFormat::Sha1 => 40,
            GitFormat::Sha256 => 64,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            GitFormat::Sha1 => "sha1",
            GitFormat::Sha256 => "sha256",
        }
    }
}

/// `pr:` or `issue:`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgeKind {
    Pr,
    Issue,
}

/// A run, a review, an agent invocation or an agent spawn named under a
/// rhei root. §FS-identifiers.1
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RheiSub {
    Run(String),
    Review { task: String, attempt: String },
    Invocation(String),
    Spawn(String),
}

/// One parsed selector. Components are held decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selector {
    Work(WorkId),
    Record(HexRef),
    Object(HexRef),
    /// `format` is `None` for `git:<hex>`, which uses the repository's format.
    Git {
        format: Option<GitFormat>,
        hex: String,
    },
    /// `host` is `None` under the default host; `repo` is `None` for `pr:#N`.
    Forge {
        kind: ForgeKind,
        host: Option<String>,
        repo: Option<(String, String)>,
        number: u64,
    },
    Rhei {
        origin: String,
        root: String,
        sub: Option<RheiSub>,
    },
    Session {
        origin: String,
        harness: String,
        native: String,
    },
    Matter {
        origin: String,
        native: String,
    },
    Mail {
        account: String,
        message: String,
    },
    /// A repository-relative path, held as decoded `/`-separated components.
    Line {
        path: Vec<String>,
        start: u32,
        end: u32,
    },
    /// Bare hex: a git revision, and only in a repository context.
    BareHex(String),
    /// `workspace:<path>`: a disposal's uncommitted files, by the canonical
    /// absolute boundary path, held decoded. §FS-identifiers.1 §FS-keep.9 item 4
    Workspace(String),
}

/// Why a selector was refused; always exit 2. §FS-identifiers.2
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub detail: String,
    /// Typed suggestions, for the forge refusals of §FS-identifiers.4.
    pub candidates: Vec<String>,
}

fn refuse<T>(detail: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal {
        detail: detail.into(),
        candidates: Vec::new(),
    })
}

fn component(s: &str) -> Result<String, Refusal> {
    decode_component(s).map_err(|d| Refusal {
        detail: d,
        candidates: Vec::new(),
    })
}

/// Splits on `/` and decodes each part, requiring exactly `n` parts.
fn components(rest: &str, n: usize, form: &str) -> Result<Vec<String>, Refusal> {
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() != n {
        return refuse(format!("expected {form}"));
    }
    parts.into_iter().map(component).collect()
}

fn hex_ref(digits: &str, full: usize, what: &str) -> Result<HexRef, Refusal> {
    if !is_lower_hex(digits) {
        return refuse(format!("{what} id must be lowercase hex"));
    }
    match digits.len() {
        n if n == full => Ok(HexRef::Full(digits.to_string())),
        n if (MIN_PREFIX..full).contains(&n) => Ok(HexRef::Prefix(digits.to_string())),
        n if n < MIN_PREFIX => refuse(format!(
            "{what} id abbreviated below {MIN_PREFIX} hex digits"
        )),
        _ => refuse(format!("{what} id longer than {full} hex digits")),
    }
}

/// A positive decimal with no sign and no leading zero.
fn positive(s: &str, max: u64) -> Option<u64> {
    if s.is_empty() || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok().filter(|n| (1..=max).contains(n))
}

fn forge(kind: ForgeKind, rest: &str) -> Result<Selector, Refusal> {
    let Some((place, number)) = rest.rsplit_once('#') else {
        return refuse("a forge id ends in #<number>");
    };
    let Some(number) = positive(number, u64::MAX) else {
        return refuse("a forge number is a positive decimal");
    };
    let (host, repo) = if place.is_empty() {
        (None, None)
    } else {
        let parts: Vec<&str> = place.split('/').collect();
        match parts.as_slice() {
            [owner, repo] => (None, Some((component(owner)?, component(repo)?))),
            [host, owner, repo] => (
                Some(component(host)?),
                Some((component(owner)?, component(repo)?)),
            ),
            _ => return refuse("expected <host>/<owner>/<repo>#<n> or <owner>/<repo>#<n>"),
        }
    };
    Ok(Selector::Forge {
        kind,
        host,
        repo,
        number,
    })
}

fn rhei(rest: &str) -> Result<Selector, Refusal> {
    let parts: Vec<&str> = rest.split('/').collect();
    let decoded = |i: usize| component(parts[i]);
    let sub = match parts.len() {
        2 => None,
        4 if parts[2] == "run" => Some(RheiSub::Run(decoded(3)?)),
        4 if parts[2] == "invocation" => Some(RheiSub::Invocation(decoded(3)?)),
        4 if parts[2] == "spawn" => Some(RheiSub::Spawn(decoded(3)?)),
        5 if parts[2] == "review" => Some(RheiSub::Review {
            task: decoded(3)?,
            attempt: decoded(4)?,
        }),
        _ => {
            return refuse(
                "expected rhei:<origin>/<root-id>[/run/<run-id>|/review/<task-id>/<attempt>\
                 |/invocation/<record>|/spawn/<record>]",
            )
        }
    };
    Ok(Selector::Rhei {
        origin: decoded(0)?,
        root: decoded(1)?,
        sub,
    })
}

/// Parses `<path>:<start>[-<end>]`, for `line:` and its shorthand.
/// §FS-identifiers.2 item 2
fn line(rest: &str) -> Result<Selector, Refusal> {
    let Some((path, range)) = rest.rsplit_once(':') else {
        return refuse("expected <path>:<start>[-<end>]");
    };
    let max = i32::MAX as u64;
    let (start, end) = match range.split_once('-') {
        Some((s, e)) => (positive(s, max), positive(e, max)),
        None => (positive(range, max), positive(range, max)),
    };
    let (Some(start), Some(end)) = (start, end) else {
        return refuse("a line range is positive decimal numbers");
    };
    if start > end {
        return refuse("a line range is ordered: start <= end");
    }
    if path.starts_with('/') {
        return refuse("a line path is relative, never absolute");
    }
    // A git path component never holds `/`, so an encoded one separates
    // components like a bare one: `d%2Ff` and `d/f` are one path, one id.
    // §FS-identifiers.2 item 2 §FS-trace.8 item 1
    let mut parts = Vec::new();
    for raw in path.split('/') {
        let decoded = component(raw).map_err(|r| Refusal {
            detail: format!("line path: {}", r.detail),
            candidates: Vec::new(),
        })?;
        for part in decoded.split('/') {
            if part.is_empty() {
                return refuse("a line path is relative, with no empty component");
            }
            if part == "." || part == ".." {
                return refuse("a line path has no . or .. component");
            }
            if part.contains('\0') {
                return refuse("a line path has no NUL byte");
            }
            parts.push(part.to_string());
        }
    }
    Ok(Selector::Line {
        path: parts,
        start: start as u32,
        end: end as u32,
    })
}

/// Parses one selector. Refusals are exit 2 with `selector_invalid`.
pub fn parse(s: &str) -> Result<Selector, Refusal> {
    if s.is_empty() {
        return refuse("empty selector");
    }
    if let Some(rest) = s.strip_prefix("histor:") {
        return match WorkId::parse(s) {
            Some(w) => Ok(Selector::Work(w)),
            None if rest.starts_with("v1:") => {
                refuse("a work id is histor:v1: and all 32 lowercase hex digits")
            }
            None => refuse("unknown histor id version"),
        };
    }
    let (scheme, rest) = s.split_once(':').unwrap_or(("", s));
    match scheme {
        "record" => return Ok(Selector::Record(hex_ref(rest, 64, "record")?)),
        "object" => return Ok(Selector::Object(hex_ref(rest, 64, "object")?)),
        "git" => {
            let (format, hex) = match rest.split_once(':') {
                Some(("sha1", h)) => (Some(GitFormat::Sha1), h),
                Some(("sha256", h)) => (Some(GitFormat::Sha256), h),
                Some(_) => return refuse("git ids are git:sha1:, git:sha256: or git:<hex>"),
                None => (None, rest),
            };
            // Without a format, `git:<hex>` takes the repository's, up to 64 digits.
            let full = format.map_or(64, GitFormat::len);
            let digits = hex_ref(hex, full, "git")?;
            return Ok(Selector::Git {
                format,
                hex: digits.digits().to_string(),
            });
        }
        "pr" => return forge(ForgeKind::Pr, rest),
        "issue" => return forge(ForgeKind::Issue, rest),
        "rhei" => return rhei(rest),
        "session" => {
            let c = components(rest, 3, "session:<origin>/<harness>/<native-id>")?;
            return Ok(Selector::Session {
                origin: c[0].clone(),
                harness: c[1].clone(),
                native: c[2].clone(),
            });
        }
        "matter" => {
            let c = components(rest, 2, "matter:<origin>/<native-id>")?;
            return Ok(Selector::Matter {
                origin: c[0].clone(),
                native: c[1].clone(),
            });
        }
        "mail" => {
            let c = components(rest, 2, "mail:<account>/<encoded-message-id>")?;
            return Ok(Selector::Mail {
                account: c[0].clone(),
                message: c[1].clone(),
            });
        }
        "line" => return line(rest),
        "workspace" => {
            let path = component(rest)?;
            if !path.starts_with('/') {
                return refuse("a workspace path is absolute");
            }
            return Ok(Selector::Workspace(path));
        }
        // §FS-cli.7: archive selectors do not exist.
        "archive" => return refuse("archive: selectors do not exist"),
        _ => {}
    }
    // §FS-identifiers.4: bare #N and owner/repo#N always refuse, with typed forms.
    if let Some((place, number)) = s.rsplit_once('#') {
        if !s.contains(':') && positive(number, u64::MAX).is_some() {
            let forms = if place.is_empty() {
                format!("#{number}")
            } else {
                format!("{place}#{number}")
            };
            return Err(Refusal {
                detail: "a forge id needs its type".into(),
                candidates: vec![format!("issue:{forms}"), format!("pr:{forms}")],
            });
        }
    }
    if s.contains(':') {
        return line(s).map_err(|r| match unknown_type(scheme) {
            Some(hint) => hint,
            None => r,
        });
    }
    // Bare hex means a git revision (§FS-identifiers.3 item 3); hex of git's
    // shortest abbreviation or more takes git:'s refusals. §FS-identifiers.2 item 3
    if bare_hex(s) {
        let digits = hex_ref(s, 64, "git")?;
        return Ok(Selector::BareHex(digits.digits().to_string()));
    }
    if rev_expression(s) {
        return Err(not_a_revision_id(s));
    }
    refuse(format!(
        "not a selector: {s:?}; lines are line:{s}:<start>[-<end>]"
    ))
}

/// Whether colon-less text names a revision the way git does: `HEAD`, `@`, or
/// text holding `~`, `^` or `@{`, which no ref name holds. §FS-identifiers.2 item 3
fn rev_expression(s: &str) -> bool {
    s == "HEAD" || s == "@" || s.contains(['~', '^']) || s.contains("@{")
}

/// The refusal of colon-less text that names a revision by a name or an
/// expression rather than by its id. §FS-identifiers.2 item 3 §DF-selector-hints
pub fn not_a_revision_id(s: &str) -> Refusal {
    Refusal {
        detail: format!("a revision is git:<12-64 lowercase hex>, not {s:?}"),
        candidates: Vec::new(),
    }
}

/// The shortest abbreviation git itself accepts.
const GIT_MIN_ABBREV: usize = 4;

/// Whether colon-less text reads as a git id: all hex digits, at least as
/// many as git's shortest abbreviation. §FS-identifiers.2 item 3
pub fn bare_hex(s: &str) -> bool {
    s.len() >= GIT_MIN_ABBREV && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Every selector type, as §FS-identifiers.1 lists them.
const TYPES: [&str; 12] = [
    "histor",
    "record",
    "object",
    "git",
    "pr",
    "issue",
    "rhei",
    "session",
    "matter",
    "mail",
    "line",
    "workspace",
];

/// The refusal for a lowercase word before the first `:` that is no selector
/// type, once the text failed as a line shorthand. §FS-identifiers.2 item 3
fn unknown_type(scheme: &str) -> Option<Refusal> {
    let word = !scheme.is_empty()
        && scheme
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !word || TYPES.contains(&scheme) {
        return None;
    }
    let (last, rest) = TYPES.split_last()?;
    Some(Refusal {
        detail: format!(
            "unknown selector type \"{scheme}:\"; types are {} and {last}",
            rest.join(", ")
        ),
        candidates: Vec::new(),
    })
}

impl Selector {
    /// The kind name of the entity, as trace nodes name it.
    pub fn kind(&self) -> &'static str {
        match self {
            Selector::Work(_) => "work",
            Selector::Record(_) => "record",
            Selector::Object(_) => "object",
            Selector::Git { .. } | Selector::BareHex(_) => "git",
            Selector::Forge {
                kind: ForgeKind::Pr,
                ..
            } => "pr",
            Selector::Forge {
                kind: ForgeKind::Issue,
                ..
            } => "issue",
            Selector::Rhei { sub: None, .. } => "rhei",
            Selector::Rhei {
                sub: Some(RheiSub::Run(_)),
                ..
            } => "run",
            Selector::Rhei {
                sub: Some(RheiSub::Review { .. }),
                ..
            } => "review",
            Selector::Rhei {
                sub: Some(RheiSub::Invocation(_)),
                ..
            } => "invocation",
            Selector::Rhei {
                sub: Some(RheiSub::Spawn(_)),
                ..
            } => "spawn",
            Selector::Session { .. } => "session",
            Selector::Matter { .. } => "matter",
            Selector::Mail { .. } => "mail",
            Selector::Line { .. } => "line",
            Selector::Workspace(_) => "workspace",
        }
    }
}

/// The canonical typed form: components re-encoded, uppercase escapes.
impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let e = |s: &String| encode_component(s);
        match self {
            Selector::Work(w) => write!(f, "{w}"),
            Selector::Record(h) => write!(f, "record:{}", h.digits()),
            Selector::Object(h) => write!(f, "object:{}", h.digits()),
            Selector::Git {
                format: Some(g),
                hex,
            } => write!(f, "git:{}:{hex}", g.name()),
            Selector::Git { format: None, hex } => write!(f, "git:{hex}"),
            Selector::Forge {
                kind,
                host,
                repo,
                number,
            } => {
                f.write_str(match kind {
                    ForgeKind::Pr => "pr:",
                    ForgeKind::Issue => "issue:",
                })?;
                if let Some(h) = host {
                    write!(f, "{}/", e(h))?;
                }
                if let Some((o, r)) = repo {
                    write!(f, "{}/{}", e(o), e(r))?;
                }
                write!(f, "#{number}")
            }
            Selector::Rhei { origin, root, sub } => {
                write!(f, "rhei:{}/{}", e(origin), e(root))?;
                match sub {
                    None => Ok(()),
                    Some(RheiSub::Run(r)) => write!(f, "/run/{}", e(r)),
                    Some(RheiSub::Review { task, attempt }) => {
                        write!(f, "/review/{}/{}", e(task), e(attempt))
                    }
                    Some(RheiSub::Invocation(i)) => write!(f, "/invocation/{}", e(i)),
                    Some(RheiSub::Spawn(i)) => write!(f, "/spawn/{}", e(i)),
                }
            }
            Selector::Session {
                origin,
                harness,
                native,
            } => write!(f, "session:{}/{}/{}", e(origin), e(harness), e(native)),
            Selector::Matter { origin, native } => write!(f, "matter:{}/{}", e(origin), e(native)),
            Selector::Mail { account, message } => write!(f, "mail:{}/{}", e(account), e(message)),
            Selector::Line { path, start, end } => {
                let p: Vec<String> = path.iter().map(e).collect();
                if start == end {
                    write!(f, "line:{}:{start}", p.join("/"))
                } else {
                    write!(f, "line:{}:{start}-{end}", p.join("/"))
                }
            }
            Selector::BareHex(h) => f.write_str(h),
            Selector::Workspace(p) => write!(f, "workspace:{}", e(p)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> Selector {
        parse(s).unwrap_or_else(|r| panic!("{s}: {}", r.detail))
    }

    fn bad(s: &str) -> Refusal {
        parse(s).expect_err(s)
    }

    /// §FS-identifiers.2 item 3
    #[test]
    fn malformed_selectors_name_the_closest_form() {
        let hint = |s: &str| bad(s).detail;
        assert_eq!(hint("cafe"), "git id abbreviated below 12 hex digits");
        assert_eq!(hint(&"A".repeat(40)), "git id must be lowercase hex");
        assert_eq!(hint(&"a".repeat(65)), "git id longer than 64 hex digits");
        assert_eq!(
            hint("abc"),
            "not a selector: \"abc\"; lines are line:abc:<start>[-<end>]"
        );
        for rev in ["HEAD", "@", "HEAD~1", "main^2", "main@{1}"] {
            assert_eq!(
                hint(rev),
                format!("a revision is git:<12-64 lowercase hex>, not {rev:?}")
            );
        }
        assert!(
            hint("commit:abc").starts_with("unknown selector type \"commit:\"; types are histor,")
        );
        assert_eq!(hint("README:x"), "a line range is positive decimal numbers");
        assert_eq!(ok("notes:12").kind(), "line");
        assert_eq!(ok(&"a".repeat(12)), Selector::BareHex("a".repeat(12)));
    }

    #[test]
    fn work_ids_never_abbreviate() {
        let w = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            ok(&format!("histor:v1:{w}")).to_string(),
            format!("histor:v1:{w}")
        );
        bad(&format!("histor:v1:{}", &w[..31]));
        bad(&format!("histor:v1:{}", w.to_uppercase()));
        bad(&format!("histor:v2:{w}"));
    }

    #[test]
    fn store_and_git_ids_abbreviate_to_twelve_digits() {
        let h = "a".repeat(64);
        assert_eq!(
            ok(&format!("record:{h}")),
            Selector::Record(HexRef::Full(h.clone()))
        );
        assert_eq!(
            ok(&format!("object:{}", &h[..12])),
            Selector::Object(HexRef::Prefix(h[..12].into()))
        );
        bad(&format!("record:{}", &h[..11]));
        bad(&format!("record:{}a", h));
        bad(&format!("object:{}", "A".repeat(64)));
        assert_eq!(ok(&format!("git:sha1:{}", "b".repeat(40))).kind(), "git");
        bad(&format!("git:sha1:{}", "b".repeat(41)));
        bad(&format!("git:sha1:{}", "b".repeat(11)));
        ok(&format!("git:sha256:{}", "c".repeat(64)));
        ok(&format!("git:{}", "d".repeat(40)));
        bad("git:md5:0123456789abcdef");
        assert_eq!(ok("0123456789ab"), Selector::BareHex("0123456789ab".into()));
        bad("0123456789a");
    }

    #[test]
    fn forge_ids_need_their_type() {
        assert_eq!(
            ok("pr:forge.example/acme/app#7").to_string(),
            "pr:forge.example/acme/app#7"
        );
        assert_eq!(ok("pr:acme/app#7").to_string(), "pr:acme/app#7");
        assert_eq!(ok("pr:#7").to_string(), "pr:#7");
        assert_eq!(ok("issue:acme/app#3").kind(), "issue");
        let r = bad("#7");
        assert_eq!(r.candidates, vec!["issue:#7", "pr:#7"]);
        let r = bad("acme/app#7");
        assert_eq!(r.candidates, vec!["issue:acme/app#7", "pr:acme/app#7"]);
        bad("pr:acme/app#0");
        bad("pr:acme/app#07");
        bad("pr:a/b/c/d#1");
    }

    #[test]
    fn components_are_percent_decoded_once() {
        let s = ok("session:local/claude-code/abc%3Adef%2Fg%25");
        assert_eq!(
            s,
            Selector::Session {
                origin: "local".into(),
                harness: "claude-code".into(),
                native: "abc:def/g%".into()
            }
        );
        assert_eq!(s.to_string(), "session:local/claude-code/abc%3Adef%2Fg%25");
        bad("session:local/claude-code/abc:def");
        bad("session:local/claude-code/abc%3adef");
        bad("session:local/claude-code/abc%3");
        bad("session:local/claude-code");
        bad("session:local//x");
        assert_eq!(ok("mail:me/%3Cid%40host%3E").kind(), "mail");
        assert_eq!(ok("matter:o/m-1").kind(), "matter");
    }

    #[test]
    fn rhei_roots_runs_and_reviews() {
        assert_eq!(ok("rhei:plans/r1").kind(), "rhei");
        assert_eq!(ok("rhei:plans/r1/run/9").to_string(), "rhei:plans/r1/run/9");
        assert_eq!(ok("rhei:plans/r1/review/t2/1").kind(), "review");
        let inv = ok("rhei:plans/r1/invocation/0a1b");
        assert_eq!(
            (inv.kind(), inv.to_string()),
            ("invocation", "rhei:plans/r1/invocation/0a1b".into())
        );
        let spawn = ok("rhei:plans/r1/spawn/task-m.t-review%2Fx");
        assert_eq!(
            (spawn.kind(), spawn.to_string()),
            ("spawn", "rhei:plans/r1/spawn/task-m.t-review%2Fx".into())
        );
        bad("rhei:plans");
        bad("rhei:plans/r1/run");
        bad("rhei:plans/r1/other/x");
    }

    #[test]
    fn line_paths_are_relative_and_ranges_ordered() {
        assert_eq!(
            ok("line:src/main.rs:3-9"),
            Selector::Line {
                path: vec!["src".into(), "main.rs".into()],
                start: 3,
                end: 9
            }
        );
        assert_eq!(ok("src/main.rs:4").to_string(), "line:src/main.rs:4");
        assert_eq!(ok("line:a%3Ab.rs:1").to_string(), "line:a%3Ab.rs:1");
        assert_eq!(ok("line:src%2Fmain.rs:4"), ok("line:src/main.rs:4"));
        assert_eq!(ok("line:src%2Fmain.rs:4").to_string(), "line:src/main.rs:4");
        bad("line:%2Fetc/passwd:1");
        bad("line:a%2F..%2Fx.rs:1");
        bad("line:a%2F%2Fx.rs:1");
        bad("line:/etc/passwd:1");
        bad("line:../x.rs:1");
        bad("line:a/../x.rs:1");
        bad("line:./x.rs:1");
        bad("line:a//x.rs:1");
        bad("line:a/:1");
        bad("line:x%00.rs:1");
        bad("line:x.rs:0");
        bad("line:x.rs:9-3");
        bad("line:x.rs:-3");
        bad("line:x.rs:2147483648");
    }

    #[test]
    fn workspace_paths_are_one_absolute_component() {
        let s = ok("workspace:%2Fsrv%2Fwt%3A1");
        assert_eq!(s, Selector::Workspace("/srv/wt:1".into()));
        assert_eq!(s.to_string(), "workspace:%2Fsrv%2Fwt%3A1");
        assert_eq!(s.kind(), "workspace");
        assert_eq!(bad("workspace:wt").detail, "a workspace path is absolute");
        bad("workspace:/srv/wt");
        bad("workspace:%2fsrv");
        bad("workspace:");
    }

    #[test]
    fn unknown_and_dropped_forms_refuse() {
        bad("archive:abc");
        bad("");
        bad("hello");
        bad("unknown:thing");
    }
}
