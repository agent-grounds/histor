//! Recovery epochs at home (§FS-replica.11 items 1-2): a new epoch's vault
//! is made only under a control whose carried set holds the previous
//! control's and every erasure target of every earlier epoch vault, the
//! suspect home-only suffix included; the carried ids are never asked for,
//! in that epoch or any later one; a record of the rejected suffix is
//! refused; a hello on another epoch is relayed the control; and the frozen
//! epoch is never written. Only a `failpoints` build reads the self-owned
//! enrollment and control files a test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::{canonical, sha256};
use crate::replica_chain::{enroll, objects, oid, rid, scope, Chain, Objects, LIMITS, POLICY};
use crate::replica_epoch_readers::reader_verifier;
use crate::replica_peer::{accepted, base64, offered, read_only, tree_hash, Home};
use crate::replica_wire::{bye, receipt, refused, Peer};

pub const KINDS: [&str; 2] = ["capture", "erase-intent"];
pub const X: &[u8] = b"x: named at 5, erased by the suspect intent at 11\n";
pub const Y: &[u8] = b"y: named and erased only in the suspect 10-11\n";
pub const Z: &[u8] = b"z: named by the corrected 10\n";

/// Scope `a` at `h` with epoch 1 holding 1-11: X named at 5, Y named at
/// 10 and an intent at 11 erasing both, the suspect suffix 10-11; and the
/// corrected origin, which keeps 1-9 and goes on with its own 10 and 11.
pub struct Suspect {
    pub h: Home,
    pub a: String,
    pub records: Vec<Vec<u8>>,
    pub old: (u64, String),
    pub corrected: Chain,
    pub tail: Vec<Vec<u8>>,
}

/// Ends a session after its one scope.
pub fn close(mut p: Peer) {
    p.next();
    bye(p);
}

fn sorted(ids: &[&[u8]]) -> Vec<String> {
    let mut v: Vec<String> = ids.iter().map(|b| oid(b)).collect();
    v.sort();
    v
}

impl Suspect {
    pub fn new(tag: &str) -> Suspect {
        let h = Home::new(tag);
        let a = scope('a');
        enroll(&h, &[&a], LIMITS);
        let mut c = Chain::new(&a);
        let mut records = Vec::new();
        let mut nine = None;
        let targets = sorted(&[X, Y]);
        let ids: Vec<&str> = targets.iter().map(String::as_str).collect();
        for seq in 1..=11 {
            records.push(match seq {
                5 => c.capture(&[&oid(X)]),
                10 => c.capture(&[&oid(Y)]),
                11 => c.erasure(&ids, None),
                _ => c.capture(&[]),
            });
            if seq == 9 {
                nine = Some(c.tip.clone());
            }
        }
        // X is held from its unit; Y's is the unit its own intent erases,
        // which answers it `gone`. §FS-replica.9 item 5
        let refs: Vec<&[u8]> = records.iter().map(Vec::as_slice).collect();
        let mut p = Peer::start(&mut h.command(&[]));
        p.hello(vec![offered(&a, c.offer(), &KINDS)]);
        assert_eq!(receipt(&p.unit(&refs[..9], &objects(&[X, POLICY]))).0, 9);
        assert_eq!(receipt(&p.unit(&refs[9..], &objects(&[]))).0, 11);
        close(p);
        let mut corrected = Chain {
            scope: a.clone(),
            tip: nine.unwrap(),
        };
        let tail = vec![corrected.capture(&[&oid(Z)]), corrected.capture(&[])];
        Suspect {
            old: c.tip.clone(),
            h,
            a,
            records,
            corrected,
            tail,
        }
    }

    /// Epoch `n`'s control, from the old head through the corrected one,
    /// rejecting the suspect 10 and 11 and carrying `carried`.
    pub fn control(&self, n: u64, carried: &[&[u8]]) -> Vec<u8> {
        let at = |(s, h): &(u64, String)| json!({"seq": s.to_string(), "head": h});
        let mut rejected = vec![rid(&self.records[9]), rid(&self.records[10])];
        rejected.sort();
        canonical(&json!({
            "schema": "histor.epoch.v1", "scope": self.a, "old_epoch": (n - 1).to_string(),
            "old_head": at(&self.old), "receipted": at(&self.old),
            "corrected": at(&(9, rid(&self.records[8]))), "epoch": n.to_string(),
            "endpoint": format!("demo-m1.e{n}"), "rejected": rejected, "carried": sorted(carried),
        }))
    }

    /// Places `statement` as epoch `n`'s control, signed.
    pub fn place(&self, n: u64, statement: &[u8]) {
        let path = self.h.control.join(format!("epochs/{}.e{n}.json", self.a));
        read_only(&path, statement);
        read_only(
            &path.with_extension("json.sig"),
            sha256(statement).as_bytes(),
        );
    }

    /// Makes epoch `n` the live one, every earlier one frozen.
    pub fn live(&self, n: u64) {
        let text = fs::read_to_string(&self.h.enrollment).unwrap();
        let frozen: Vec<String> = (1..n).map(|k| k.to_string()).collect();
        let at = text.find("epoch = ").unwrap();
        let end = at + text[at..].find("]\n").unwrap() + 2;
        let line = format!("epoch = {n}\nfrozen = [{}]\n", frozen.join(", "));
        read_only(
            &self.h.enrollment,
            (text[..at].to_string() + &line + &text[end..]).as_bytes(),
        );
    }

    pub fn vault(&self, n: u64) -> PathBuf {
        self.h.tree.join(format!("{}.e{n}", self.a))
    }

    /// A digest of everything of epoch 1 in the tree: its vault, ledger and
    /// `.acked`.
    pub fn frozen(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = fs::read_dir(&self.h.tree)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with(&format!("{}.e1", self.a))
            })
            .map(|p| match p.is_dir() {
                true => (p.display().to_string(), tree_hash(&p)),
                false => (p.display().to_string(), sha256(&fs::read(&p).unwrap())),
            })
            .collect();
        out.sort();
        out
    }

    /// A session offering epoch `n` through `offer`: the peer and the
    /// state frame.
    pub fn open(&self, n: u64, offer: Option<(u64, &str)>) -> (Peer, Value) {
        let mut p = Peer::start(&mut self.h.command(&[]));
        let mut o = offered(&self.a, offer, &KINDS);
        (o["epoch"], o["control"]) = (
            json!(n.to_string()),
            accepted(&self.h, &self.a, &n.to_string()),
        );
        let st = p.hello(vec![o]).remove(0);
        (p, st)
    }

    /// Sends `records` as one unit of epoch `n`, answering from `have`:
    /// every id home asked for, and the receipt's head.
    pub fn unit(
        &self,
        p: &mut Peer,
        records: &[&[u8]],
        have: &Objects,
    ) -> (Vec<String>, (u64, String)) {
        let mut asked = Vec::new();
        for r in records {
            asked.extend(p.record(r, have).unwrap().concat());
        }
        (asked, receipt(&p.commit()))
    }
}

/// §FS-replica.11 items 2 and 7, case 1: epoch 2 admits the corrected 1-9,
/// then its own 10 and 11, and never asks for X, which its control
/// carries; epoch 1 is not written, its head stays and so does epoch 2's
/// once it moves; a reader of epoch 2 is refused X, per the control.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn case_one_a_later_epoch_admits_the_corrected_chain_without_x() {
    let s = Suspect::new("epoch-case-one");
    let before = s.frozen();
    s.place(2, &s.control(2, &[X, Y]));
    s.live(2);
    let first: Vec<&[u8]> = s.records[..9].iter().map(Vec::as_slice).collect();
    let have = objects(&[X, Y, Z, POLICY]);
    let (mut p, st) = s.open(2, Some((9, &rid(&s.records[8]))));
    assert_eq!(
        (&st["verdict"], &st["code"]),
        (&json!("send"), &Value::Null)
    );
    let (asked, head) = s.unit(&mut p, &first, &have);
    assert!(!asked.contains(&oid(X)), "{asked:?}");
    assert_eq!(head, (9, rid(&s.records[8])));
    close(p);
    let (mut p, _) = s.open(2, s.corrected.offer());
    let tail: Vec<&[u8]> = s.tail.iter().map(Vec::as_slice).collect();
    let (asked, head) = s.unit(&mut p, &tail, &have);
    assert_eq!(asked, vec![oid(Z)]);
    assert_eq!(head.0, 11);
    close(p);
    assert!(!crate::replica_wire::object_file(&s.vault(2), &oid(X)).exists());
    assert_eq!(s.frozen(), before, "epoch 1 is never written");
    // A reader of epoch 2 holds its control in an epoch directory.
    let dir = s.h.env.dir.join("epoch-e2");
    fs::create_dir_all(&dir).unwrap();
    let control = s.control(2, &[X, Y]);
    fs::write(dir.join("epoch.json"), &control).unwrap();
    fs::write(dir.join("epoch.json.sig"), sha256(&control)).unwrap();
    let file = s.h.env.scope_file("demo");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = format!(
        "schema = \"histor.scope.v1\"\nscope_id = \"{}\"\nname = \"demo\"\n\n[replica]\n\
         control = \"{}\"\ncontrol_verifier = \"{}\"\nepoch = 2\n",
        s.a,
        dir.display(),
        reader_verifier()
    );
    fs::write(&file, text).unwrap();
    let e2 = s.vault(2);
    let show = s.h.env.histor(&[
        "--json",
        "--scope",
        "demo",
        "--store",
        e2.to_str().unwrap(),
        "show",
        &oid(X),
    ]);
    assert_eq!(show.code, 1, "{}", show.out());
    assert_eq!(show.error()["code"], "erased");
}

/// §FS-replica.11 items 1-2 and 7, case 2: Y, named and erased only in
/// epoch 1's suspect suffix, is carried on: epoch 2 holds 1-9, and an
/// epoch 3 whose sender offers a record naming Y never asks for it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn case_two_a_carried_id_is_never_asked_for_in_any_later_epoch() {
    let s = Suspect::new("epoch-case-two");
    let before = s.frozen();
    s.place(2, &s.control(2, &[X, Y]));
    s.live(2);
    let first: Vec<&[u8]> = s.records[..9].iter().map(Vec::as_slice).collect();
    let have = objects(&[X, Y, Z, POLICY]);
    let (mut p, _) = s.open(2, Some((9, &rid(&s.records[8]))));
    s.unit(&mut p, &first, &have);
    close(p);
    let mut three = Chain {
        scope: s.a.clone(),
        tip: (9, rid(&s.records[8])),
    };
    // Not the suspect 10, which the control rejects: Y beside Z.
    let named = three.capture(&[&oid(Y), &oid(Z)]);
    s.place(3, &s.control(3, &[X]));
    s.live(3);
    let (p, st) = s.open(3, three.offer());
    assert_eq!(
        st["code"], "epoch_control_invalid",
        "it lacks epoch 2's carried Y"
    );
    close(p);
    s.place(3, &s.control(3, &[X, Y]));
    let (mut p, st) = s.open(3, three.offer());
    assert_eq!(st["verdict"], "send");
    let mut all = first.clone();
    all.push(&named);
    let (asked, head) = s.unit(&mut p, &all, &have);
    assert_eq!(asked, vec![oid(POLICY), oid(Z)], "never X or Y");
    assert_eq!(head.0, 10);
    close(p);
    assert_eq!(s.frozen(), before, "epoch 1 is never written");
}

/// §FS-replica.11 item 2: no epoch 2 is made under a control whose carried
/// set lacks Y, erased only in epoch 1's suspect suffix, under one whose
/// signature fails or that is missing, or without epoch 1's control to
/// hold it to; each is `epoch_control_invalid`, relayed to no one. Once
/// epoch 2 holds a record, the carried set is not checked again.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn home_makes_no_epoch_under_a_control_it_cannot_take() {
    let s = Suspect::new("epoch-refuse");
    let before = s.frozen();
    s.live(2);
    let e1 = s.h.control.join(format!("epochs/{}.e1.json", s.a));
    let e1_bytes = fs::read(&e1).unwrap();
    let e2 = s.h.control.join(format!("epochs/{}.e2.json", s.a));
    let cases: [(&str, &dyn Fn()); 4] = [
        ("lacks Y", &|| s.place(2, &s.control(2, &[X]))),
        ("bad signature", &|| {
            s.place(2, &s.control(2, &[X, Y]));
            read_only(&e2.with_extension("json.sig"), "0".repeat(64).as_bytes());
        }),
        ("missing", &|| fs::remove_file(&e2).unwrap()),
        ("no epoch 1 control", &|| {
            s.place(2, &s.control(2, &[X, Y]));
            fs::remove_file(&e1).unwrap();
        }),
    ];
    for (case, make) in cases {
        make();
        let (p, st) = s.open(2, Some((9, &rid(&s.records[8]))));
        assert_eq!(
            (&st["verdict"], &st["code"], &st["control"]),
            (
                &json!("refused"),
                &json!("epoch_control_invalid"),
                &Value::Null
            ),
            "{case}"
        );
        close(p);
        assert!(!s.vault(2).exists(), "{case}");
    }
    read_only(&e1, &e1_bytes);
    read_only(&e1.with_extension("json.sig"), sha256(&e1_bytes).as_bytes());
    let (mut p, st) = s.open(2, Some((1, &rid(&s.records[0]))));
    assert_eq!(st["verdict"], "send");
    s.unit(&mut p, &[&s.records[0]], &objects(&[POLICY]));
    close(p);
    fs::remove_file(&e1).unwrap();
    let (p, st) = s.open(2, Some((1, &rid(&s.records[0]))));
    assert_eq!(st["verdict"], "noop", "past genesis the carried set stands");
    close(p);
    assert_eq!(s.frozen(), before, "epoch 1 is never written");
}

/// §FS-replica.11 item 2 §FS-replica.6 item 1: a hello on epoch 1 while
/// epoch 2 is live is `epoch_unaccepted`, relaying epoch 2's control; a
/// record of the rejected suffix is `record_rejected`, and epoch 1 is
/// never written.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn another_epoch_is_relayed_the_control_and_a_rejected_record_is_refused() {
    let s = Suspect::new("epoch-rejected");
    let before = s.frozen();
    let control = s.control(2, &[X, Y]);
    s.place(2, &control);
    s.live(2);
    let (p, st) = s.open(1, Some((11, &s.old.1)));
    assert_eq!(st["code"], "epoch_unaccepted");
    let sig = sha256(&control);
    let relayed = json!({"statement": base64(&control), "sig": base64(sig.as_bytes())});
    assert_eq!(st["control"], relayed);
    close(p);
    let (mut p, _) = s.open(2, Some((10, &rid(&s.records[9]))));
    let unit: Vec<&[u8]> = s.records[..10].iter().map(Vec::as_slice).collect();
    let f = p.unit(&unit, &objects(&[X, Y, POLICY]));
    assert_eq!(refused(&f), "record_rejected");
    drop(p);
    assert_eq!(s.frozen(), before);
}
