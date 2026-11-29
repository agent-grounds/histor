//! The check context: each check gets a private directory, runs histor and
//! git there, and logs every call into a transcript. The transcript is
//! normalized and compared with a frozen golden. §FS-acceptance.4 item 3
//!
//! Histor has no clock override, by design, so the harness's internal clock
//! is the normalization: a capture time becomes `<now>`, and an id that
//! depends on it, on an inode or on a random draw becomes an ordinal token,
//! numbered in order of first appearance. A digest of a fixture file keeps a
//! readable label, so a golden shows which bytes an answer names.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The one source time every fixture file carries: 2026-01-01T00:00:00Z.
pub const FIXED_EPOCH: &str = "@1767225600";
pub const FIXED_TIME: &str = "2026-01-01T00:00:00Z";

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Every file under `dir`, as sorted `/`-joined relative paths.
pub fn files_under(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let t = e.file_type().unwrap();
            if t.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_string_lossy().into());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

pub struct Out {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Out {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.stdout).unwrap_or(Value::Null)
    }

    pub fn err_code(&self) -> String {
        let v: Value = serde_json::from_slice(&self.stderr).unwrap_or(Value::Null);
        v["code"].as_str().unwrap_or_default().to_string()
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim_end().to_string()
    }
}

pub struct Ctx {
    pub dir: PathBuf,
    pub histor: PathBuf,
    pub fixtures: PathBuf,
    log: String,
    labels: HashMap<String, String>,
    pub failures: Vec<String>,
}

impl Ctx {
    pub fn new(root: &Path, name: &str, histor: &Path, fixtures: &Path) -> Ctx {
        let dir = root.join(name);
        let _ = fs::remove_dir_all(&dir);
        for d in ["home", "config", "data", "tmp"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        Ctx {
            dir,
            histor: histor.to_path_buf(),
            fixtures: fixtures.to_path_buf(),
            log: String::new(),
            labels: HashMap::new(),
            failures: Vec::new(),
        }
    }

    pub fn p(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    pub fn s(&self, rel: &str) -> String {
        self.p(rel).to_string_lossy().into_owned()
    }

    /// Copies a fixture pack into the check's directory. `@PACK@` in a JSON
    /// file becomes the copy's path; every file and directory gets the fixed
    /// source time; each copied file's digest gets a readable label.
    pub fn unpack(&mut self, pack: &str) {
        let src = self.fixtures.join(pack);
        let dst = self.p(pack);
        let abs = dst.to_string_lossy().into_owned();
        for rel in files_under(&src) {
            let from = src.join(&rel);
            let to = dst.join(&rel);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            let mut bytes = fs::read(&from).unwrap();
            if rel.ends_with(".json") {
                let text = String::from_utf8(bytes).unwrap();
                bytes = text.replace("@PACK@", &abs).into_bytes();
            }
            fs::write(&to, &bytes).unwrap();
            let mode = fs::metadata(&from).unwrap().permissions();
            fs::set_permissions(&to, mode).unwrap();
            self.label(&sha256_hex(&bytes), &format!("{pack}/{rel}"));
        }
        let st = Command::new("find")
            .arg(&dst)
            .args(["-exec", "touch", "-h", "-d", FIXED_EPOCH, "{}", "+"])
            .status()
            .unwrap();
        assert!(st.success());
        self.note(&format!("unpacked the {pack} pack"));
    }

    pub fn label(&mut self, hex: &str, name: &str) {
        self.labels
            .entry(hex.to_string())
            .or_insert_with(|| name.to_string());
    }

    pub fn note(&mut self, text: &str) {
        self.log.push_str(&format!("# {text}\n"));
    }

    /// An assertion of the design's matrix, logged either way.
    pub fn check(&mut self, ok: bool, what: &str) {
        if ok {
            self.log.push_str(&format!("ok   {what}\n"));
        } else {
            self.log.push_str(&format!("FAIL {what}\n"));
            self.failures.push(what.to_string());
        }
    }

    /// A matrix assertion merged histor does not meet yet: logged, and frozen
    /// in the golden, but not a failure. When histor comes to meet it, the
    /// golden changes and the line becomes an ordinary `ok`.
    pub fn known(&mut self, ok: bool, what: &str) {
        if ok {
            self.log.push_str(&format!("ok   {what}\n"));
        } else {
            self.log.push_str(&format!("KNOWN-DEVIATION {what}\n"));
        }
    }

    fn record(&mut self, shown: &str, out: &Out) {
        self.log
            .push_str(&format!("$ {shown}\n-> exit {}\n", out.code));
        for (tag, bytes) in [("|", &out.stdout), ("!", &out.stderr)] {
            for line in String::from_utf8_lossy(bytes).lines() {
                self.log.push_str(&format!("{tag} {line}\n"));
            }
        }
    }

    pub fn histor(&mut self, cwd: &str, args: &[&str]) -> Out {
        self.histor_env(cwd, args, &[], b"")
    }

    /// Runs histor in `cwd` (relative to the check's directory) with the
    /// check's own home, data and config directories.
    pub fn histor_env(
        &mut self,
        cwd: &str,
        args: &[&str],
        env: &[(&str, &str)],
        stdin: &[u8],
    ) -> Out {
        self.histor_full(cwd, args, env, stdin, true)
    }

    /// Like `histor`, but logs only the command and its exit, for outputs
    /// whose order rests on capture-time ids; the caller logs a summary.
    pub fn histor_brief(&mut self, cwd: &str, args: &[&str]) -> Out {
        self.histor_full(cwd, args, &[], b"", false)
    }

    fn histor_full(
        &mut self,
        cwd: &str,
        args: &[&str],
        env: &[(&str, &str)],
        stdin: &[u8],
        full: bool,
    ) -> Out {
        let mut cmd = Command::new(&self.histor);
        cmd.args(args)
            .current_dir(self.p(cwd))
            .env("HOME", self.p("home"))
            .env("XDG_DATA_HOME", self.p("data"))
            .env("XDG_CONFIG_HOME", self.p("config"))
            .env_remove("HISTOR_SCOPES")
            .env_remove("HISTOR_WORK")
            .env_remove("HISTOR_WORKTREE");
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = run(cmd, stdin);
        let mut shown = String::new();
        for (k, v) in env {
            shown.push_str(&format!("{k}={v} "));
        }
        shown.push_str(&format!("[{cwd}] histor {}", args.join(" ")));
        if full {
            self.record(&shown, &out);
        } else {
            self.log
                .push_str(&format!("$ {shown}\n-> exit {}\n", out.code));
        }
        out
    }

    /// Runs any other program, logged the same way.
    pub fn run(&mut self, cwd: &str, program: &str, args: &[&str], env: &[(&str, &str)]) -> Out {
        let mut cmd = Command::new(program);
        cmd.args(args).current_dir(self.p(cwd));
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = run(cmd, b"");
        self.record(&format!("[{cwd}] {program} {}", args.join(" ")), &out);
        out
    }

    /// Git with fixed identities and dates, unlogged; returns trimmed stdout.
    pub fn git(&self, cwd: &str, args: &[&str]) -> String {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(self.p(cwd));
        for k in ["GIT_AUTHOR", "GIT_COMMITTER"] {
            cmd.env(format!("{k}_NAME"), "Synthetic")
                .env(format!("{k}_EMAIL"), "synthetic@example.invalid")
                .env(format!("{k}_DATE"), FIXED_TIME);
        }
        let out = run(cmd, b"");
        assert!(
            out.code == 0,
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Runs a pack's history script in the check's directory.
    pub fn history(&mut self, pack: &str) {
        let script = self.s(&format!("{pack}/history.sh"));
        let out = self.run(".", "sh", &[&script], &[]);
        assert_eq!(out.code, 0, "{pack}/history.sh failed");
    }

    /// `histor init` for a scope with the given plan roots and checkouts.
    pub fn init(&mut self, scope: &str, plans: &[&str], repos: &[&str]) {
        let mut args: Vec<String> = vec![
            "init".into(),
            scope.into(),
            "--sources".into(),
            "both".into(),
        ];
        for p in plans {
            args.extend(["--plan-root".into(), self.s(p)]);
        }
        for r in repos {
            args.extend(["--repo".into(), self.s(r)]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.histor(".", &args);
        assert_eq!(out.code, 0, "init {scope} failed");
    }

    pub fn scope_file(&self, scope: &str) -> PathBuf {
        self.p(&format!("config/histor/scopes/{scope}.toml"))
    }

    pub fn vault(&self, scope: &str) -> PathBuf {
        self.p(&format!("data/histor/{scope}"))
    }

    /// An exact edit of a scope file, logged.
    pub fn edit_scope(&mut self, scope: &str, old: &str, new: &str) {
        let f = self.scope_file(scope);
        let text = fs::read_to_string(&f).unwrap();
        assert!(
            text.contains(old),
            "{old:?} is not in the {scope} scope file"
        );
        fs::write(&f, text.replacen(old, new, 1)).unwrap();
        self.note(&format!("scope {scope}: {old:?} -> {new:?}"));
    }

    pub fn repo_id(&self, scope: &str) -> String {
        let text = fs::read_to_string(self.scope_file(scope)).unwrap();
        let at = text.find("id            = \"local:").unwrap();
        text[at + 17..at + 17 + 38].to_string()
    }

    /// How many objects and records a vault holds.
    pub fn counts(&self, scope: &str) -> (usize, usize) {
        let v = self.vault(scope);
        (
            files_under(&v.join("objects")).len(),
            files_under(&v.join("records")).len(),
        )
    }

    pub fn head(&self, scope: &str) -> String {
        fs::read_to_string(self.vault(scope).join("HEAD"))
            .unwrap()
            .trim()
            .to_string()
    }

    /// The normalized transcript and the failed assertions. The work
    /// directory is replaced in each encoding it appears in, a tree path's
    /// `%252F` included. §FS-keep.4
    pub fn finish(self) -> (String, Vec<String>) {
        let dir = self.dir.to_string_lossy().into_owned();
        let text = self
            .log
            .replace(&dir.replace('/', "%252F"), "$W")
            .replace(&dir.replace('/', "%2F"), "$W")
            .replace(&dir, "$W");
        (normalize(&text, &self.labels), self.failures)
    }
}

fn run(mut cmd: Command, stdin: &[u8]) -> Out {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Out {
                code: -1,
                stdout: Vec::new(),
                stderr: format!("spawn failed: {}", e.kind()).into_bytes(),
            }
        }
    };
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    let out = child.wait_with_output().unwrap();
    Out {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: out.stderr,
    }
}

fn is_hex(c: char) -> bool {
    c.is_ascii_digit() || ('a'..='f').contains(&c)
}

/// Replaces capture times with `<now>`, 64-digit hashes with a fixture label
/// or `<H#n>`, and 32-digit ids with `<h#n>`. Git's 40-digit oids are fixed by
/// the packs' dates and stay as they are.
pub fn normalize(text: &str, labels: &HashMap<String, String>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut long: HashMap<String, usize> = HashMap::new();
    let mut short: HashMap<String, usize> = HashMap::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(n) = timestamp(&chars[i..]) {
            let t: String = chars[i..i + n].iter().collect();
            out.push_str(if t == FIXED_TIME { FIXED_TIME } else { "<now>" });
            i += n;
            continue;
        }
        let escaped = i >= 3
            && chars[i - 3] == '%'
            && chars[i - 2].is_ascii_hexdigit()
            && chars[i - 1].is_ascii_hexdigit();
        let boundary = i == 0 || !chars[i - 1].is_ascii_alphanumeric() || escaped;
        if boundary && is_hex(chars[i]) {
            let mut j = i;
            while j < chars.len() && is_hex(chars[j]) {
                j += 1;
            }
            let end_ok = j == chars.len() || !chars[j].is_ascii_alphanumeric();
            let tok: String = chars[i..j].iter().collect();
            if end_ok && tok.len() == 64 {
                if let Some(l) = labels.get(&tok) {
                    out.push_str(&format!("<fx:{l}>"));
                } else {
                    let n = long.len() + 1;
                    let k = *long.entry(tok).or_insert(n);
                    out.push_str(&format!("<H#{k}>"));
                }
                i = j;
                continue;
            }
            let after_id = ["record:", "object:"]
                .iter()
                .any(|p| i >= p.len() && chars[i - p.len()..i].iter().collect::<String>() == *p);
            if end_ok && after_id && (4..64).contains(&tok.len()) && tok.len() != 40 {
                out.push_str("<abbrev>");
                i = j;
                continue;
            }
            if end_ok && tok.len() == 32 {
                let n = short.len() + 1;
                let k = *short.entry(tok).or_insert(n);
                out.push_str(&format!("<h#{k}>"));
                i = j;
                continue;
            }
            out.push_str(&tok);
            i = j;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// The length of an RFC 3339 UTC time at the start of `c`, if one is there.
fn timestamp(c: &[char]) -> Option<usize> {
    let shape = "dddd-dd-ddTdd:dd:dd";
    if c.len() < shape.len() + 1 {
        return None;
    }
    for (k, s) in shape.chars().enumerate() {
        let ok = match s {
            'd' => c[k].is_ascii_digit(),
            _ => c[k] == s,
        };
        if !ok {
            return None;
        }
    }
    let mut n = shape.len();
    if c[n] == '.' {
        n += 1;
        while n < c.len() && c[n].is_ascii_digit() {
            n += 1;
        }
    }
    (n < c.len() && c[n] == 'Z').then_some(n + 1)
}
