//! The sender's answers to home's repair pages (§FS-replica.8 item 2,
//! §FS-replica.9 item 5): an id of the receipted range is served and hashes
//! to its id; one an erasure past the receipt withholds, an intent alone
//! included, is `gone`, also when the intent lands between two pages; one
//! named only past the receipt is a violation; a scope the sender refuses
//! answers `gone`; an object it cannot read is `gone` and ends the scope
//! with its fault, and one whose read fails after its header ends the
//! session; and a scope's pages name at most 4096 ids.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::common::{append, append_record, object_path, read_record, sha256, WORK_A};
use crate::replica_hostile::forbidden;
use crate::replica_peer::{exits_within, json as frame};
use crate::replica_sender::*;

/// An origin whose captures of `bodies` were all sent and receipted. Their
/// ids and the bodies' object ids.
pub fn receipted(tag: &str, bodies: &[&[u8]]) -> (Origin, Vec<String>, Vec<String>) {
    let o = Origin::new(tag);
    let records: Vec<String> = bodies
        .iter()
        .map(|b| append(&o.vault, &[WORK_A], Some(b)))
        .collect();
    let objects = bodies
        .iter()
        .map(|b| format!("object:{}", sha256(b)))
        .collect();
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    let mut have = BTreeSet::new();
    for (i, r) in records.iter().enumerate() {
        p.unit(&o, &[(i as u64 + 1, r)], &mut have);
    }
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    (o, records, objects)
}

/// A session whose state frame opens the scope with repair pages.
fn repairing(o: &Origin, verdict: &str, head: Value) -> Peer {
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    let mut v = state(&o.scope, verdict, head);
    v["repair"] = json!(true);
    p.send(STATE, &v);
    p
}

/// Ends the repair pages and the session; the scope's result.
pub fn closed(o: &Origin, mut p: Peer, exit: i32) -> Value {
    p.send(NEED, &json!({"ids": []}));
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, exit);
    o.logged().remove(0)
}

/// An id of the receipted range is served, its plaintext hashing to its id;
/// after an intent alone erases another, past the receipt, that one is
/// `gone` in the next page, and never sent.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_receipted_id_is_served_and_one_a_new_intent_erases_is_gone() {
    let (o, records, objects) = receipted("repair-serve", &[b"repair one\n", b"repair two\n"]);
    let mut p = repairing(&o, "noop", head_of(2, &records[1]));
    p.send(NEED, &json!({ "ids": [objects[0]] }));
    assert!(matches!(p.answer(), Sent::Object(id, _) if id == objects[0]));
    let header = json!({"targets": [objects[1]], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header);
    p.send(NEED, &json!({ "ids": [objects[1]] }));
    assert_eq!(p.answer(), Sent::Gone(objects[1].clone()));
    let r = closed(&o, p, 0);
    assert_eq!((&r["status"], &r["code"]), (&json!("noop"), &Value::Null));
}

/// An intent alone past the receipt withholds its target from repair before
/// the session starts: `gone`, and the intent then goes home as a unit.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_intent_past_the_receipt_withholds_its_target_from_repair() {
    let (o, records, objects) = receipted("repair-intent", &[b"TOKEN=SYNTHETIC-REPAIR\n"]);
    let header = json!({"targets": [objects[0]], "reason_code": "owner_request",
                        "authority_ref": null, "intent": null});
    let i2 = append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header);
    let mut p = repairing(&o, "send", head_of(1, &records[0]));
    p.send(NEED, &json!({ "ids": [objects[0]] }));
    assert_eq!(p.answer(), Sent::Gone(objects[0].clone()));
    p.send(NEED, &json!({"ids": []}));
    p.unit(&o, &[(2, &i2)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(o.logged()[0]["status"], "sent");
}

/// An id that only a record past the receipt names is held bytes: asking
/// for it in a repair page ends the session.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_repair_of_an_id_named_past_the_receipt_is_a_violation() {
    let (o, records, _) = receipted("repair-past", &[b"repair kept\n"]);
    let later = b"TOKEN=SYNTHETIC-HELD\n";
    append(&o.vault, &[WORK_A], Some(later));
    let mut p = repairing(&o, "send", head_of(1, &records[0]));
    p.send(
        NEED,
        &json!({ "ids": [format!("object:{}", sha256(later))] }),
    );
    forbidden(&o, p, "TOKEN=SYNTHETIC-HELD");
}

/// A scope the sender judged regressed serves no byte: an id of its
/// receipted range is answered `gone`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_refused_scope_answers_repair_ids_gone() {
    let (o, _, objects) = receipted("repair-refused", &[b"repair regressed\n"]);
    let mut p = repairing(&o, "send", Value::Null);
    p.send(NEED, &json!({ "ids": [objects[0]] }));
    assert_eq!(p.answer(), Sent::Gone(objects[0].clone()));
    let r = closed(&o, p, 1);
    assert_eq!(r["code"], "replica_home_regressed");
}

/// A receipted object hardlinked elsewhere, or deleted with no erasure, is
/// answered `gone` and ends the scope with its fault: reported, never
/// skipped.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_unreadable_repair_object_is_gone_and_ends_the_scope() {
    for (tag, case) in [
        ("link", json!({"case": "hardlink"})),
        ("missing", Value::Null),
    ] {
        let (o, records, objects) = receipted(&format!("repair-{tag}"), &[b"repair me\n"]);
        let file = object_path(&o.vault, &objects[0]);
        match tag {
            "link" => fs::hard_link(&file, o.env.dir.join("second-link")).unwrap(),
            _ => fs::remove_file(&file).unwrap(),
        }
        let mut p = repairing(&o, "noop", head_of(1, &records[0]));
        p.send(NEED, &json!({ "ids": [objects[0]] }));
        assert_eq!(p.answer(), Sent::Gone(objects[0].clone()));
        let r = closed(&o, p, 1);
        let code = if tag == "link" {
            "origin_file_refused"
        } else {
            "bytes_missing"
        };
        assert_eq!(
            (&r["status"], &r["code"], &r["detail"]),
            (&json!("refused"), &json!(code), &case),
            "{tag}"
        );
    }
}

/// A scope's repair pages name at most the repair list's 4096 ids: a home
/// that pages on past them, even for a refused scope that answers each
/// `gone`, here one judged diverged, ends the session with a fault.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn more_repair_ids_than_a_list_holds_is_a_violation() {
    let (o, _, _) = receipted("repair-endless", &[b"repair cap\n"]);
    let fork = head_of(1, &format!("record:{}", "e".repeat(64)));
    let mut ids: Vec<String> = (0..4097u32)
        .map(|i| format!("object:{}", sha256(&i.to_be_bytes())))
        .collect();
    ids.sort();
    let last = ids.pop().unwrap();
    let mut p = repairing(&o, "send", fork);
    p.send(NEED, &json!({ "ids": ids }));
    for id in &ids {
        assert_eq!(p.answer(), Sent::Gone(id.clone()));
    }
    p.send(NEED, &json!({ "ids": [last] }));
    forbidden(&o, p, "no marker");
}

/// Incompressible bytes of a seed, read in pieces, so a large object costs
/// the test process no buffer of its size.
struct Noise {
    x: u64,
    left: usize,
}

impl Read for Noise {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.left);
        for b in &mut buf[..n] {
            self.x ^= self.x << 13;
            self.x ^= self.x >> 7;
            self.x ^= self.x << 17;
            *b = (self.x >> 32) as u8;
        }
        self.left -= n;
        Ok(n)
    }
}

/// The next frame of `out`, a data frame's payload read and dropped: its
/// type, a control payload and the payload's length.
fn next_frame(out: &mut impl Read) -> Option<(u8, Vec<u8>, u64)> {
    let mut h = [0u8; 5];
    out.read_exact(&mut h).ok()?;
    let len = u64::from(u32::from_be_bytes(h[..4].try_into().unwrap()));
    let mut payload = Vec::new();
    let mut piece = out.take(len);
    match h[4] {
        DATA => io::copy(&mut piece, &mut io::sink()).ok()?,
        _ => piece.read_to_end(&mut payload).ok()? as u64,
    };
    Some((h[4], payload, len))
}

/// One session in which home asks to repair a receipted 3 MiB object whose
/// last bytes change in place once its header is out, and, with `erase`,
/// an intent then erases it; home has written every frame ahead, its empty
/// repair page and the other scope's state among them, and holds the
/// sender's output, so the sender has read no byte past the first data
/// frame and its buffer when the file changes. The error's code, and each
/// scope's `(status, code)`.
fn torn(tag: &str, erase: bool) -> (Value, Vec<(Value, Value)>) {
    let o = Origin::new(tag);
    let size = 3usize << 20;
    let mut h = Sha256::new();
    io::copy(&mut Noise { x: 7, left: size }, &mut h).unwrap();
    let x = format!("object:{}", hex(&h.finalize()));
    let file = object_path(&o.vault, &x);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let out = fs::File::create(&file).unwrap();
    zstd::stream::copy_encode(Noise { x: 7, left: size }, out, 1).unwrap();
    let r1 = append_record(
        &o.vault,
        "capture",
        &[WORK_A],
        None,
        Some(&x),
        &[],
        Value::Null,
    );
    let large = |o: &Origin| {
        let text = fs::read_to_string(&o.config).unwrap();
        let text = text.replace("max_object_bytes = 1048576", "max_object_bytes = 4194304");
        fs::write(&o.config, text).unwrap();
    };
    let big = |mut v: Value| {
        v["max_object_bytes"] = json!("4194304");
        v
    };
    large(&o);
    // Home holds both objects already: the unit commits with no data.
    let mut have: BTreeSet<String> = read_record(&o.vault, &r1)["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &big(state(&o.scope, "send", Value::Null)));
    p.unit(&o, &[(1, &r1)], &mut have);
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);

    let second = o.env.init("second");
    append(&second, &[WORK_A], Some(b"second scope\n"));
    let id2 = read_record(&second, &crate::common::head(&second))["scope"].clone();
    let id2 = id2.as_str().unwrap();
    o.configure(
        &[("work", &o.scope, &o.vault), ("second", id2, &second)],
        "",
    );
    large(&o);
    let mut cmd = o.command(&["--stdio"]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let (kind, hello, _) = next_frame(&mut output).unwrap();
    assert_eq!(kind, HELLO);
    let hello: Value = serde_json::from_slice(&hello).unwrap();
    assert_eq!(hello["scopes"][0]["scope"], json!(o.scope));
    let mut repair = big(state(&o.scope, "noop", head_of(1, &r1)));
    repair["repair"] = json!(true);
    for f in [
        frame(STATE, &repair),
        frame(STATE, &big(state(id2, "send", Value::Null))),
        frame(NEED, &json!({ "ids": [x] })),
        frame(NEED, &json!({"ids": []})),
    ] {
        input.write_all(&f).unwrap();
    }
    let (kind, header, _) = next_frame(&mut output).unwrap();
    assert_eq!(kind, OBJECT);
    let header: Value = serde_json::from_slice(&header).unwrap();
    assert_eq!(header["size"], json!(size.to_string()));
    // The file's last bytes change in place: same inode, same length.
    let mut f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&file)
        .unwrap();
    let end = f.seek(SeekFrom::End(0)).unwrap() - 4096;
    let mut tail = vec![0u8; 4096];
    f.read_exact_at(&mut tail, end).unwrap();
    tail.iter_mut().for_each(|b| *b ^= 0xff);
    f.write_all_at(&tail, end).unwrap();
    drop(f);
    if erase {
        let header = json!({"targets": [x], "reason_code": "owner_request",
                            "authority_ref": null, "intent": null});
        append_record(&o.vault, "erase-intent", &[WORK_A], None, None, &[], header);
    }
    let mut sent = 0;
    while let Some((kind, _, len)) = next_frame(&mut output) {
        assert_eq!(kind, DATA, "only data frames follow the header");
        sent += len;
    }
    assert!(sent < size as u64, "{sent}");
    assert_eq!(exits_within(&mut child, Duration::from_secs(60)), Some(1));
    let mut err = Vec::new();
    child.stderr.take().unwrap().read_to_end(&mut err).unwrap();
    let e: Value = serde_json::from_slice(&err).unwrap();
    drop(input);
    let logged = o.logged().into_iter();
    let results = logged.map(|r| (r["status"].clone(), r["code"].clone()));
    (e["code"].clone(), results.collect())
}

/// A repair object whose bytes change after its header has no frame that
/// withdraws it: the session ends there, with no `next` and no `bye`, the
/// scope with `object_mismatch`, or `transport_failed` when a new erasure
/// explains the failure, and the scope not yet reached with
/// `transport_failed`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_repair_read_that_fails_after_its_header_ends_the_session() {
    let failed = (json!("failed"), json!("transport_failed"));
    let (code, results) = torn("repair-torn", false);
    assert_eq!(code, "object_mismatch");
    let mismatch = (json!("refused"), json!("object_mismatch"));
    assert_eq!(results, [mismatch, failed.clone()]);
    let (code, results) = torn("repair-torn-erased", true);
    assert_eq!(code, "transport_failed");
    assert_eq!(results, [failed.clone(), failed]);
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
