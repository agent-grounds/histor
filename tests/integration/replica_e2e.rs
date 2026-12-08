//! End to end: a real `histor replica send --via` running a real `histor
//! replica receive` over one pipe pair, from an origin vault histor itself
//! wrote to an enrolled home: a first send, a repeat that is a no-op, the
//! records written since, and refused units that leave home as it was,
//! with the receipt the sender stores at each step. Only a `failpoints`
//! build reads the self-owned enrollment a test can write.
//! §FS-replica.4 §FS-replica.5 §FS-replica.6 §FS-replica.7 §FS-replica.9
#![cfg(feature = "failpoints")]

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::{object_path, read_record};
use crate::fixture::has_git;
use crate::replica_pair::{accounted, ended, event, level, Pair};
use crate::replica_peer::tree_hash;
use crate::replica_wire::{buffers, ledger};

/// §FS-replica.9 items 5-7 §FS-replica.7 item 2 §FS-replica.5 items 1 and 6:
/// a first send makes the epoch's vault and admits each record as its own
/// unit; a repeat is a no-op that leaves home as it was; a later send
/// carries only the records written since, of every kind histor writes: a
/// capture whose body an erasure takes travels with it, the body `gone`,
/// an erasure of a body home holds leaves it there until erase-confirm, and
/// a rhei root's capture brings a tree of many files, an empty one among
/// them.
/// Home's ledger counts what was sent, and the receipt and the largest
/// record the sender stores are home's.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn send_admits_records_then_nothing_then_what_is_new() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-flow");
    let (code, r) = p.send();
    let first = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(2), &first));
    assert_eq!((&r["eligible"], &r["epoch"]), (&first, &json!("1")));
    assert_eq!(p.o.stored()["receipt"], first);
    level(&p, &first, &[]);
    let units: Vec<Value> = ledger(&p.home)
        .into_iter()
        .filter(|l| l["event"] == "unit")
        .collect();
    assert_eq!(units[1]["head"], first);
    let offered = [event("offered", "send")];
    let unit = event("unit", "");
    assert_eq!(
        p.events(0),
        [&offered[..], &[unit.clone(), unit.clone()]].concat()
    );

    let before = tree_hash(&p.epoch());
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (0, ("noop", &Value::Null)), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(0), &first));
    assert_eq!(
        tree_hash(&p.epoch()),
        before,
        "a no-op leaves home as it was"
    );
    assert_eq!(p.events(3), [event("offered", "noop")]);

    let bind = first["head"].as_str().unwrap();
    let held = p.body(read_record(&p.o.vault, bind)["parent"].as_str().unwrap());
    let body = p.body(&p.keep("c.txt"));
    p.erase(&body);
    p.erase(&held);
    let rev = crate::fixture::git(&p.app, &["rev-parse", "HEAD"]);
    p.link(&rev, bind);
    p.loss();
    let root = p.keep_root(40);
    p.keep("d.txt");
    let from = ledger(&p.home).len();
    let (code, r) = p.send();
    let last = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!(p.o.stored()["receipt"], last);
    assert_eq!(r["receipt"], last);
    // The capture and the erasure of its body, then one unit a record: the
    // erasure of a body home holds, the declare, the loss and two captures.
    let heads: Vec<Value> = ledger(&p.home)[from + 1..]
        .iter()
        .map(|l| l["head"]["seq"].clone())
        .collect();
    assert_eq!(
        heads,
        ["5", "6", "7", "8", "9", "10", "11"].map(|s| json!(s))
    );
    assert_eq!(r["units"], json!(7));
    let named = read_record(&p.o.vault, &root)["objects"].clone();
    assert!(
        named.as_array().unwrap().len() > 40,
        "each file of the root"
    );
    let empty = format!("object:{}", crate::common::sha256(b""));
    assert!(named.as_array().unwrap().contains(&json!(empty)), "{named}");
    assert!(!object_path(&p.epoch(), &body).exists(), "the erased body");
    assert!(
        object_path(&p.epoch(), &held).exists(),
        "until erase-confirm"
    );
    level(&p, &last, &["erased", "erased", "erased_present"]);
    accounted(&p);
    let largest = ledger(&p.home)
        .iter()
        .map(|l| l["record_bytes"].clone())
        .max_by_key(|n| n.as_str().map_or(0, |n| n.parse::<u64>().unwrap()));
    assert_eq!(
        Some(p.o.stored()["capacity"]["record_bytes"].clone()),
        largest
    );
}

/// §FS-replica.5 item 4 §FS-replica.6 item 2 §FS-replica.9 items 2 and 7: an
/// origin object whose bytes are not its id refuses its unit at the
/// sender, before any of it is sent, and home is left as it was; once the
/// object is whole again the unit goes. A policy home does not pin is
/// refused by home with the offered id, which the sender keeps, and home
/// is again left as it was. The receipt never moves past home's head.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_refused_unit_leaves_home_as_it_was() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-refused");
    assert_eq!(p.send().0, 0);
    let first = p.origin_head();

    let file = object_path(&p.o.vault, &p.body(&p.keep("c.txt")));
    let whole = fs::read(&file).unwrap();
    fs::write(
        &file,
        zstd::stream::encode_all(&b"tampered"[..], 3).unwrap(),
    )
    .unwrap();
    let (before, from) = (tree_hash(&p.epoch()), ledger(&p.home).len());
    let (code, r) = p.send();
    let mismatch = ("refused", &json!("object_mismatch"));
    assert_eq!((code, ended(&r)), (1, mismatch), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(0), &first));
    assert_eq!(p.o.stored()["receipt"], first);
    assert_eq!(tree_hash(&p.epoch()), before, "home is left as it was");
    assert_eq!(p.events(from), [event("offered", "send")]);
    assert_eq!(buffers(&p.home), Vec::<PathBuf>::new());

    fs::write(&file, &whole).unwrap();
    let (code, r) = p.send();
    let second = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!(r["receipt"], second);
    level(&p, &second, &[]);

    let scope_file = p.o.env.scope_file("work");
    let text = fs::read_to_string(&scope_file).unwrap();
    let edited = text.replace("[\"AGENTS.md\", \"CLAUDE.md\"]", "[\"AGENTS.md\"]");
    assert_ne!(edited, text);
    fs::write(&scope_file, edited).unwrap();
    let unpinned = read_record(&p.o.vault, &p.begin())["policy"].clone();
    assert_ne!(unpinned, json!(p.policy), "the edit changed the policy");
    let (before, from) = (tree_hash(&p.epoch()), ledger(&p.home).len());
    let (code, r) = p.send();
    let refused = ("refused", &json!("policy_unpinned"));
    assert_eq!((code, ended(&r)), (1, refused), "{r}");
    assert_eq!(r["detail"], json!({ "policy": unpinned }));
    assert_eq!(r["receipt"], second);
    assert_eq!(p.o.stored()["capacity"]["policy"], unpinned);
    let shown = crate::replica_status::status(&p.o);
    assert_eq!(shown["policy"], unpinned, "status shows the refused policy");
    assert_eq!(tree_hash(&p.epoch()), before, "home is left as it was");
    let lines = [
        event("offered", "send"),
        event("refused", "policy_unpinned"),
    ];
    assert_eq!(p.events(from), lines);
    assert_eq!(buffers(&p.home), Vec::<PathBuf>::new());
}

/// §FS-replica.6 item 2 §FS-replica.9 item 9 §FS-scope-file.1: a `[witness]`
/// verifier added to the scope file enters the policy object, so the next
/// kept record names a policy home does not pin: `policy_unpinned` with the
/// new id, which the sender keeps and status shows.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_witness_verifier_added_to_the_scope_file_is_policy_unpinned() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-witness");
    assert_eq!(p.send().0, 0);
    let scope_file = p.o.env.scope_file("work");
    let text = fs::read_to_string(&scope_file).unwrap();
    let table = "[witness]\nmode = \"off\"\n";
    let pin = format!("verifier = \"/usr/bin/true@sha256:{}\"\n", "0".repeat(64));
    let edited = text.replace(table, &format!("{table}{pin}"));
    assert_ne!(edited, text, "the scope file has a [witness] table");
    fs::write(&scope_file, edited).unwrap();
    let unpinned = read_record(&p.o.vault, &p.begin())["policy"].clone();
    assert_ne!(
        unpinned,
        json!(p.policy),
        "the witness table is in the policy"
    );
    let (code, r) = p.send();
    assert_eq!(
        (code, ended(&r)),
        (1, ("refused", &json!("policy_unpinned"))),
        "{r}"
    );
    assert_eq!(r["detail"], json!({ "policy": unpinned }));
    let shown = crate::replica_status::status(&p.o);
    assert_eq!(shown["policy"], unpinned, "status shows the new id");
}
