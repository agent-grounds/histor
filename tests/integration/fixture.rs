//! Synthetic git repositories, rhei roots and scopes for the capture tests.
//! Every byte here is made up by the test that uses it.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::common::{histor_bin, read_record, Env, Run};

/// Git with no user or system configuration and fixed identities.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "A")
        .env("GIT_AUTHOR_EMAIL", "a@example.invalid")
        .env("GIT_COMMITTER_NAME", "A")
        .env("GIT_COMMITTER_EMAIL", "a@example.invalid")
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A new repository with one commit on `main`.
pub fn repo(dir: &Path, format: &str) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    git(
        dir,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={format}"),
        ],
    );
    commit(dir, "a.txt", "one\n", "first");
    fs::canonicalize(dir).unwrap()
}

/// Writes `file` and commits it, returning the new full oid.
pub fn commit(dir: &Path, file: &str, text: &str, msg: &str) -> String {
    fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", "--", file]);
    git(dir, &["commit", "-q", "-m", msg]);
    git(dir, &["rev-parse", "HEAD"])
}

/// A synthetic rhei root with a plan, a task, the machine, a lock, a
/// dashboard, one start record with its recorded prompt, and one invocation
/// naming a session whose transcript lives at `transcript`.
pub fn rhei_root(dir: &Path, native: &str, transcript: &Path) -> PathBuf {
    fs::create_dir_all(dir.join("tasks")).unwrap();
    fs::create_dir_all(dir.join(".rhei")).unwrap();
    fs::write(dir.join("demo.rhei.md"), "# Plan\n").unwrap();
    fs::write(dir.join("demo.rhei.md.lock"), "").unwrap();
    fs::write(dir.join("tasks/demo.1.md"), "task\n").unwrap();
    fs::write(dir.join("states.yaml"), "states: []\n").unwrap();
    fs::write(dir.join(".rhei/owner"), "x\n").unwrap();
    let prompt = b"You are a synthetic agent.\n";
    let sha = crate::common::sha256(prompt);
    let ev = dir.join("runtime/evidence");
    fs::create_dir_all(ev.join("runs/r1")).unwrap();
    fs::create_dir_all(ev.join("objects/sha256")).unwrap();
    fs::write(ev.join("objects/sha256").join(&sha), prompt).unwrap();
    fs::write(
        ev.join("runs/r1/k.start.json"),
        format!(r#"{{"prompt":{{"sha256":"{sha}","stored":"original"}}}}"#),
    )
    .unwrap();
    fs::write(dir.join("runtime/dashboard.html"), "<html></html>\n").unwrap();
    let inv = dir.join("runtime/accounting/invocations");
    fs::create_dir_all(&inv).unwrap();
    fs::write(
        inv.join("i1.json"),
        format!(
            r#"{{"agent":"claude-code","cli_session":{{"id":"{native}","store_path":"{}"}}}}"#,
            transcript.display()
        ),
    )
    .unwrap();
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    // A transcript names its session, as every harness's does.
    let line = format!("{{\"synthetic\":true,\"sessionId\":\"{native}\"}}\n");
    fs::write(transcript, line).unwrap();
    fs::canonicalize(dir).unwrap()
}

impl Env {
    /// `histor init` with plan roots and repositories, then the given edits
    /// to the scope file, each an exact `(old, new)` replacement.
    pub fn scope(&self, name: &str, plans: &[&Path], repos: &[&Path], edits: &[(&str, &str)]) {
        let mut args: Vec<String> = vec![
            "init".into(),
            name.into(),
            "--sources".into(),
            "rhei".into(),
        ];
        for p in plans {
            fs::create_dir_all(p).unwrap();
            args.extend(["--plan-root".into(), p.display().to_string()]);
        }
        for r in repos {
            args.extend(["--repo".into(), r.display().to_string()]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = self.histor(&args);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        let file = self.scope_file(name);
        let mut text = fs::read_to_string(&file).unwrap();
        for (old, new) in edits {
            assert!(text.contains(old), "{old} is not in the scope file");
            text = text.replacen(old, new, 1);
        }
        fs::write(&file, text).unwrap();
    }

    /// Runs histor in `dir` with `env` and `stdin`.
    pub fn histor_in(&self, dir: &Path, args: &[&str], env: &[(&str, &str)], stdin: &[u8]) -> Run {
        let mut cmd = Command::new(histor_bin());
        cmd.args(args)
            .current_dir(dir)
            .env("GIT_CEILING_DIRECTORIES", self.ceiling())
            .env("HOME", self.dir.join("home"))
            .env("XDG_DATA_HOME", self.dir.join("data"))
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env_remove("HISTOR_SCOPES")
            .env_remove("HISTOR_WORK")
            .env_remove("HISTOR_WORKTREE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
        child.stdin.take().unwrap().write_all(stdin).unwrap();
        let out = child.wait_with_output().unwrap();
        Run {
            code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: out.stderr,
        }
    }

    /// The repository id `init` gave a checkout.
    pub fn repo_id(&self, scope: &str) -> String {
        let text = fs::read_to_string(self.scope_file(scope)).unwrap();
        let at = text.find("id            = \"local:").unwrap();
        text[at + 17..at + 17 + 38].to_string()
    }
}

/// The record's decoded body.
pub fn body(env: &Env, scope: &str, record: &str) -> Value {
    let vault = env.vault(scope);
    let r = read_record(&vault, record);
    let bytes = object(env, scope, r["body"].as_str().unwrap());
    serde_json::from_slice(&bytes).unwrap()
}

/// An object's decompressed bytes.
pub fn object(env: &Env, scope: &str, id: &str) -> Vec<u8> {
    let p = crate::common::object_path(&env.vault(scope), id);
    zstd::stream::decode_all(&fs::read(p).unwrap()[..]).unwrap()
}

/// The record's tree entries, as `(path, kind, object)`.
pub fn tree(env: &Env, scope: &str, record: &str) -> Vec<(String, String, Option<String>)> {
    let r = read_record(&env.vault(scope), record);
    let Some(t) = r["tree"].as_str() else {
        return Vec::new();
    };
    let v: Value = serde_json::from_slice(&object(env, scope, t)).unwrap();
    v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["path"].as_str().unwrap_or_default().to_string(),
                e["kind"].as_str().unwrap().to_string(),
                e["object"].as_str().map(String::from),
            )
        })
        .collect()
}

/// Whether git is on this machine.
pub fn has_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}
