//! A real sender judging a real home's head against its own offer: a
//! receipt lost at or below the offer is taken up, while a head home holds
//! on the origin's chain past the offer, or past the origin's own head, is
//! `replica_behind`, never `replica_diverged`, with no receipt moved and no
//! held object served. Only a `failpoints` build reads the self-owned
//! enrollment a test can write.
//! §FS-replica.9 item 5 §FS-acceptance.7 item 4
#![cfg(feature = "failpoints")]

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use crate::fixture::has_git;
use crate::replica_pair::{ended, event, Pair};
use crate::replica_peer::tree_hash;

/// Puts a copy of the sender's state directory `from` at `to`: kept, or
/// put back as a sender that lost the receipts stored since would hold it.
fn put_back(from: &Path, to: &Path) {
    let _ = fs::remove_dir_all(to);
    let cp = Command::new("cp").arg("-a").arg(from).arg(to).status();
    assert!(cp.unwrap().success());
}

/// The `seq` and id of a head as the wire writes it.
fn at(h: &Value) -> (u64, &str) {
    let seq = h["seq"].as_str().unwrap().parse().unwrap();
    (seq, h["head"].as_str().unwrap())
}

/// §FS-replica.9 item 5: home holds the origin's chain through its fourth
/// record, the sender a receipt of the second. With only the second past
/// the hold, home's head lies past the offer: `replica_behind`, the receipt
/// where it was and home's tree as it was. With all four past it, the same
/// head is a lost receipt taken up: `noop`, the receipt home's head. An
/// origin put back to its second record, read by a sender with no state,
/// finds home past its own head: `replica_behind` again, and no receipt.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_lost_receipt_is_taken_up_and_a_head_past_the_offer_is_behind() {
    if !has_git() {
        return;
    }
    let p = Pair::new("offer-behind");
    assert_eq!(p.send().0, 0);
    let early = p.origin_head();
    let saved = p.o.env.dir.join("state-early");
    put_back(&p.o.state, &saved);
    p.keep("c.txt");
    p.keep("d.txt");
    assert_eq!(p.send().0, 0);
    let last = p.origin_head();
    let before = tree_hash(&p.epoch());
    let code_behind = json!("replica_behind");
    let behind = ("refused", &code_behind);

    put_back(&saved, &p.o.state);
    let (e, l) = (at(&early), at(&last));
    p.o.observe(&[(e.0, e.1, 25), (l.0, l.1, 1)]);
    let from = crate::replica_wire::ledger(&p.home).len();
    let (code, r) = p.outcome(p.unaged(&[]));
    assert_eq!((code, ended(&r)), (1, behind), "{r}");
    assert_eq!((&r["receipt"], &p.o.stored()["receipt"]), (&early, &early));
    assert_eq!(r["units"], json!(0));
    assert_eq!(
        p.events(from).len(),
        1,
        "one offered line, and nothing sent"
    );
    assert_eq!(p.events(from)[0].0, event("offered", "").0);
    assert_eq!(tree_hash(&p.epoch()), before, "no byte sent or served");

    put_back(&saved, &p.o.state);
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (0, ("noop", &Value::Null)), "{r}");
    assert_eq!((&r["receipt"], &p.o.stored()["receipt"]), (&last, &last));
    assert_eq!(tree_hash(&p.epoch()), before);

    fs::remove_dir_all(&p.o.state).unwrap();
    let head = p.o.vault.join("HEAD");
    let kept = fs::read(&head).unwrap();
    fs::write(&head, format!("{}\n", e.1)).unwrap();
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (1, behind), "{r}");
    assert_eq!(r["receipt"], Value::Null);
    let state = p.o.state.join("scopes").join(&p.o.scope).join("state.json");
    assert!(!state.exists(), "a sender with no receipt stores none");
    assert_eq!(tree_hash(&p.epoch()), before);
    fs::write(&head, kept).unwrap();
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (0, ("noop", &Value::Null)), "{r}");
    assert_eq!(r["receipt"], last);
}
