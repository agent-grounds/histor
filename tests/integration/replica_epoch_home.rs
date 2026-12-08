//! Home's check of a new epoch's carried set, past the cases of
//! `replica_epochs` (§FS-replica.11 item 2): a control whose carried set
//! falls short is relayed to a hello on no epoch, an earlier vault home
//! cannot read makes no epoch, one with no `HEAD` and nothing but its
//! genesis is empty, and every earlier vault is read, not only the one
//! before the live epoch; and a live epoch takes no record but the one the
//! hello names. Only a `failpoints` build reads the self-owned
//! enrollment and control files a test can write.
#![cfg(feature = "failpoints")]

use std::fs;

use serde_json::{json, Value};

use crate::common::sha256;
use crate::replica_chain::{objects, rid, POLICY};
use crate::replica_epochs::{close, Suspect, KINDS, X, Y, Z};
use crate::replica_peer::{offered, read_only};
use crate::replica_wire::Peer;

/// The `(verdict, code, control)` of a state frame.
fn answered(st: &Value) -> (Value, Value, Value) {
    (
        st["verdict"].clone(),
        st["code"].clone(),
        st["control"].clone(),
    )
}

fn invalid() -> (Value, Value, Value) {
    (
        json!("refused"),
        json!("epoch_control_invalid"),
        Value::Null,
    )
}

/// §FS-replica.11 item 2: while epoch 2 holds nothing, a sender still on
/// epoch 1 is relayed neither a control that lacks Y, erased only in epoch
/// 1's suspect suffix, nor one whose signature fails: each is
/// `epoch_control_invalid`, never `epoch_unaccepted` with the control.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_short_control_is_relayed_to_no_epoch() {
    let s = Suspect::new("epoch-short-relay");
    s.live(2);
    let e2 = s.h.control.join(format!("epochs/{}.e2.json", s.a));
    let cases: [(&str, &dyn Fn()); 2] = [
        ("lacks Y", &|| s.place(2, &s.control(2, &[X]))),
        ("bad signature", &|| {
            s.place(2, &s.control(2, &[X, Y]));
            read_only(&e2.with_extension("json.sig"), "0".repeat(64).as_bytes());
        }),
    ];
    for (case, make) in cases {
        make();
        let (p, st) = s.open(1, Some((11, &s.old.1)));
        assert_eq!(answered(&st), invalid(), "{case}");
        close(p);
    }
    s.place(2, &s.control(2, &[X, Y]));
    let (p, st) = s.open(1, Some((11, &s.old.1)));
    assert_eq!(st["code"], "epoch_unaccepted");
    close(p);
}

/// §FS-replica.11 item 2: epoch 1's vault with its `HEAD` lost but its
/// records kept, or a `HEAD` naming a record it does not hold, is a chain
/// home cannot read, so no epoch 2 is made under any control; with no
/// `HEAD` and nothing but its genesis it is empty and holds back nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_earlier_vault_home_cannot_read_makes_no_epoch() {
    let s = Suspect::new("epoch-unreadable-e1");
    s.place(2, &s.control(2, &[X, Y]));
    s.live(2);
    let e1 = s.vault(1);
    let head = e1.join("HEAD");
    let offer = rid(&s.records[8]);
    let cases: [(&str, &dyn Fn()); 2] = [
        ("no HEAD", &|| fs::remove_file(&head).unwrap()),
        ("a HEAD naming nothing", &|| {
            fs::write(&head, format!("record:{}\n", "e".repeat(64))).unwrap()
        }),
    ];
    for (case, make) in cases {
        make();
        let (p, st) = s.open(2, Some((9, &offer)));
        assert_eq!(answered(&st), invalid(), "{case}");
        close(p);
        assert!(!s.vault(2).exists(), "{case}");
    }
    fs::remove_file(&head).unwrap();
    for shard in fs::read_dir(e1.join("records/sha256")).unwrap() {
        for f in fs::read_dir(shard.unwrap().path()).unwrap() {
            let f = f.unwrap().path();
            let v: Value = serde_json::from_slice(&fs::read(&f).unwrap()).unwrap();
            if v["kind"] != "genesis" {
                fs::remove_file(f).unwrap();
            }
        }
    }
    s.place(2, &s.control(2, &[]));
    let (p, st) = s.open(2, Some((9, &offer)));
    assert_eq!(st["verdict"], "send", "an epoch 1 of only its genesis");
    close(p);
}

/// §FS-replica.11 item 2: an epoch 3 is held to epoch 1's vault as well as
/// epoch 2's control: once epoch 2 holds records, a control of its that
/// lacks Y stands, but an epoch 3 whose control lacks Y is refused by epoch
/// 1's suspect suffix, and one that carries Y is taken.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn every_earlier_vault_is_read_not_only_the_last() {
    let s = Suspect::new("epoch-three-held");
    let before = s.frozen();
    s.place(2, &s.control(2, &[X, Y]));
    s.live(2);
    let first: Vec<&[u8]> = s.records[..9].iter().map(Vec::as_slice).collect();
    let (mut p, _) = s.open(2, Some((9, &rid(&s.records[8]))));
    s.unit(&mut p, &first, &objects(&[X, Y, Z, POLICY]));
    close(p);
    s.place(2, &s.control(2, &[X]));
    s.place(3, &s.control(3, &[X]));
    s.live(3);
    let offer = rid(&s.records[8]);
    let (p, st) = s.open(3, Some((9, &offer)));
    assert_eq!(answered(&st), invalid(), "epoch 1's vault erased Y");
    close(p);
    assert!(!s.vault(3).exists());
    s.place(3, &s.control(3, &[X, Y]));
    let (p, st) = s.open(3, Some((9, &offer)));
    assert_eq!(st["verdict"], "send");
    close(p);
    assert_eq!(s.frozen(), before, "epoch 1 is never written");
}

/// A session offering epoch 2 through `offer` at 9, its hello naming
/// `control`.
fn naming(s: &Suspect, offer: &str, control: Value) -> (Peer, Value) {
    let mut p = Peer::start(&mut s.h.command(&[]));
    let mut o = offered(&s.a, Some((9, offer)), &KINDS);
    (o["epoch"], o["control"]) = (json!("2"), control);
    let st = p.hello(vec![o]).remove(0);
    (p, st)
}

/// §FS-replica.11 items 2-3 §FS-replica.4 item 2: home admits into the live
/// epoch under no record but the one the hello names, the one the sender
/// accepted: a hello naming another valid record of epoch 2, or none, is
/// `epoch_control_invalid` with nothing relayed, before epoch 2's vault is
/// made and after it holds records, and the vault stays as it was until the
/// record the sender accepted is back in place.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_live_epoch_takes_no_record_but_the_one_the_hello_names() {
    let s = Suspect::new("epoch-named");
    let (kept, other) = (s.control(2, &[X, Y]), s.control(2, &[X, Y, Z]));
    s.place(2, &kept);
    s.live(2);
    let offer = rid(&s.records[8]);
    for named in [json!(sha256(&other)), Value::Null] {
        let (p, st) = naming(&s, &offer, named);
        assert_eq!(answered(&st), invalid());
        close(p);
    }
    assert!(
        !s.vault(2).exists(),
        "nothing admitted under another record"
    );
    let first: Vec<&[u8]> = s.records[..9].iter().map(Vec::as_slice).collect();
    let (mut p, st) = naming(&s, &offer, json!(sha256(&kept)));
    assert_eq!(st["verdict"], "send");
    s.unit(&mut p, &first, &objects(&[X, Y, Z, POLICY]));
    close(p);
    let head = fs::read(s.vault(2).join("HEAD")).unwrap();
    s.place(2, &other);
    let (p, st) = naming(&s, &offer, json!(sha256(&kept)));
    assert_eq!(answered(&st), invalid(), "replaced after admission");
    close(p);
    assert_eq!(fs::read(s.vault(2).join("HEAD")).unwrap(), head);
    s.place(2, &kept);
    let (p, st) = naming(&s, &offer, json!(sha256(&kept)));
    assert_eq!(st["verdict"], "noop");
    close(p);
}
