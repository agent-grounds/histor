//! The runner's command line. Every option but `--inside` is passed on to
//! the inner run unchanged. `--unisolated-bound` runs the measured bound
//! alone, with its limits required and the isolated run's own options
//! refused. §FS-acceptance.7 items 6-7

use std::path::PathBuf;

/// The sections a run may be narrowed to, in the order they run.
pub const SECTIONS: [&str; 4] = ["tests", "crash", "kills", "bound"];

#[derive(Clone, Debug, Default)]
pub struct Args {
    pub manifest: Option<PathBuf>,
    pub inside: Option<PathBuf>,
    pub work: Option<PathBuf>,
    pub report: Option<PathBuf>,
    pub only: Vec<String>,
    pub max_record_bytes: Option<u64>,
    pub max_object_bytes: Option<u64>,
    pub session_bytes: Option<u64>,
    pub kills: Option<u64>,
    pub seed: Option<u64>,
    /// The span, in ms, the kills' delays are drawn within, in place of
    /// the calibrating send's.
    pub span: Option<u64>,
    pub jobs: Option<usize>,
    /// The measured bound alone, unisolated. §FS-acceptance.7 item 7
    pub unisolated_bound: bool,
    /// The `failpoints` histor the unisolated bound runs.
    pub histor: Option<PathBuf>,
}

impl Args {
    /// Whether the run covers `section`.
    pub fn runs(&self, section: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|o| o == section)
    }

    /// The options to pass on to the inner run, `--inside` aside.
    pub fn passed_on(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut put = |k: &str, v: Option<String>| {
            if let Some(v) = v {
                out.extend([k.to_string(), v]);
            }
        };
        let show = |p: &Option<PathBuf>| p.as_ref().map(|p| p.display().to_string());
        put("--manifest", show(&self.manifest));
        put(
            "--max-record-bytes",
            self.max_record_bytes.map(|n| n.to_string()),
        );
        put(
            "--max-object-bytes",
            self.max_object_bytes.map(|n| n.to_string()),
        );
        put("--session-bytes", self.session_bytes.map(|n| n.to_string()));
        put("--kills", self.kills.map(|n| n.to_string()));
        put("--seed", self.seed.map(|n| n.to_string()));
        put("--span", self.span.map(|n| n.to_string()));
        put("--jobs", self.jobs.map(|n| n.to_string()));
        for o in &self.only {
            out.extend(["--only".to_string(), o.clone()]);
        }
        out
    }
}

fn number<T: std::str::FromStr>(flag: &str, v: Option<String>) -> Result<T, String> {
    let v = v.ok_or_else(|| format!("{flag} needs a value"))?;
    v.parse().map_err(|_| format!("{flag}: {v:?} is no number"))
}

pub fn parse(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args;
    while let Some(x) = it.next() {
        let path = |v: Option<String>| v.map(PathBuf::from).ok_or(format!("{x} needs a path"));
        match x.as_str() {
            "--manifest" => a.manifest = Some(path(it.next())?),
            "--inside" => a.inside = Some(path(it.next())?),
            "--work" => a.work = Some(path(it.next())?),
            "--report" => a.report = Some(path(it.next())?),
            "--only" => a.only.push(it.next().ok_or("--only needs a section")?),
            "--max-record-bytes" => a.max_record_bytes = Some(number(&x, it.next())?),
            "--max-object-bytes" => a.max_object_bytes = Some(number(&x, it.next())?),
            "--session-bytes" => a.session_bytes = Some(number(&x, it.next())?),
            "--kills" => a.kills = Some(number(&x, it.next())?),
            "--seed" => a.seed = Some(number(&x, it.next())?),
            "--span" => a.span = Some(number(&x, it.next())?),
            "--jobs" => a.jobs = Some(number(&x, it.next())?),
            "--unisolated-bound" => a.unisolated_bound = true,
            "--histor" => a.histor = Some(path(it.next())?),
            _ => return Err(format!("unknown argument {x:?}")),
        }
    }
    if a.unisolated_bound {
        return unisolated(a);
    }
    if a.histor.is_some() {
        return Err("--histor goes with --unisolated-bound alone".into());
    }
    if a.manifest.is_none() {
        return Err("--manifest fixtures/replica/manifest.json is required".into());
    }
    if let Some(o) = a.only.iter().find(|o| !SECTIONS.contains(&o.as_str())) {
        return Err(format!("no section is named {o:?}: {SECTIONS:?}"));
    }
    let limits = [a.max_record_bytes, a.max_object_bytes, a.session_bytes];
    if limits.contains(&Some(0)) || a.jobs == Some(0) {
        return Err("a limit and --jobs are at least 1".into());
    }
    Ok(a)
}

/// The unisolated bound's line: the three limits, each at least 1, and none
/// of what only the isolated run reads. §FS-acceptance.7 item 7
fn unisolated(a: Args) -> Result<Args, String> {
    let isolated = [
        ("--manifest", a.manifest.is_some()),
        ("--inside", a.inside.is_some()),
        ("--report", a.report.is_some()),
        ("--only", !a.only.is_empty()),
        ("--kills", a.kills.is_some()),
        ("--span", a.span.is_some()),
        ("--jobs", a.jobs.is_some()),
    ];
    if let Some((flag, _)) = isolated.iter().find(|(_, given)| *given) {
        return Err(format!("--unisolated-bound takes no {flag}"));
    }
    match (a.max_record_bytes, a.max_object_bytes, a.session_bytes) {
        (Some(r), Some(o), Some(s)) if r > 0 && o > 0 && s > 0 => Ok(a),
        _ => Err(
            "--unisolated-bound needs --max-record-bytes, --max-object-bytes and \
                  --session-bytes, each at least 1"
                .into(),
        ),
    }
}
