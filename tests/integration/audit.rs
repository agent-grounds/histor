//! What a home's audit relies on `histor verify` for (§FS-verify): the kind
//! rules, `erased_present`, a missing native verifier looked up before any
//! copy is staged, objects read in bounded memory, and `--scope` with
//! `--store` loading the scope file that pins the witness verifier.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::common::*;

fn codes(v: &Value) -> Vec<String> {
    v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap().to_string())
        .collect()
}

/// A hand append whose policy is exactly `policy`, as an older or a forged
/// writer may leave it.
fn append_with_policy(vault: &Path, kind: &str, policy: Option<&str>) -> String {
    let parent = head(vault);
    let p = read_record(vault, &parent);
    let seq: u64 = p["seq"].as_str().unwrap().parse().unwrap();
    let v = json!({
        "schema": "histor.record.v1", "scope": p["scope"], "seq": (seq + 1).to_string(),
        "parent": parent, "kind": kind, "work": [WORK_A], "policy": policy, "tree": null,
        "body": null, "objects": policy.into_iter().collect::<Vec<_>>(), "erasure": null,
    });
    let id = write_bytes(vault, &canonical(&v));
    set_head(vault, &id);
    id
}

/// §FS-verify.2 item 1 §DF-replica-policy-kinds: a capture without a policy
/// and a declare with one each fail `record_invalid`, naming the record.
#[test]
fn a_policy_against_its_kind_is_record_invalid() {
    for (kind, with_policy) in [("capture", false), ("declare", true)] {
        let env = Env::new(&format!("kinds-{kind}"));
        let vault = env.init("demo");
        let policy = with_policy.then(|| put_object(&vault, b"{\"synthetic\":true}\n"));
        let bad = append_with_policy(&vault, kind, policy.as_deref());
        assert_eq!(env.histor(&["reindex"]).code, 0);
        let r = env.histor(&["verify", "--json"]);
        assert_eq!(r.code, 1, "{kind}: {}", r.out());
        assert_eq!(r.error()["code"], "record_invalid", "{kind}");
        let doc = r.json();
        assert_eq!(codes(&doc), vec!["record_invalid"], "{kind}");
        assert_eq!(doc["findings"][0]["record"], bad.as_str(), "{kind}");
    }
}

/// §FS-verify.3 §FS-replica.10: a vault still holding the bytes of a target
/// its chain's completed erasure names, as a home does until the owner's
/// decision, reports the informational `erased_present`, and stays `ok`.
#[test]
fn erased_bytes_still_held_are_erased_present() {
    let env = Env::new("erased-present");
    let vault = env.init("demo");
    let bytes = b"TOKEN=SYNTHETIC-PRESENT\n";
    let target = format!("object:{}", sha256(bytes));
    append(&vault, &[WORK_A], Some(bytes));
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let e = env.histor(&["--json", "erase", &target, "--reason", "synthetic"]);
    assert_eq!(e.code, 0, "{}", String::from_utf8_lossy(&e.stderr));
    let complete = e.json()["record"].as_str().unwrap().to_string();

    let r = env.histor(&["verify", "--json"]);
    assert_eq!((r.code, codes(&r.json())), (0, vec!["erased".to_string()]));
    put_object(&vault, bytes);
    let r = env.histor(&["verify", "--json"]);
    let doc = r.json();
    assert_eq!((r.code, doc["status"].as_str()), (0, Some("ok")), "{doc}");
    assert_eq!(codes(&doc), vec!["erased", "erased_present"]);
    let f = &doc["findings"][1];
    assert_eq!(
        (&f["record"], &f["object"]),
        (&json!(complete), &json!(target))
    );
}

/// A capture holding `entries` of `(object, kind, name, bytes)`, its body
/// recording `digest` for every archive.
fn capture_of(vault: &Path, entries: &[(&str, &str, &str, usize)], digest: &str) -> String {
    let rows: Vec<Value> = entries
        .iter()
        .map(|(o, kind, name, n)| {
            json!({"bytes": n.to_string(), "kind": kind, "mode": "100644", "object": o,
                   "path": name})
        })
        .collect();
    let tree = json!({"schema": "histor.tree.v1", "entries": rows});
    let tree = put_object(vault, &canonical(&tree));
    let items: Vec<Value> = entries
        .iter()
        .filter(|(_, kind, _, _)| *kind == "archive")
        .map(|(o, ..)| json!({"kind": "archive", "target": o, "digest": digest}))
        .collect();
    let body = event(json!([]), json!({"items": items}));
    let body = put_object(vault, &canonical(&body));
    let objects: Vec<&str> = entries.iter().map(|(o, ..)| *o).collect();
    append_record(
        vault,
        "capture",
        &[WORK_A],
        Some(&tree),
        Some(&body),
        &objects,
        Value::Null,
    )
}

/// A `rhei` that records the size of the copy it was given and accepts it.
fn counting_rhei(dir: &Path, seen: &Path) -> PathBuf {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let p = bin.join("rhei");
    let script = format!("#!/bin/sh\nwc -c < \"$2\" > '{}'\n", seen.display());
    fs::write(&p, script).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// §FS-verify.2 item 3 §FS-verify.3: with no native verifier installed,
/// each held archive is `external_dependency_unchecked` and no copy is
/// staged: the staging parent is never even created. With one installed,
/// it reads the copy and adds no finding.
#[test]
fn a_missing_verifier_is_unchecked_and_stages_nothing() {
    let env = Env::new("no-rhei");
    let vault = env.init("demo");
    let tar = b"synthetic archive bytes\n";
    let a = put_object(&vault, tar);
    let rec = capture_of(&vault, &[(&a, "archive", "run-1.tar", tar.len())], "c");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let stage = env.dir.join("stage");
    let empty = env.dir.join("empty-bin");
    fs::create_dir_all(&empty).unwrap();
    let verify = |path: &str| {
        let env_vars = [("PATH", path), ("TMPDIR", stage.to_str().unwrap())];
        env.histor_with(&["verify", "--json"], &env_vars)
    };

    let r = verify(empty.to_str().unwrap());
    let doc = r.json();
    assert_eq!((r.code, doc["status"].as_str()), (0, Some("ok")), "{doc}");
    assert_eq!(codes(&doc), vec!["external_dependency_unchecked"]);
    let f = &doc["findings"][0];
    assert_eq!((&f["record"], &f["object"]), (&json!(rec), &json!(a)));
    assert!(!stage.exists(), "nothing was staged");

    let seen = env.dir.join("seen");
    let bin = counting_rhei(&env.dir, &seen);
    let r = verify(&format!("{}:/usr/bin:/bin", bin.display()));
    assert_eq!((r.code, codes(&r.json())), (0, Vec::<String>::new()));
    assert_eq!(
        fs::read_to_string(&seen).unwrap().trim(),
        tar.len().to_string()
    );
    assert_eq!(
        fs::read_dir(&stage).unwrap().count(),
        0,
        "the copy is removed"
    );
}

/// Stores `head` and then `len` bytes of a repeating pattern as one zstd
/// frame, streamed in chunks: this process never holds them, since a sibling
/// test's child inherits its resident set at fork. Returns the object id.
fn put_streamed(vault: &Path, head: &[u8], len: usize) -> String {
    let tmp = vault.join("tmp/streamed");
    let mut enc = zstd::stream::write::Encoder::new(fs::File::create(&tmp).unwrap(), 3).unwrap();
    let mut hasher = Sha256::new();
    let mut put = |b: &[u8]| {
        hasher.update(b);
        enc.write_all(b).unwrap();
    };
    put(head);
    let chunk: Vec<u8> = (0..1 << 20).map(|i| (i % 251) as u8).collect();
    let mut left = len;
    while left > 0 {
        let n = left.min(chunk.len());
        put(&chunk[..n]);
        left -= n;
    }
    enc.finish().unwrap();
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let id = format!("object:{digest}");
    let p = object_path(vault, &id);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::rename(&tmp, &p).unwrap();
    id
}

/// §FS-verify.2 item 3 §FS-append.1 step 4: verify copies a held archive
/// into its staged copy through one buffer and reads a bundle's header
/// without its pack, so a vault holding objects larger than verify's whole
/// data segment verifies, and the verifier still reads every byte.
#[test]
fn objects_larger_than_verifys_memory_verify() {
    const BIG: usize = 48 << 20;
    const LIMIT_KIB: usize = 32 << 10;
    let env = Env::new("bounded");
    let vault = env.init("demo");
    let header = format!(
        "# v2 git bundle\n-{} base\n{} refs/heads/main\n\n",
        "b".repeat(40),
        "a".repeat(40)
    );
    let a = put_streamed(&vault, b"", BIG);
    let b = put_streamed(&vault, header.as_bytes(), BIG);
    let entries = [
        (a.as_str(), "archive", "run-1.tar", BIG),
        (b.as_str(), "bundle", "work.bundle", header.len() + BIG),
    ];
    capture_of(&vault, &entries, &"c".repeat(64));
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let seen = env.dir.join("seen");
    let bin = counting_rhei(&env.dir, &seen);

    // The data limit is set in the shell that then becomes histor.
    let inner = env.command(&["verify", "--json"]);
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(format!("ulimit -d {LIMIT_KIB} && exec \"$0\" \"$@\""))
        .arg(inner.get_program())
        .args(inner.get_args())
        .current_dir(&env.dir);
    for (k, v) in inner.get_envs() {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    cmd.env("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    let out = cmd.output().unwrap();
    let doc: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    assert_eq!(out.status.code(), Some(0), "{doc}");
    // The bundle's header was read: its base is named, unchecked.
    assert_eq!(codes(&doc), vec!["external_dependency_unchecked"], "{doc}");
    assert_eq!(doc["findings"][0]["object"], b.as_str());
    assert_eq!(fs::read_to_string(&seen).unwrap().trim(), BIG.to_string());
}

/// §FS-verify.4 §FS-witness.4 §FS-cli.3: the audit's invocation, `--scope`
/// with `--store` on a copy of the vault elsewhere, loads the scope file
/// from its own config home, so the pinned verifier authenticates the
/// checkpoint and `--require-witness` passes; `--store` alone loads no
/// verifier and cannot pass.
#[test]
fn the_audit_passes_only_with_its_scope_file() {
    let env = Env::new("audit");
    let vault = env.init("demo");
    append(&vault, &[WORK_A], Some(b"held"));
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let snapshot = env.dir.join("snapshot/tree/demo");
    fs::create_dir_all(snapshot.parent().unwrap()).unwrap();
    let cp = Command::new("cp")
        .arg("-a")
        .arg(&vault)
        .arg(&snapshot)
        .status()
        .unwrap();
    assert!(cp.success());

    let verifier = env.dir.join("verify-witness");
    fs::write(&verifier, "#!/bin/sh\ntest -s \"$1\"\n").unwrap();
    fs::set_permissions(&verifier, fs::Permissions::from_mode(0o755)).unwrap();
    let pin = sha256(&fs::read(&verifier).unwrap());
    let text = fs::read_to_string(env.scope_file("demo")).unwrap().replace(
        "[witness]\n",
        &format!(
            "[witness]\nverifier = \"{}@sha256:{pin}\"\n",
            verifier.display()
        ),
    );
    let config = env.dir.join("audit-config");
    let scopes = config.join("histor/scopes");
    fs::create_dir_all(&scopes).unwrap();
    fs::write(scopes.join("demo.toml"), text).unwrap();

    let h = head(&vault);
    let r = read_record(&vault, &h);
    let line = json!({"schema": "histor.witness.v1", "scope": r["scope"], "seq": r["seq"],
                      "head": h, "previous": r["parent"]});
    let witness = env.dir.join("witness.jsonl");
    fs::write(&witness, canonical(&line)).unwrap();

    let (store, file) = (snapshot.to_str().unwrap(), witness.to_str().unwrap());
    let audit = |scope: &[&str]| {
        let mut args = scope.to_vec();
        args.extend(["--store", store, "verify", "--witness-file", file]);
        args.extend(["--require-witness", "--json"]);
        env.histor_with(&args, &[("XDG_CONFIG_HOME", config.to_str().unwrap())])
    };
    let r = audit(&["--scope", "demo"]);
    let doc = r.json();
    assert_eq!((r.code, doc["status"].as_str()), (0, Some("ok")), "{doc}");
    assert_eq!(doc["witness"]["state"], "equal");
    assert_eq!(doc["witness"]["authenticated"], true);

    let r = audit(&[]);
    assert_eq!(r.code, 1, "{}", r.out());
    assert_eq!(r.error()["code"], "witness_failed");
    let w = &r.json()["witness"];
    assert_eq!(
        (&w["state"], &w["authenticated"]),
        (&json!("equal"), &json!(false))
    );
}
