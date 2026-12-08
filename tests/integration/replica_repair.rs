//! What a repair page refuses, with the repair list and the verify that
//! repair tests share: ids no record names are never asked, a verdict
//! other than `send` or `noop` opens no page, a replacement that does not
//! hash, a `gone`, one over its cap or one the page does not list replaces
//! nothing, and a batch refused after a replacement still writes its line.
//! Only a `failpoints` build reads the self-owned enrollment a test can
//! write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common::canonical;
use crate::replica_chain::{enroll, objects, oid, scope, Chain, Objects, LIMITS, POLICY};
use crate::replica_peer::{offered, read_only, Home, REFUSED};
use crate::replica_wire::{
    buffers, bye, ledger, object_file, receipt, refused, vault, Peer, GONE, NEED, OBJECT,
};

const KINDS: [&str; 2] = ["capture", "erase-intent"];

/// The codes of `histor verify`'s findings over a vault's chain and objects.
pub fn findings(h: &Home, v: &Path) -> Vec<String> {
    found(h, v, "code")
}

/// The field `key` of each of `histor verify`'s findings over a vault, or
/// an empty string where the finding has none.
pub fn found(h: &Home, v: &Path, key: &str) -> Vec<String> {
    let r = h
        .env
        .histor(&["--json", "verify", "--store", v.to_str().unwrap()]);
    let found = r.json()["findings"].as_array().cloned().unwrap_or_default();
    found
        .iter()
        .map(|f| f[key].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The `repaired` lines of `h`'s ledger.
pub fn repaired(h: &Home) -> Vec<Value> {
    let lines = ledger(h).into_iter();
    lines.filter(|l| l["event"] == "repaired").collect()
}

/// Writes epoch 1's repair list of `scope` naming `ids`.
pub fn repair_list(h: &Home, scope: &str, mut ids: Vec<String>) {
    ids.sort();
    let v = json!({"schema": "histor.replica.repair.v1", "scope": scope, "epoch": "1", "ids": ids});
    read_only(
        &h.control.join("repair").join(format!("{scope}.e1")),
        &canonical(&v),
    );
}

/// Admits one unit of `records` in a session of its own.
pub fn admit(h: &Home, c: &Chain, records: &[&[u8]], have: &Objects) {
    let mut p = Peer::start(&mut h.command(&[]));
    p.hello(vec![offered(&c.scope, c.offer(), &KINDS)]);
    receipt(&p.unit(records, have));
    p.next();
    bye(p);
}

/// Opens a session offering `offer` and returns `a`'s state frame.
fn open(h: &Home, a: &str, offer: Option<(u64, &str)>) -> (Peer, Value) {
    let mut p = Peer::start(&mut h.command(&[]));
    let mut s = p.hello(vec![offered(a, offer, &KINDS)]);
    (p, s.remove(0))
}

/// Overwrites the object file of `id` in `v` with bytes that are not it.
pub fn corrupt(v: &Path, id: &str) {
    let f = object_file(v, id);
    fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).unwrap();
    fs::write(&f, b"not zstd").unwrap();
}

/// §FS-replica.8 items 1-2: the pages ask only for listed ids a record at
/// or below home's head names: a list of none of them opens no page, and a
/// verdict of `behind` or `diverged` opens none whatever the list says.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_repair_page_asks_only_what_a_record_names() {
    let h = Home::new("rx-repair-named");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let (x, y): (&[u8], &[u8]) = (b"x bytes", b"y bytes");
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x)]);
    admit(&h, &c, &[&r1], &objects(&[x, POLICY]));
    let one = c.offer().map(|(s, r)| (s, r.to_string())).unwrap();
    let r2 = c.capture(&[&oid(y)]);
    admit(&h, &c, &[&r2], &objects(&[y]));
    corrupt(&vault(&h, &a), &oid(x));
    let unnamed = oid(b"named by no record");
    repair_list(&h, &a, vec![unnamed.clone()]);
    let (p, s) = open(&h, &a, c.offer());
    assert_eq!(
        (&s["verdict"], &s["repair"]),
        (&json!("noop"), &json!(false))
    );
    let mut p = p;
    p.next();
    bye(p);
    repair_list(&h, &a, vec![unnamed, oid(x)]);
    let other = format!("record:{}", "7".repeat(64));
    for (offer, verdict) in [
        (Some((1, one.1.as_str())), "behind"),
        (Some((2, &other)), "diverged"),
    ] {
        let (mut p, s) = open(&h, &a, offer);
        assert_eq!(
            (&s["verdict"], &s["repair"]),
            (&json!(verdict), &json!(false))
        );
        p.next();
        bye(p);
    }
    let (mut p, s) = open(&h, &a, c.offer());
    assert_eq!(s["repair"], json!(true));
    assert_eq!(p.answer(&objects(&[x])), Ok(vec![vec![oid(x)]]));
    p.next();
    bye(p);
    assert!(findings(&h, &vault(&h, &a)).is_empty());
}

/// §FS-replica.8 items 2-3 §FS-replica.6 item 4: a replacement that does
/// not hash to its id is `object_mismatch`, a `gone` replaces nothing, one
/// over `max_object_bytes` is `unit_too_large` from its header, and one the
/// page does not list is a violation; each leaves the corrupt object as it
/// was, no buffer, and no `repaired` line.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_replacement_that_is_not_the_object_replaces_nothing() {
    let h = Home::new("rx-repair-bad");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let (x, z): (&[u8], &[u8]) = (b"x bytes", b"z bytes");
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x), &oid(z)]);
    admit(&h, &c, &[&r1], &objects(&[x, z, POLICY]));
    let v = vault(&h, &a);
    corrupt(&v, &oid(x));
    repair_list(&h, &a, vec![oid(x)]);
    let before = findings(&h, &v);
    assert_eq!(before.len(), 1, "{before:?}");
    let header = |id: &str, size: u64| json!({"id": id, "size": size.to_string()});
    for case in 0..4 {
        let (mut p, _) = open(&h, &a, c.offer());
        assert_eq!(p.recv().unwrap(), (NEED, json!({"ids": [oid(x)]})));
        let want = match case {
            0 => {
                p.object(&oid(x), b"not x's bytes", 1 << 20);
                Some(("object_mismatch", json!({"object": oid(x)})))
            }
            1 => {
                p.send(GONE, &json!({"id": oid(x)}));
                assert_eq!(p.recv().unwrap(), (NEED, json!({"ids": []})));
                None
            }
            2 => {
                p.send(OBJECT, &header(&oid(x), LIMITS.object + 1));
                Some(("unit_too_large", json!({"limit": "object"})))
            }
            _ => {
                p.send(OBJECT, &header(&oid(z), z.len() as u64));
                let (code, rest, err) = p.finish();
                assert_eq!(code, 1, "{err}");
                let last = rest.last().unwrap();
                assert_eq!(
                    (last.0, &last.1["code"]),
                    (REFUSED, &json!("protocol_violation"))
                );
                continue;
            }
        };
        if let Some((code, detail)) = want {
            let f = p.recv().unwrap();
            assert_eq!((refused(&f), &f.1["detail"]), (code, &detail));
        }
        assert_eq!(buffers(&h), Vec::<PathBuf>::new(), "{case}");
        p.next();
        bye(p);
    }
    assert_eq!(findings(&h, &v), before, "the corrupt object as it was");
    assert!(repaired(&h).is_empty());
}

/// §FS-replica.8 item 3: a batch refused after it replaced an object still
/// writes its one `repaired` line: of x and z listed, x is replaced, then
/// bytes that are not z are `object_mismatch` naming z, and verify finds z
/// alone.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_batch_refused_after_a_replacement_writes_its_line() {
    let h = Home::new("rx-repair-part");
    let a = scope('a');
    enroll(&h, &[&a], LIMITS);
    let (x, z): (&[u8], &[u8]) = (b"x bytes", b"z bytes");
    let mut c = Chain::new(&a);
    let r1 = c.capture(&[&oid(x), &oid(z)]);
    admit(&h, &c, &[&r1], &objects(&[x, z, POLICY]));
    let v = vault(&h, &a);
    corrupt(&v, &oid(x));
    corrupt(&v, &oid(z));
    repair_list(&h, &a, vec![oid(x), oid(z)]);
    assert_eq!(found(&h, &v, "object").len(), 2);
    let (mut p, _) = open(&h, &a, c.offer());
    assert_eq!(p.recv().unwrap().0, NEED);
    p.object(&oid(x), x, 1 << 20);
    p.object(&oid(z), b"not z's bytes", 1 << 20);
    let f = p.recv().unwrap();
    assert_eq!(
        (refused(&f), &f.1["detail"]),
        ("object_mismatch", &json!({"object": oid(z)}))
    );
    p.next();
    bye(p);
    assert_eq!(found(&h, &v, "object"), vec![oid(z)]);
    let lines = repaired(&h);
    assert_eq!((lines.len(), &lines[0]["objects"]), (1, &json!("1")));
}
