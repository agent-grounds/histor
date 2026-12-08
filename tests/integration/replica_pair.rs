//! A real sender and a real receiver: an origin scope `work` that histor
//! itself writes in a scratch home, by `keep`, `begin`, `link` and `erase`
//! over a synthetic repository and rhei root, and an enrolled home whose
//! epoch vault the first unit makes; `send --via` runs `receive` on the
//! child's stdin and stdout, two histor processes over one pipe pair. The
//! end-to-end tests share it. Only a `failpoints` build reads the
//! self-owned enrollment a test can write.
#![cfg(feature = "failpoints")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::common::{head, histor_bin, object_path, read_record, record_path, Env, Run};
use crate::fixture::{git, repo, rhei_root};
use crate::replica_peer::{read_only, verifier, Home};
use crate::replica_repair::findings;
use crate::replica_sender::{head_of, Origin};
use crate::replica_wire::{buffers, ledger, vault};

/// An origin and the home that enrolls its scope.
pub struct Pair {
    pub o: Origin,
    pub home: Home,
    pub app: PathBuf,
    /// The policy id the origin's records name, which home pins.
    pub policy: String,
}

impl Pair {
    /// The origin's first revision kept and a work begun, a capture and a
    /// bind, and a home that pins the policy those records name.
    pub fn new(tag: &str) -> Pair {
        Pair::with(tag, &[])
    }

    /// As [`Pair::new`], each `(old, new)` replaced in both the enrollment
    /// and the sender's configuration, such as a limit.
    pub fn with(tag: &str, edits: &[(&str, &str)]) -> Pair {
        let env = Env::new(&format!("{tag}-origin"));
        let app = repo(&env.dir.join("app"), "sha1");
        let plans = env.dir.join("plans");
        env.scope("work", &[&plans], &[&app], &[]);
        let vault = env.vault("work");
        let mut p = Pair {
            o: Origin::with(env, vault),
            home: Home::new(tag),
            app,
            policy: String::new(),
        };
        p.keep("b.txt");
        p.begin();
        let r = read_record(&p.o.vault, &head(&p.o.vault));
        p.policy = r["policy"].as_str().unwrap().to_string();
        p.home.enroll(&[&p.o.scope]);
        let hex = p.policy.trim_start_matches("object:");
        let mut text = p.home.enrollment_text(&[&p.o.scope], &verifier());
        text = text.replace("policies = []", &format!("policies = [\"{hex}\"]"));
        let mut config = fs::read_to_string(&p.o.config).unwrap();
        for (old, new) in edits {
            text = text.replace(old, new);
            config = config.replace(old, new);
        }
        read_only(&p.home.enrollment, text.as_bytes());
        fs::write(&p.o.config, config).unwrap();
        p
    }

    /// Commits `file` holding `bytes` and keeps the new revision: one
    /// capture, its id.
    pub fn keep_bytes(&self, file: &str, bytes: &[u8]) -> String {
        fs::write(self.app.join(file), bytes).unwrap();
        self.keep_written(file)
    }

    /// Commits `file`, already written in the repository, and keeps the new
    /// revision: one capture, its id.
    pub fn keep_written(&self, file: &str) -> String {
        git(&self.app, &["add", "--", file]);
        git(&self.app, &["commit", "-q", "-m", file]);
        let rev = git(&self.app, &["rev-parse", "HEAD"]);
        let app = self.app.to_str().unwrap();
        let args = ["--json", "keep", "--scope", "work", "--repo", app, &rev];
        let r = self.o.env.histor(&args);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        head(&self.o.vault)
    }

    /// Commits a small `file` and keeps the new revision.
    pub fn keep(&self, file: &str) -> String {
        self.keep_bytes(file, format!("{file}\n").as_bytes())
    }

    /// `begin` in the repository: one bind, its id.
    pub fn begin(&self) -> String {
        let args = ["begin", "--scope", "work"];
        let r = self.o.env.histor_in(&self.app, &args, &[], b"");
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        head(&self.o.vault)
    }

    /// Erases `object`: an intent and its completion, the completion's id.
    pub fn erase(&self, object: &str) -> String {
        let args = ["erase", "--scope", "work", "--reason", "synthetic", object];
        let r = self.o.env.histor(&args);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        head(&self.o.vault)
    }

    /// Links revision `rev` of the repository to the work of bind `bind`:
    /// one declare, its id.
    pub fn link(&self, rev: &str, bind: &str) -> String {
        let work = read_record(&self.o.vault, bind)["work"][0].clone();
        let (app, target) = (self.app.to_str().unwrap(), format!("git:sha1:{rev}"));
        let args = ["link", "--scope", "work", "--repo", app, "--as", "lands"];
        let r = self
            .o
            .env
            .histor(&[&args[..], &[&target, work.as_str().unwrap()]].concat());
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        head(&self.o.vault)
    }

    /// Keeps a synthetic rhei root under the scope's plan root, with `n`
    /// task files and an empty one: one capture whose tree names each, its
    /// id. Every byte is made up here.
    pub fn keep_root(&self, n: usize) -> String {
        let env = &self.o.env;
        let transcript = env
            .dir
            .join("h/.codex/sessions/2026/11/28/rollout-x-s-1.jsonl");
        let root = rhei_root(&env.dir.join("plans/r1"), "s-1", &transcript);
        for i in 0..n {
            fs::write(root.join(format!("tasks/t{i}.md")), format!("task {i}\n")).unwrap();
        }
        fs::write(root.join("tasks/empty.md"), "").unwrap();
        let r = env.histor(&["keep", "--scope", "work", root.to_str().unwrap()]);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        head(&self.o.vault)
    }

    /// Records the loss of a revision no repository holds: one loss, its id.
    pub fn loss(&self) -> String {
        let (app, gone) = (self.app.to_str().unwrap(), "1".repeat(40));
        let args = [
            "keep",
            "--scope",
            "work",
            "--repo",
            app,
            "--allow-loss",
            "synthetic",
            &gone,
        ];
        let r = self.o.env.histor(&args);
        assert_eq!(r.code, 0, "{}", String::from_utf8_lossy(&r.stderr));
        head(&self.o.vault)
    }

    /// The body object of record `id` at the origin.
    pub fn body(&self, id: &str) -> String {
        let r = read_record(&self.o.vault, id);
        r["body"].as_str().unwrap().to_string()
    }

    /// `histor --json replica send --config <this> --via <histor> replica
    /// receive --enrollment <home's>`, with `env` set, not yet run; the
    /// origin's observations aged first, so its records have passed the hold.
    pub fn command(&self, env: &[(&str, &str)]) -> std::process::Command {
        self.o.age();
        let mut cmd = self.unaged(&[]);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd
    }

    /// As [`Pair::command`], `args` before `--via`, with the observations
    /// left as the sender wrote them: a record waits the hold from the
    /// sender's first sight of it.
    pub fn unaged(&self, args: &[&str]) -> std::process::Command {
        let mut cmd = self
            .o
            .env
            .command(&["--json", "replica", "send", "--config"]);
        cmd.arg(&self.o.config)
            .args(args)
            .arg("--via")
            .arg(histor_bin())
            .args(["replica", "receive", "--enrollment"])
            .arg(&self.home.enrollment);
        cmd
    }

    /// One send over the real receive: its exit and its one result, which
    /// is also the run's one log line.
    pub fn send(&self) -> (i32, Value) {
        self.outcome(self.command(&[]))
    }

    /// Runs `cmd`, a send over the real receive: its exit and its one
    /// result, which is also the run's one log line.
    pub fn outcome(&self, mut cmd: std::process::Command) -> (i32, Value) {
        let out = cmd.output().unwrap();
        let r = Run {
            code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: out.stderr,
        };
        let result = r.json();
        assert_eq!(result["schema"], "histor.replica.result.v1", "one result");
        assert_eq!(
            self.o.logged(),
            std::slice::from_ref(&result),
            "the log line"
        );
        assert!(
            r.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&r.stderr)
        );
        (r.code, result)
    }

    /// The epoch vault the first unit makes at home.
    pub fn epoch(&self) -> PathBuf {
        vault(&self.home, &self.o.scope)
    }

    /// The origin's head as the wire writes it.
    pub fn origin_head(&self) -> Value {
        let id = head(&self.o.vault);
        let seq: u64 = read_record(&self.o.vault, &id)["seq"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        head_of(seq, &id)
    }

    /// The `(event, verdict or code)` of home's ledger lines past `from`.
    pub fn events(&self, from: usize) -> Vec<(String, String)> {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        ledger(&self.home)[from..]
            .iter()
            .map(|l| (text(&l["event"]), text(&l["verdict"]) + &text(&l["code"])))
            .collect()
    }
}

/// A ledger event as [`Pair::events`] reads it.
pub fn event(name: &str, outcome: &str) -> (String, String) {
    (name.to_string(), outcome.to_string())
}

/// The `(status, code)` of a result.
pub fn ended(r: &Value) -> (&str, &Value) {
    (r["status"].as_str().unwrap(), &r["code"])
}

/// The SHA-256 and length of an object file's plaintext, decoded a piece at
/// a time, so the test holds no object whole.
fn plain(f: &Path) -> (String, u64) {
    let mut d = zstd::stream::read::Decoder::new(File::open(f).unwrap()).unwrap();
    let (mut hash, mut buf, mut len) = (Sha256::new(), vec![0u8; 64 << 10], 0);
    loop {
        match d.read(&mut buf).unwrap() {
            0 => break,
            n => (hash.update(&buf[..n]), len += n as u64),
        };
    }
    let hex = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    (hex, len)
}

/// Home's `unit` lines, each held to the origin's chain from genesis, as
/// the sender sends to a home that lost nothing: its `records`; its
/// `objects`, those its records are the first to name and no erasure
/// through it withholds; its `bytes`, their plaintext and its records'
/// lengths; and its largest record. §FS-replica.7 item 2 §FS-replica.6 item 4
pub fn accounted(p: &Pair) {
    let mut chain = Vec::new();
    let mut next = Some(head(&p.o.vault));
    while let Some(id) = next {
        let bytes = fs::read(record_path(&p.o.vault, &id)).unwrap();
        let r: Value = serde_json::from_slice(&bytes).unwrap();
        next = r["parent"].as_str().map(String::from);
        chain.push((bytes.len() as u64, r));
    }
    chain.reverse();
    let strings = |v: &Value| -> Vec<String> {
        let all = v.as_array().into_iter().flatten();
        all.map(|x| x.as_str().unwrap().to_string()).collect()
    };
    let mut erased: BTreeMap<String, usize> = BTreeMap::new();
    for (seq, (_, r)) in chain.iter().enumerate().rev() {
        if r["kind"] == "erase-intent" {
            erased.extend(
                strings(&r["erasure"]["targets"])
                    .into_iter()
                    .map(|t| (t, seq)),
            );
        }
    }
    let mut seen: BTreeSet<String> = strings(&chain[0].1["objects"]).into_iter().collect();
    let mut from = 1;
    for l in ledger(&p.home).into_iter().filter(|l| l["event"] == "unit") {
        let to: usize = l["head"]["seq"].as_str().unwrap().parse().unwrap();
        let mut bytes: u64 = chain[from..=to].iter().map(|(n, _)| n).sum();
        let mut objects = 0;
        for (_, r) in &chain[from..=to] {
            for o in strings(&r["objects"]) {
                if seen.insert(o.clone()) && erased.get(&o).is_none_or(|e| *e > to) {
                    // An object erased since is read from home, which keeps it.
                    let f = [&p.o.vault, &p.epoch()].map(|v| object_path(v, &o));
                    let f = f.iter().find(|f| f.exists()).unwrap();
                    bytes += plain(f).1;
                    objects += 1;
                }
            }
        }
        let largest = chain[from..=to].iter().map(|(n, _)| *n).max().unwrap();
        let want = [(to - from + 1) as u64, objects, bytes, largest].map(|n| n.to_string());
        let got = ["records", "objects", "bytes", "record_bytes"].map(|k| l[k].to_string());
        assert_eq!(got, want.map(|n| format!("\"{n}\"")), "{l}");
        from = to + 1;
    }
}

/// Home's epoch vault holds the origin's chain through `through`: `HEAD`,
/// each record byte for byte, and each object a record names that the
/// origin still holds, its plaintext hashing to its id; verify finds only
/// `expected` and no buffer is left.
pub fn level(p: &Pair, through: &Value, expected: &[&str]) {
    let id = through["head"].as_str().unwrap();
    assert_eq!(head(&p.epoch()), id, "home's HEAD");
    let mut next = Some(id.to_string());
    while let Some(id) = next {
        let bytes = fs::read(record_path(&p.o.vault, &id)).unwrap();
        assert_eq!(fs::read(record_path(&p.epoch(), &id)).unwrap(), bytes);
        let r: Value = serde_json::from_slice(&bytes).unwrap();
        for o in r["objects"].as_array().unwrap() {
            let o = o.as_str().unwrap();
            if object_path(&p.o.vault, o).exists() {
                let home = plain(&object_path(&p.epoch(), o)).0;
                assert_eq!(
                    format!("object:{home}"),
                    o,
                    "home's plaintext hashes to its id"
                );
            }
        }
        next = r["parent"].as_str().map(String::from);
    }
    assert_eq!(findings(&p.home, &p.epoch()), expected);
    assert_eq!(buffers(&p.home), Vec::<PathBuf>::new());
}
