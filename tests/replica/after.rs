//! What the runner checks after every crash and every kill: verify of the
//! epoch with its scope file's `[replica]` table, as the site's audit runs
//! it, finds only informational findings; `HEAD` is the old or a new unit
//! head; the only leftovers are the kinds a crash may leave; the sender's
//! state parses with no false sticky code; and a retry admits.
//! §FS-acceptance.7 item 3 §FS-replica.14 item 5 §FS-replica.12 item 3
#![warn(dead_code, unused_imports)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::{read_record, record_path};
use crate::replica_epoch_readers::reader_verifier;
use crate::replica_pair::{ended, level, Pair};

/// The origin's chain from its `HEAD`: each record's id and `seq`.
pub fn chain(p: &Pair) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    let mut next = Some(crate::common::head(&p.o.vault));
    while let Some(id) = next {
        let r = read_record(&p.o.vault, &id);
        out.insert(id, r["seq"].as_str().unwrap().parse().unwrap());
        next = r["parent"].as_str().map(String::from);
    }
    out
}

/// Home's `HEAD` of the scope's epoch 1, when there is one.
pub fn home_head(p: &Pair) -> Option<String> {
    let text = fs::read_to_string(p.epoch().join("HEAD")).ok()?;
    Some(text.trim_end().to_string())
}

/// `histor --scope work --store V verify`, with an isolated
/// `XDG_CONFIG_HOME` that holds the origin's scope file and a `[replica]`
/// table naming an epoch directory with home's epoch 1 control: the run's
/// exit and its document. §FS-replica.12 item 3 §FS-replica.11 item 5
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
    let doc = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code().unwrap_or(-1), doc)
}

/// The audit passes: exit 0, `ok`, and only informational findings.
pub fn audited(p: &Pair, what: &str) {
    let (code, doc) = audit(p);
    assert_eq!((code, &doc["status"]), (0, &json!("ok")), "{what}: {doc}");
}

/// Every check but the retry, after a crash or a kill. `before` is home's
/// `HEAD` before the session, `None` when the epoch had none.
pub fn after_crash(p: &Pair, before: Option<&str>, what: &str) {
    let chain = chain(p);
    let floor = before.map_or(0, |b| chain[b]);
    match home_head(p) {
        Some(h) => {
            let seq = chain.get(&h).copied();
            assert!(
                seq.is_some_and(|s| s >= floor),
                "{what}: home's HEAD {h} is neither the old head nor a later unit's"
            );
            assert!(
                record_path(&p.epoch(), &h).exists(),
                "{what}: HEAD's record"
            );
            audited(p, what);
        }
        // A first commit, or its removal, leaves a vault with no HEAD.
        None => assert!(before.is_none(), "{what}: home lost its HEAD"),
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

/// The retry: a send with no failpoint admits through the origin's head,
/// home holds the chain level, with only `expected` findings, and the
/// audit passes.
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
}

/// A fresh directory for a pause directory or other scratch of `p`'s.
pub fn scratch(p: &Pair, name: &str) -> PathBuf {
    let d = p.home.env.dir.join(name);
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
