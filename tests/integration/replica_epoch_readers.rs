//! A replica epoch as its readers see it (§FS-replica.11 items 5-6): the
//! scope file's `[replica]` table names the epoch directory, whose control
//! every reader verifies before any read and whose carried set every reader
//! withholds; verify reports a carried target it finds named, and fails
//! without the control; a scope image is an epoch package, published whole
//! or not at all (§FS-restore.6); after a restore the owner erases what the
//! chain references and `keep` refuses the rest. The epoch here is a local
//! vault: a reader cannot tell, and needs no home.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::common::{append, canonical, head, object_path, read_record, sha256, Env, Run, WORK_A};
use crate::replica_peer::script;

pub const X: &[u8] = b"TOKEN=SYNTHETIC-CARRIED-X\n";
pub const Y: &[u8] = b"TOKEN=SYNTHETIC-CARRIED-Y\n";
/// The body of the record after X's: canonical JSON, as every body is.
pub const KEPT: &[u8] = b"\"kept\"\n";

/// `object:` and the SHA-256 of `bytes`.
pub fn oid(bytes: &[u8]) -> String {
    format!("object:{}", sha256(bytes))
}

/// A verifier for a reader, which runs it in its own environment: it
/// accepts a statement whose `.sig` holds its SHA-256.
pub fn reader_verifier() -> String {
    script(
        "#!/bin/sh\n[ \"$(/usr/bin/sha256sum < \"$1\" | /usr/bin/cut -d ' ' -f 1)\" = \
         \"$(/bin/cat \"$1.sig\")\" ]\n",
    )
}

/// Scope `demo` read as epoch 2 of a replica: X named at seq 1 and never
/// held, Y named by no record, both carried by the control in `dir`.
pub struct Epoch {
    pub env: Env,
    pub vault: PathBuf,
    pub scope: String,
    pub dir: PathBuf,
    pub control: Vec<u8>,
    /// The record naming X.
    pub rx: String,
}

impl Epoch {
    pub fn new(tag: &str) -> Epoch {
        let env = Env::new(tag);
        env.scope("demo", &[&env.dir.join("plans")], &[], &[]);
        let vault = env.vault("demo");
        let scope = read_record(&vault, &head(&vault))["scope"]
            .as_str()
            .unwrap()
            .to_string();
        let rx = append(&vault, &[WORK_A], Some(X));
        fs::remove_file(object_path(&vault, &oid(X))).unwrap();
        append(&vault, &[WORK_A], Some(KEPT));
        assert_eq!(env.histor(&["reindex", "--scope", "demo"]).code, 0);
        let mut carried = vec![oid(X), oid(Y)];
        carried.sort();
        let at = json!({"seq": "1", "head": rx});
        let control = canonical(&json!({
            "schema": "histor.epoch.v1", "scope": scope, "old_epoch": "1", "old_head": at,
            "receipted": at, "corrected": at, "epoch": "2", "endpoint": "demo-m1.e2",
            "rejected": [], "carried": carried,
        }));
        let dir = env.dir.join("epoch-dir");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("epoch.json"), &control).unwrap();
        fs::write(dir.join("epoch.json.sig"), sha256(&control)).unwrap();
        fs::write(dir.join("witness.jsonl"), b"{\"synthetic\":true}\n").unwrap();
        fs::write(dir.join("manifest.json"), b"{\"synthetic\":true}\n").unwrap();
        let e = Epoch {
            env,
            vault,
            scope,
            dir,
            control,
            rx,
        };
        e.name(&e.dir.clone());
        e
    }

    /// Names `dir` as the epoch directory in the scope file.
    pub fn name(&self, dir: &Path) {
        let file = self.env.scope_file("demo");
        let text = fs::read_to_string(&file).unwrap();
        let text = text.split("\n[replica]\n").next().unwrap().to_string();
        let table = format!(
            "\n[replica]\ncontrol = \"{}\"\ncontrol_verifier = \"{}\"\nepoch = 2\n",
            dir.display(),
            reader_verifier()
        );
        fs::write(&file, text + &table).unwrap();
    }

    pub fn histor(&self, args: &[&str]) -> Run {
        self.env.histor(args)
    }
}

/// The findings of a `verify --json` run, as `(code, object)`.
pub fn findings(r: &Run) -> Vec<(String, Value)> {
    let doc = r.json();
    let all = doc["findings"].as_array().unwrap().clone();
    all.iter()
        .map(|f| (f["code"].as_str().unwrap().to_string(), f["object"].clone()))
        .collect()
}

/// `cmd` with no network, when an unprivileged namespace is allowed.
fn unshared(cmd: &Command) -> Option<Command> {
    let probe = Command::new("unshare")
        .args(["--user", "--map-current-user", "--net", "true"])
        .status();
    if !probe.is_ok_and(|s| s.success()) {
        // CI sets this where it lifts the namespace restriction.
        assert!(std::env::var_os("HISTOR_TEST_UNSHARE").is_none());
        return None;
    }
    let mut w = Command::new("unshare");
    w.args(["--user", "--map-current-user", "--net"])
        .arg(cmd.get_program())
        .args(cmd.get_args());
    for (k, v) in cmd.get_envs() {
        match v {
            Some(v) => w.env(k, v),
            None => w.env_remove(k),
        };
    }
    w.current_dir(cmd.get_current_dir().unwrap());
    Some(w)
}

/// §FS-verify.2 item 5 §FS-replica.11 items 5-6: with its control, verify
/// is `ok` and names X, which a record names, informational `erased`, and
/// not Y, which none names; `show` refuses X `erased`, per the control,
/// and with no network the same. `--store` alone reads the chain alone, so
/// the X its record references fails it. The control is read, not changed.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_replica_epoch_withholds_its_carried_set_from_every_reader() {
    let e = Epoch::new("epoch-readers");
    let v = e.histor(&["--json", "verify", "--scope", "demo"]);
    assert_eq!(v.code, 0, "{}", v.out());
    assert_eq!(v.json()["status"], "ok");
    let erased: Vec<_> = (v.json()["findings"].as_array().unwrap().iter())
        .filter(|f| f["code"] == "erased")
        .map(|f| (f["object"].clone(), f["record"].clone()))
        .collect();
    assert_eq!(erased, vec![(json!(oid(X)), json!(e.rx))]);
    let show = e.histor(&["--json", "show", "--scope", "demo", &oid(X)]);
    assert_eq!(show.code, 1, "{}", show.out());
    assert_eq!(show.error()["code"], "erased");
    let detail = show.error()["detail"].as_str().unwrap().to_string();
    assert!(detail.contains("control record"), "{detail}");
    let cmd = e.env.command(&["--json", "verify", "--scope", "demo"]);
    if let Some(mut c) = unshared(&cmd) {
        let out = c.output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(out.stdout, v.stdout);
    }
    let store = e.vault.to_str().unwrap();
    let alone = e.histor(&["--json", "--store", store, "verify"]);
    assert_eq!(alone.code, 1, "{}", alone.out());
    assert_eq!(alone.json()["status"], "failed");
    assert!(findings(&alone).contains(&("object_missing".into(), json!(oid(X)))));
    assert_eq!(fs::read(e.dir.join("epoch.json")).unwrap(), e.control);
}

/// §FS-verify.2 item 5 §FS-replica.11 item 5: a control with a signature
/// that fails, one naming another scope, or none at all fails verify with
/// `epoch_control_invalid`, its only finding, and refuses every read: no
/// reader falls back to the chain alone.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_missing_or_invalid_control_fails_verify_and_refuses_reads() {
    let e = Epoch::new("epoch-invalid");
    let sig = e.dir.join("epoch.json.sig");
    let other = String::from_utf8(e.control.clone())
        .unwrap()
        .replace(&e.scope, &"f".repeat(32));
    let cases: [(&str, &dyn Fn()); 3] = [
        ("a bad signature", &|| {
            fs::write(&sig, "0".repeat(64)).unwrap()
        }),
        ("another scope", &|| {
            fs::write(e.dir.join("epoch.json"), &other).unwrap();
            fs::write(&sig, sha256(other.as_bytes())).unwrap();
        }),
        ("no control", &|| {
            fs::remove_file(e.dir.join("epoch.json")).unwrap()
        }),
    ];
    for (case, break_it) in cases {
        break_it();
        let v = e.histor(&["--json", "verify", "--scope", "demo"]);
        assert_eq!(v.code, 1, "{case}: {}", v.out());
        assert_eq!(v.json()["status"], "failed", "{case}");
        let only = vec![("epoch_control_invalid".to_string(), Value::Null)];
        assert_eq!(findings(&v), only, "{case}");
        let log = e.histor(&["--json", "log", "--scope", "demo"]);
        assert_eq!(log.code, 1, "{case}");
        assert_eq!(log.error()["code"], "epoch_control_invalid", "{case}");
    }
    // §FS-scope-file.3 item 6: a `[replica]` table with one key refuses.
    let file = e.env.scope_file("demo");
    let text = fs::read_to_string(&file).unwrap();
    let one: Vec<&str> = (text.lines())
        .filter(|l| !l.starts_with("control_verifier"))
        .collect();
    fs::write(&file, one.join("\n") + "\n").unwrap();
    let v = e.histor(&["--json", "verify", "--scope", "demo"]);
    assert_eq!((v.code, &v.error()["code"]), (2, &json!("usage")));
}
