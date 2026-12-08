//! What the runner checks after every crash and every kill: verify of the
//! epoch with its scope file's `[replica]` table, as the site's audit runs
//! it, finds only informational findings, or `head_missing` alone in a
//! vault the crash left with no `HEAD`; `HEAD` is the old head or the last
//! record of a unit; the only leftovers are the kinds a crash may leave;
//! the sender's state parses with no false sticky code; and a retry admits
//! and reclaims what it says it reclaims, or, when it takes no lock, the
//! next lock does.
//! §FS-acceptance.7 item 3 §FS-replica.14 item 5 §FS-replica.12 item 3
#![warn(dead_code, unused_imports)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common::record_path;
use crate::replica_epoch_readers::reader_verifier;
use crate::replica_pair::{ended, level, Pair};
use crate::replica_wire::{files, sessions_left};
use crate::units::{chain, ends, seq_of};

/// Home's `HEAD` of the scope's epoch 1, when there is one.
pub fn home_head(p: &Pair) -> Option<String> {
    let text = fs::read_to_string(p.epoch().join("HEAD")).ok()?;
    Some(text.trim_end().to_string())
}

/// `histor --scope work --store V verify`, with an isolated
/// `XDG_CONFIG_HOME` that holds the origin's scope file and a `[replica]`
/// table naming an epoch directory with home's epoch 1 control: the run's
/// exit and its document, or its error envelope when it printed none.
/// §FS-replica.12 item 3 §FS-replica.11 item 5
pub fn audit(p: &Pair) -> (i32, Value) {
    let dir = p.home.env.dir.join("audit");
    let _ = fs::remove_dir_all(&dir);
    let epoch = dir.join("epoch");
    let scopes = dir.join("config/histor/scopes");
    fs::create_dir_all(&epoch).unwrap();
    fs::create_dir_all(&scopes).unwrap();
    let control = p
        .home
        .control
        .join("epochs")
        .join(format!("{}.e1.json", p.o.scope));
    fs::copy(&control, epoch.join("epoch.json")).unwrap();
    fs::copy(
        control.with_extension("json.sig"),
        epoch.join("epoch.json.sig"),
    )
    .unwrap();
    let text = fs::read_to_string(p.o.env.scope_file("work")).unwrap();
    let table = format!(
        "\n[replica]\ncontrol = \"{}\"\ncontrol_verifier = \"{}\"\nepoch = 1\n",
        epoch.display(),
        reader_verifier()
    );
    fs::write(scopes.join("work.toml"), text + &table).unwrap();
    let store = p.epoch().display().to_string();
    let mut cmd = p
        .home
        .env
        .command(&["--json", "--scope", "work", "--store", &store, "verify"]);
    let out = cmd
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .output()
        .unwrap();
    let doc = serde_json::from_slice(&out.stdout)
        .or_else(|_| serde_json::from_slice(&out.stderr))
        .unwrap_or(Value::Null);
    (out.status.code().unwrap_or(-1), doc)
}

/// The audit passes: exit 0, `ok`, and only informational findings.
pub fn audited(p: &Pair, what: &str) {
    let (code, doc) = audit(p);
    assert_eq!((code, &doc["status"]), (0, &json!("ok")), "{what}: {doc}");
}

/// The codes of an audit's findings, in its order.
fn codes(doc: &Value) -> Vec<&str> {
    let all = doc["findings"].as_array().into_iter().flatten();
    all.map(|f| f["code"].as_str().unwrap_or_default())
        .collect()
}

/// The audit of an epoch a crash left with no `HEAD`: `head_missing`
/// alone in a vault, `scope_unknown` where no `VAULT_FORMAT` was written
/// either. §FS-acceptance.7 item 3 §FS-replica.14 item 5 §FS-vault.1
fn headless(p: &Pair, what: &str) {
    let (code, doc) = audit(p);
    if p.epoch().join("VAULT_FORMAT").exists() {
        let found = (code, &doc["status"], codes(&doc));
        let want = (1, &json!("failed"), vec!["head_missing"]);
        assert_eq!(found, want, "{what}: a vault with no HEAD: {doc}");
    } else {
        let found = (code, &doc["code"]);
        assert_eq!(found, (1, &json!("scope_unknown")), "{what}: {doc}");
    }
}

/// Every check but the retry, after a crash or a kill. `before` is home's
/// `HEAD` before the session, `None` when the epoch had none.
pub fn after_crash(p: &Pair, before: Option<&str>, what: &str) {
    let chain = chain(p);
    let floor = before.map_or(0, |b| {
        seq_of(&chain, b).expect("the old head is the origin's")
    });
    // Home makes its genesis from the pinned scope: units start after it.
    let old = before.unwrap_or(&chain[0].0);
    let units = ends(&chain, floor);
    match home_head(p) {
        Some(h) => {
            assert!(
                h == old || units.contains(&h),
                "{what}: home's HEAD {h} is neither the old head nor a unit's last record"
            );
            assert!(
                record_path(&p.epoch(), &h).exists(),
                "{what}: HEAD's record"
            );
            audited(p, what);
        }
        // A first commit, or its removal, leaves a vault with no HEAD.
        None => {
            assert!(before.is_none(), "{what}: home lost its HEAD");
            headless(p, what);
        }
    }
    let strays = crate::orphans::strays(p);
    assert!(
        strays.is_empty(),
        "{what}: leftovers of no kind a crash may leave: {strays:?}"
    );
    let s = crate::replica_status::status(&p.o);
    assert_eq!(
        (&s["sticky"], &s["fault"]),
        (&Value::Null, &Value::Null),
        "{what}: a sticky code no crash makes: {s}"
    );
}

/// The informational findings a crash after `HEAD` left that the retry
/// keeps, in verify's order: those of a home already at the origin's head,
/// where the retry appends nothing and takes no lock. The derived files a
/// crash left stale or missing stay so, and so do the files it was staging
/// for them in the vault's `tmp/`, which only the next lock reclaims.
/// §FS-verify.3 §FS-append.1 §FS-replica.14 item 5
pub fn kept(p: &Pair) -> Vec<String> {
    let at = p.origin_head()["head"].as_str().map(String::from);
    if home_head(p) != at {
        return Vec::new();
    }
    let store = p.epoch().display().to_string();
    let run = p.home.env.histor(&["--json", "verify", "--store", &store]);
    let all = run.json()["findings"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let staged = |f: &Value| f["detail"].as_str().is_some_and(|d| d.starts_with("tmp/"));
    let keep = |f: &&Value| match f["code"].as_str() {
        Some("index_missing" | "index_stale") => true,
        Some("orphan_staging") => staged(f),
        _ => false,
    };
    let codes = all.iter().filter(keep).map(|f| f["code"].as_str());
    codes.map(|c| c.unwrap_or_default().to_string()).collect()
}

/// What the retry kept, gone under the next lock: a `reindex` of home's
/// epoch takes it, reclaims the vault's `tmp/` and rebuilds the derived
/// files, and home is level with the origin with none of `kept`'s
/// findings left. §FS-replica.14 item 5 §FS-append.2 item 1 §FS-reindex
pub fn relocked(p: &Pair, kept: &[String], what: &str) {
    let store = p.epoch().display().to_string();
    let run = p.home.env.histor(&["--json", "--store", &store, "reindex"]);
    assert_eq!(run.code, 0, "{what}: the reindex: {}", run.out());
    let staged = files(&p.epoch().join("tmp"));
    assert!(
        staged.is_empty(),
        "{what}: V/tmp under the lock: {staged:?}"
    );
    let found = crate::replica_repair::findings(&p.home, &p.epoch());
    let rest = found.iter().filter(|f| !kept.contains(f));
    level(
        p,
        &p.origin_head(),
        &rest.map(String::as_str).collect::<Vec<_>>(),
    );
}

/// The files below `dir` whose name ends `.tmp`.
fn temporary(dir: &Path) -> Vec<PathBuf> {
    let all = files(dir).into_iter();
    all.filter(|f| f.to_string_lossy().ends_with(".tmp"))
        .collect()
}

/// The retry: a send with no failpoint admits through the origin's head,
/// home holds the chain level, with only `expected` findings, and the
/// audit passes. What a crash may leave for the next lock, receive or
/// write to reclaim is gone once the retry has done it: the vault's `tmp/`
/// after a unit, every session directory, and the sender's temporary
/// files, since every send writes its state. §FS-replica.14 item 5
pub fn retried(p: &Pair, expected: &[&str], what: &str) {
    let (code, r) = p.send();
    let head = p.origin_head();
    let (status, _) = ended(&r);
    assert!(
        code == 0 && (status == "sent" || status == "noop"),
        "{what}: the retry: {r}"
    );
    assert_eq!(r["receipt"], head, "{what}: the retry's receipt");
    level(p, &head, expected);
    audited(p, what);
    if r["units"] != json!(0) {
        let staged = files(&p.epoch().join("tmp"));
        assert!(staged.is_empty(), "{what}: V/tmp after a unit: {staged:?}");
    }
    let sessions = sessions_left(&p.home);
    assert_eq!(sessions, 0, "{what}: session directories in incoming");
    let left = temporary(&p.o.state);
    assert!(
        left.is_empty(),
        "{what}: the sender's temporary files: {left:?}"
    );
}

/// A fresh directory for a pause directory or other scratch of `p`'s.
pub fn scratch(p: &Pair, name: &str) -> PathBuf {
    let d = p.home.env.dir.join(name);
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
