//! The sender's open gate, R-07 (§FS-replica.9 item 2): every origin file
//! through the safe opener, owned by `origin_uid` with one link, and every
//! object through the bounded decoder, so a refused file ends its scope
//! before any byte of the unit is sent (§FS-replica.5 item 4).

use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::common::{append, append_record, head, object_path, record_path, sha256, WORK_A};
use crate::replica_sender::*;

/// One session in which home asks for everything: the scope must end
/// before its first record frame. Its result.
fn ends_before_a_record(o: &Origin) -> Value {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.expect(NEXT);
    p.expect(BYE);
    let (code, err) = p.finish();
    assert_eq!(code, 1, "{}", String::from_utf8_lossy(&err));
    o.logged().remove(0)
}

fn refused(r: &Value, code: &str, detail: Value) {
    assert_eq!(
        (&r["status"], &r["code"], &r["detail"]),
        (&json!("refused"), &json!(code), &detail)
    );
    assert_eq!(r["units"], json!(0));
}

/// An origin with one capture record whose body is `body`, and the body's
/// object file.
fn with_body(tag: &str, body: &[u8]) -> (Origin, std::path::PathBuf) {
    let o = Origin::new(tag);
    append(&o.vault, &[WORK_A], Some(body));
    let file = object_path(&o.vault, &format!("object:{}", sha256(body)));
    (o, file)
}

/// A FIFO object is refused at once, never read; a final symlink is
/// refused with `ELOOP`; a second link is refused.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_fifo_a_symlink_and_a_hardlink_are_refused() {
    let (o, file) = with_body("open-fifo", b"fifo body\n");
    fs::remove_file(&file).unwrap();
    assert!(Command::new("mkfifo")
        .arg(&file)
        .status()
        .unwrap()
        .success());
    let start = Instant::now();
    refused(
        &ends_before_a_record(&o),
        "origin_file_refused",
        json!({"case": "fifo"}),
    );
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "a FIFO is never waited on"
    );

    let (o, file) = with_body("open-symlink", b"symlink body\n");
    fs::rename(&file, file.with_extension("real")).unwrap();
    symlink(file.with_extension("real"), &file).unwrap();
    refused(
        &ends_before_a_record(&o),
        "origin_file_refused",
        json!({"case": "symlink"}),
    );

    let (o, file) = with_body("open-hardlink", b"hardlink body\n");
    fs::hard_link(&file, file.with_extension("other")).unwrap();
    refused(
        &ends_before_a_record(&o),
        "origin_file_refused",
        json!({"case": "hardlink"}),
    );
}

/// Files `origin_uid` does not own are refused, the first of them
/// `VAULT_FORMAT`, before anything is offered.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_file_another_uid_owns_is_refused() {
    let (o, _) = with_body("open-owner", b"owner body\n");
    let text = fs::read_to_string(&o.config).unwrap();
    let other = format!("origin_uid = {}", o.uid() + 1);
    fs::write(
        &o.config,
        text.replace(&format!("origin_uid = {}", o.uid()), &other),
    )
    .unwrap();
    let mut p = o.stdio(&[]);
    let hello = p.expect(HELLO);
    assert_eq!(
        (&hello["scopes"][0]["origin"], &hello["scopes"][0]["offer"]),
        (&Value::Null, &Value::Null)
    );
    p.send(STATE, &state(&o.scope, "noop", Value::Null));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    refused(
        &o.logged()[0],
        "origin_file_refused",
        json!({"case": "owner"}),
    );
}

/// A chain the sender cannot read, a `VAULT_FORMAT` it does not support, a
/// `HEAD` that names no record or a record that fails its checks, is
/// `origin_file_refused` with a null detail, never skipped and never `held`.
/// §FS-replica.9 item 2 §FS-replica.14 item 1
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_chain_it_cannot_read_is_refused_with_no_case() {
    let cases: [(&str, &[u8]); 3] = [
        ("VAULT_FORMAT", b"histor-vault-v99\n"),
        ("HEAD", b"not a record id\n"),
        ("record", b"{}\n"),
    ];
    for (case, bytes) in cases {
        let tag = format!("open-chain-{}", case.to_lowercase());
        let (o, _) = with_body(&tag, b"chain body\n");
        let file = match case {
            "record" => record_path(&o.vault, &head(&o.vault)),
            name => o.vault.join(name),
        };
        fs::remove_file(&file).unwrap();
        fs::write(&file, bytes).unwrap();
        let mut p = o.stdio(&[]);
        p.expect(HELLO);
        p.send(STATE, &state(&o.scope, "noop", Value::Null));
        p.expect(NEXT);
        p.expect(BYE);
        assert_eq!(p.finish().0, 1, "{case}");
        refused(&o.logged()[0], "origin_file_refused", Value::Null);
    }
}

/// An intermediate directory swapped for a symlink to files the owner owns
/// is read: the gate gives no path containment, and what is read still
/// hashes to its id. A non-owner file behind it is refused, in `origin`'s
/// unit tests, since a test cannot make one.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_swapped_intermediate_directory_is_read() {
    let o = Origin::new("open-swapped");
    let r1 = append(&o.vault, &[WORK_A], Some(b"swapped body\n"));
    let dir = record_path(&o.vault, &r1).parent().unwrap().to_path_buf();
    let moved = o.env.dir.join("moved");
    fs::rename(&dir, &moved).unwrap();
    symlink(&moved, &dir).unwrap();
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    let answers = p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    assert!(answers.iter().all(|a| matches!(a, Sent::Object(..))));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(o.logged()[0]["status"], "sent");
}

/// An object rewritten between the pre-pass and its stream does not hash
/// to its id: the unit is aborted and the scope ends `object_mismatch`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_object_rewritten_mid_read_is_object_mismatch() {
    let (o, file) = with_body("open-rewritten", b"the first body\n");
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    fs::write(
        &file,
        zstd::stream::encode_all(&b"the other body\n"[..], 3).unwrap(),
    )
    .unwrap();
    let id = format!("object:{}", sha256(b"the first body\n"));
    p.send(NEED, &json!({ "ids": [id] }));
    assert_eq!(p.expect(OBJECT)["id"], json!(id));
    loop {
        match p.next().expect("the sender ended inside the unit") {
            (DATA, _) => continue,
            (k, _) => break assert_eq!(k, ABORT),
        }
    }
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    refused(&o.logged()[0], "object_mismatch", Value::Null);
    assert!(
        !o.state
            .join("scopes")
            .join(&o.scope)
            .join("state.json")
            .exists(),
        "no receipt was stored"
    );
}

/// Crafted frames for the bounded decoder: a frame that decodes past
/// `max_object_bytes` is `unit_too_large` for the object, and bytes that
/// are no zstd frame, or a frame with bytes after it, are `object_mismatch`;
/// each before any record frame, and again on the next run.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn crafted_frames_end_the_scope_before_any_record() {
    let o = Origin::new("open-big");
    let big = pattern_object(&o.vault, (1 << 20) + 1, 0, None);
    append_record(
        &o.vault,
        "capture",
        &[WORK_A],
        None,
        Some(&big),
        &[],
        Value::Null,
    );
    for _ in 0..2 {
        let r = ends_before_a_record(&o);
        refused(&r, "unit_too_large", json!({"limit": "object"}));
    }
    let (o, file2) = with_body("open-garbage", b"garbage body\n");
    fs::write(&file2, b"not a zstd frame at all").unwrap();
    refused(&ends_before_a_record(&o), "object_mismatch", Value::Null);
    let mut trailing = zstd::stream::encode_all(&b"garbage body\n"[..], 3).unwrap();
    trailing.extend_from_slice(b"tail");
    fs::write(&file2, trailing).unwrap();
    refused(&ends_before_a_record(&o), "object_mismatch", Value::Null);
}

/// A record past `max_record_bytes` is refused for the record, before any
/// record frame, and again on the next run.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_oversized_record_is_refused_on_every_run() {
    let o = Origin::new("open-record");
    let work: Vec<String> = (0..64).map(|i| format!("histor:v1:{:032x}", i)).collect();
    let work: Vec<&str> = work.iter().map(String::as_str).collect();
    let genesis = head(&o.vault);
    let small = append(&o.vault, &[WORK_A], None);
    let big = append(&o.vault, &work, None);
    let cap = o
        .record_bytes(&small)
        .len()
        .max(o.record_bytes(&genesis).len())
        + 16;
    assert!(o.record_bytes(&big).len() > cap);
    let text = fs::read_to_string(&o.config).unwrap();
    let text = text.replace(
        "max_record_bytes = 65536",
        &format!("max_record_bytes = {cap}"),
    );
    fs::write(&o.config, text).unwrap();
    for _ in 0..2 {
        refused(
            &ends_before_a_record(&o),
            "unit_too_large",
            json!({"limit": "record"}),
        );
    }
}

/// §FS-replica.5 item 2: a needed object deleted with no erasure is
/// `bytes_missing`, before any record frame.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_missing_object_no_erasure_withholds_is_bytes_missing() {
    let (o, file) = with_body("open-missing", b"missing body\n");
    fs::remove_file(&file).unwrap();
    refused(&ends_before_a_record(&o), "bytes_missing", Value::Null);
}

/// `len` bytes of a fixed pattern, each XOR-ed with `xor`, read in pieces,
/// so a large object costs the test process no buffer of its size.
pub struct Pattern {
    at: usize,
    len: usize,
    xor: u8,
}

impl Read for Pattern {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min(self.len - self.at);
        for (i, b) in buf[..n].iter_mut().enumerate() {
            *b = ((self.at + i) % 251) as u8 ^ self.xor;
        }
        self.at += n;
        Ok(n)
    }
}

/// Writes the pattern's object to `vault`, one zstd frame, or over `file`
/// when given; its id.
pub fn pattern_object(vault: &Path, len: usize, xor: u8, file: Option<&Path>) -> String {
    let (mut h, mut r, mut buf) = (Sha256::new(), Pattern { at: 0, len, xor }, [0u8; 8192]);
    loop {
        match r.read(&mut buf).unwrap() {
            0 => break,
            n => h.update(&buf[..n]),
        }
    }
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let id = format!("object:{hex}");
    let path = file.map_or_else(|| object_path(vault, &id), Path::to_path_buf);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let out = fs::File::create(&path).unwrap();
    zstd::stream::copy_encode(Pattern { at: 0, len, xor }, out, 1).unwrap();
    id
}

/// §FS-replica.5 item 4: an object of exactly 1 MiB rewritten with other
/// bytes of its length after the pre-pass fills one data frame; that frame
/// is held back until its end is checked, so the unit is aborted with no
/// data frame sent, before home holds `size` bytes.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_last_data_frame_waits_for_the_check_of_the_end() {
    let o = Origin::new("open-last-frame");
    let id = pattern_object(&o.vault, 1 << 20, 0, None);
    append_record(
        &o.vault,
        "capture",
        &[WORK_A],
        None,
        Some(&id),
        &[],
        Value::Null,
    );
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    let file = object_path(&o.vault, &id);
    pattern_object(&o.vault, 1 << 20, 1, Some(&file));
    p.send(NEED, &json!({ "ids": [id] }));
    assert_eq!(p.expect(OBJECT)["size"], json!("1048576"));
    p.expect(ABORT);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 1);
    refused(&o.logged()[0], "object_mismatch", Value::Null);
}
