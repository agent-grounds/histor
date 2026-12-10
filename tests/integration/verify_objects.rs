//! What verify does with the objects it reads on (§FS-verify.2 item 3),
//! which at a home a sender chose: objects read in bounded memory, a bundle
//! header that never ends included, and an object too large to hold
//! refusing verify rather than passing it. The native verifier's part is in
//! `verify_native.rs`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Output;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::common::*;
use crate::verify_native::counting_rhei;

/// Larger than verify's whole data segment under [`LIMIT_KIB`].
const BIG: usize = 48 << 20;
const LIMIT_KIB: usize = 32 << 10;

pub fn codes(v: &Value) -> Vec<String> {
    v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap().to_string())
        .collect()
}

/// A capture holding `entries` of `(object, kind, name, bytes)`, its body
/// recording `digest` for every archive.
pub fn capture_of(vault: &Path, entries: &[(&str, &str, &str, usize)], digest: &str) -> String {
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

/// `len` bytes of `chunk` repeated, after `head`, stored as one zstd frame,
/// streamed at the level whose window is smallest, so this process never
/// holds them. Returns the object id.
fn put_streamed(vault: &Path, head: &[u8], len: usize, chunk: &[u8]) -> String {
    let tmp = vault.join("tmp/streamed");
    let mut enc = zstd::stream::write::Encoder::new(fs::File::create(&tmp).unwrap(), 1).unwrap();
    let mut hasher = Sha256::new();
    let mut put = |b: &[u8]| {
        hasher.update(b);
        enc.write_all(b).unwrap();
    };
    put(head);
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

/// A repeating pattern holding newlines, but never two in a row.
fn pattern() -> Vec<u8> {
    (0..251 * 256).map(|i| (i % 251) as u8).collect()
}

/// `histor verify --json` under a data limit set in the shell that then
/// becomes histor, with `path` as its `PATH`.
fn verify_limited(env: &Env, path: &str) -> Output {
    let mut cmd = data_limited(&env.command(&["verify", "--json"]), LIMIT_KIB);
    cmd.env("PATH", path);
    cmd.output().unwrap()
}

fn report(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

/// §FS-verify.2 item 3 §FS-append.1 step 4: verify copies a held archive
/// into its staged copy through one buffer and reads a bundle's header
/// without its pack, so a vault holding objects larger than verify's whole
/// data segment verifies, and the verifier still reads every byte.
#[test]
fn objects_larger_than_verifys_memory_verify() {
    let env = Env::new("bounded");
    let vault = env.init("demo");
    let header = format!(
        "# v2 git bundle\n-{} base\n{} refs/heads/main\n\n",
        "b".repeat(40),
        "a".repeat(40)
    );
    let a = put_streamed(&vault, b"", BIG, &pattern());
    let b = put_streamed(&vault, header.as_bytes(), BIG, &pattern());
    let entries = [
        (a.as_str(), "archive", "run-1.tar", BIG),
        (b.as_str(), "bundle", "work.bundle", header.len() + BIG),
    ];
    capture_of(&vault, &entries, &"c".repeat(64));
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let seen = env.dir.join("seen");
    let bin = counting_rhei(&env.dir, &seen);
    let out = verify_limited(&env, &format!("{}:/usr/bin:/bin", bin.display()));
    let doc = report(&out);
    assert_eq!(out.status.code(), Some(0), "{doc}");
    // The bundle's header was read: its base is named, unchecked.
    assert_eq!(codes(&doc), vec!["external_dependency_unchecked"], "{doc}");
    assert_eq!(doc["findings"][0]["object"], b.as_str());
    assert!(doc["findings"][0]["detail"]
        .as_str()
        .unwrap()
        .contains("no --code-base"));
    assert_eq!(fs::read_to_string(&seen).unwrap().trim(), BIG.to_string());
}

/// §FS-verify.2 item 3 §FS-append.1 step 4: an object that opens like a
/// bundle but never ends its header, in one line or in lines that never
/// stop, is read only up to the header's bound, so verify finishes within
/// its memory; such a bundle entry, like one whose bytes are no bundle at
/// all, is `record_invalid` and fails verify, since restore refuses it.
#[test]
fn a_bundle_header_that_never_ends_is_invalid_in_bounded_memory() {
    let env = Env::new("endless");
    let vault = env.init("demo");
    let sig = b"# v2 git bundle\n";
    let line = put_streamed(&vault, sig, BIG, &[b'x'; 4096]);
    let lines = put_streamed(&vault, sig, BIG, &pattern());
    let plain = put_object(&vault, b"no bundle at all\n\nPACK");
    let n = sig.len() + BIG;
    let entries = [
        (line.as_str(), "bundle", "line.bundle", n),
        (lines.as_str(), "bundle", "lines.bundle", n),
        (plain.as_str(), "bundle", "plain.bundle", 22),
    ];
    let rec = capture_of(&vault, &entries, "c");
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let out = verify_limited(&env, "/usr/bin:/bin");
    let doc = report(&out);
    assert_eq!(out.status.code(), Some(1), "{doc}");
    assert_eq!(doc["status"], "failed", "{doc}");
    let mut got: Vec<(String, String)> = doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            assert_eq!(f["record"], rec.as_str());
            assert!(f["detail"]
                .as_str()
                .unwrap()
                .contains("no git bundle header"));
            (
                f["code"].as_str().unwrap().into(),
                f["object"].as_str().unwrap().into(),
            )
        })
        .collect();
    got.sort();
    let mut want: Vec<(String, String)> = [line, lines, plain]
        .into_iter()
        .map(|o| ("record_invalid".to_string(), o))
        .collect();
    want.sort();
    assert_eq!(got, want, "{doc}");
    let to = env.dir.join("restored");
    let args = ["--offline", "restore", "--scope", "demo", &rec, "--to"];
    let r = env.histor(&[&args[..], &[to.to_str().unwrap()]].concat());
    let err = r.error();
    assert_eq!((r.code, &err["code"]), (1, &json!("io_failed")), "{err}");
    assert!(err["detail"]
        .as_str()
        .unwrap()
        .ends_with("is not a git bundle"));
}

/// §FS-verify.2 item 3 §FS-verify.4: a tree or a body, which verify holds
/// to parse, that is too large for its memory refuses verify `io_failed`,
/// naming the object, rather than leave the checks that read it unrun and
/// answer `ok`.
#[test]
fn an_object_too_large_to_hold_refuses_verify() {
    for what in ["tree", "body"] {
        let env = Env::new(&format!("unheld-{what}"));
        let vault = env.init("demo");
        let big = put_streamed(&vault, b"", BIG, &pattern());
        let (tree, body) = match what {
            "tree" => (Some(big.as_str()), None),
            _ => (None, Some(big.as_str())),
        };
        append_record(&vault, "capture", &[WORK_A], tree, body, &[], Value::Null);
        assert_eq!(env.histor(&["reindex"]).code, 0);
        let out = verify_limited(&env, "/usr/bin:/bin");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{what}: {stdout}");
        assert!(out.stdout.is_empty(), "{what}: no report");
        let err: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(err["code"], "io_failed", "{what}: {err}");
        assert!(
            err["detail"].as_str().unwrap().starts_with(&big),
            "{what}: {err}"
        );
    }
}

/// §FS-objects.2 item 4 §FS-verify.2 item 1 §FS-restore.2 item 4: a tree
/// entry whose kind contradicts its mode, as a hand-made tree or one a
/// sender wrote can hold, makes its tree invalid: verify fails it
/// `record_invalid`, whole and by the record's selector, and restore, which
/// places an entry by its kind, never panics on it.
#[test]
fn an_entry_whose_kind_contradicts_its_mode_is_invalid() {
    let env = Env::new("kind-mode");
    let vault = env.init("demo");
    let o = put_object(&vault, b"synthetic bytes\n");
    let cases = [
        ("bundle", "040000", None),
        ("prompt", "040000", None),
        ("directory", "120000", Some(o.as_str())),
        ("symlink", "100644", Some(o.as_str())),
        ("file", "120000", Some(o.as_str())),
    ];
    let mut records = Vec::new();
    for (kind, mode, object) in cases {
        let bytes = if object.is_some() { "16" } else { "0" };
        let entry = json!({"bytes": bytes, "kind": kind, "mode": mode, "object": object,
                           "path": format!("t/k/{kind}")});
        let tree = json!({"schema": "histor.tree.v1", "entries": [entry]});
        let tree = put_object(&vault, &canonical(&tree));
        let extra: Vec<&str> = object.into_iter().collect();
        let rec = append_record(
            &vault,
            "capture",
            &[WORK_A],
            Some(&tree),
            None,
            &extra,
            Value::Null,
        );
        records.push((kind, rec));
    }
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let r = env.histor(&["--json", "verify"]);
    assert_eq!(r.code, 1, "{}", r.out());
    let doc = r.json();
    let invalid: Vec<&str> = doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["code"] == "record_invalid")
        .map(|f| f["record"].as_str().unwrap())
        .collect();
    for (kind, rec) in &records {
        assert!(invalid.contains(&rec.as_str()), "{kind}: {doc}");
        let one = env.histor(&["--json", "verify", rec]);
        assert_eq!(one.code, 1, "{kind}: {}", one.out());
        assert!(codes(&one.json()).contains(&"record_invalid".to_string()));
        let to = env.dir.join(format!("restored-{kind}"));
        let r = env.histor(&["restore", rec, "--to", to.to_str().unwrap()]);
        let err = String::from_utf8_lossy(&r.stderr);
        assert!(r.code != 101 && !err.contains("panicked"), "{kind}: {err}");
    }
}

/// §FS-canonical-json.5 §FS-verify.2 item 3: a record's body is JSON histor
/// reads as its own, so a body whose bytes are not canonical JSON, or not
/// JSON at all, is `record_noncanonical`, naming the record and the body,
/// whole and by the record's selector, never `ok`.
#[test]
fn a_body_that_is_not_canonical_json_is_noncanonical() {
    let env = Env::new("body-noncanonical");
    let vault = env.init("demo");
    let mut records = Vec::new();
    for raw in [
        &b"{ \"schema\" : \"histor.event.v1\" }\n"[..],
        b"not json\n",
    ] {
        let body = put_object(&vault, raw);
        let rec = append_record(
            &vault,
            "capture",
            &[WORK_A],
            None,
            Some(&body),
            &[],
            Value::Null,
        );
        records.push((rec, body));
    }
    assert_eq!(env.histor(&["reindex"]).code, 0);
    let r = env.histor(&["--json", "verify"]);
    assert_eq!(r.code, 1, "{}", r.out());
    let doc = r.json();
    let found: Vec<(String, String)> = doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["code"] == "record_noncanonical")
        .map(|f| {
            (
                f["record"].as_str().unwrap().into(),
                f["object"].as_str().unwrap().into(),
            )
        })
        .collect();
    let mut want = records.clone();
    want.sort();
    assert_eq!(found, want, "{doc}");
    for (rec, _) in &records {
        let one = env.histor(&["--json", "verify", rec]);
        assert_eq!(one.code, 1, "{}", one.out());
        let v = one.json();
        let rows = v["findings"].as_array().unwrap();
        let named = |f: &&Value| f["code"] == "record_noncanonical" && f["record"] == rec.as_str();
        assert!(rows.iter().any(|f| named(&f)), "{v}");
    }
}
