//! The erasures a relayed control's carried set is held to once the origin
//! was rewritten under its receipt (§FS-replica.11 item 3): the targets of
//! each erase-intent of the chain a receipt of the accepted epoch covered,
//! wherever `corrected` lies, and of no other. One whose carried set lacks
//! such a target is a fault that changes nothing; one that names every such
//! target is accepted, whatever erase-intents home never received the
//! rewritten chain holds below `corrected` or past the receipt.

use std::fs;

use serde_json::{json, Value};

use crate::common::{append, append_record, head, set_head, WORK_A, WORK_B};
use crate::replica_epoch_accept::{causes, control, kept, relayed, X, Z};
use crate::replica_epoch_bindings::{erasing, quiet};
use crate::replica_resume::control_verifier;
use crate::replica_sender::*;

const W: &[u8] = b"TOKEN=SYNTHETIC-REWRITTEN-W\n";

/// An erase-intent of `bytes`' object appended to the origin: its id.
fn erase(o: &Origin, bytes: &[u8]) -> String {
    append_record(
        &o.vault,
        "erase-intent",
        &[WORK_B],
        None,
        None,
        &[],
        erasing(bytes),
    )
}

/// An origin whose records `first` appends, from seq 1, are receipted at
/// its head by a lost receipt home takes up, which covers their
/// erase-intents: the origin, the records and the receipt.
fn receipted(tag: &str, first: impl Fn(&Origin) -> Vec<String>) -> (Origin, Vec<String>, Value) {
    let o = Origin::new(tag);
    control_verifier(&o);
    let ids = first(&o);
    let at = head_of(ids.len() as u64, ids.last().unwrap());
    assert_eq!(quiet(&o, "noop", at.clone(), "1"), 0);
    assert_eq!(o.stored()["receipt"], at);
    (o, ids, at)
}

/// X at 1, an intent erasing it at 2 and Z at 3.
fn x_erased(o: &Origin) -> Vec<String> {
    let x = append(&o.vault, &[WORK_A], Some(X));
    vec![x, erase(o, X), append(&o.vault, &[WORK_A], Some(Z))]
}

/// Relays epoch 2's control, receipted at `at`, and says what came of it:
/// the result's code, the stored epoch and the faults' causes.
fn judged(
    o: &Origin,
    at: &Value,
    corrected: Value,
    carried: &[&[u8]],
) -> (Value, Value, Vec<Value>) {
    let c = control(o, 2, at.clone(), corrected, carried);
    let (_, result) = relayed(o, &c, "histor-control");
    (
        result["code"].clone(),
        o.stored()["epoch"].clone(),
        causes(o),
    )
}

fn accepted() -> (Value, Value, Vec<Value>) {
    (json!("epoch_unaccepted"), json!("2"), vec![])
}

/// Rewound to the intent erasing X, which the receipt covered, with W past
/// it: a carried set without X is a fault that keeps the scope's own code
/// and changes nothing, with `corrected` at the intent or below it, where
/// the rewritten chain's `seq` alone would ask nothing of it; one with X is
/// accepted.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_covered_intent_the_rewritten_chain_keeps_is_required() {
    for at_seq in [2u64, 1] {
        let (o, r, at) = receipted(&format!("rewritten-kept-{at_seq}"), x_erased);
        set_head(&o.vault, &r[1]);
        append(&o.vault, &[WORK_B], Some(W));
        let tip = head(&o.vault);
        let corrected = head_of(at_seq, &r[at_seq as usize - 1]);
        let fault = (
            json!("origin_rewritten"),
            json!("1"),
            vec![json!("control")],
        );
        assert_eq!(judged(&o, &at, corrected.clone(), &[]), fault, "{at_seq}");
        assert_eq!(kept(&o, "epoch.json"), None, "{at_seq}");
        assert_eq!(kept(&o, "evidence/e1.state.json"), None, "{at_seq}");
        assert_eq!(head(&o.vault), tip, "{at_seq}: no HEAD moves");
        fs::remove_file(o.state.join("faults.json")).unwrap();
        assert_eq!(judged(&o, &at, corrected, &[X]), accepted(), "{at_seq}");
    }
}

/// An erase-intent the rewritten chain holds that no receipt covered is not
/// asked of the carried set: W's, rewound under the receipt to X and below
/// a `corrected` at or past the receipt's `seq` or above one at X; and W's
/// again past a receipt that covered no intent, below `corrected`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_erase_intent_home_never_received_is_not_required() {
    for at_seq in [1u64, 4] {
        let (o, r, at) = receipted(&format!("rewritten-unsent-{at_seq}"), x_erased);
        set_head(&o.vault, &r[0]);
        let w = append(&o.vault, &[WORK_B], Some(W));
        let chain = [
            r[0].clone(),
            w,
            erase(&o, W),
            append(&o.vault, &[WORK_B], None),
        ];
        let corrected = head_of(at_seq, &chain[at_seq as usize - 1]);
        assert_eq!(judged(&o, &at, corrected, &[X]), accepted(), "{at_seq}");
    }
    let (o, r, at) = receipted("rewritten-past-receipt", |o| {
        let x = append(&o.vault, &[WORK_A], Some(X));
        vec![x, append(&o.vault, &[WORK_A], Some(Z))]
    });
    set_head(&o.vault, &r[0]);
    append(&o.vault, &[WORK_B], Some(W));
    let e = erase(&o, W);
    assert_eq!(judged(&o, &at, head_of(3, &e), &[]), accepted());
}
