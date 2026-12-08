//! The sender's answers to repair pages for a scope it refuses because
//! home is ahead of it or apart from it (§FS-replica.9 item 5,
//! §FS-replica.8 item 2): home's head on the origin's chain past the
//! offer is `replica_behind`, and such a scope serves no byte. An id
//! outside its receipted range that is neither held, erased nor carried is
//! answered `gone` with no fault; held bytes, named only past the offer, and
//! a carried id, for a scope judged behind or diverged, are requests outside
//! the protocol, which end the session and make the organization sticky.
//! §FS-acceptance.7 item 4

use serde_json::{json, Value};

use crate::common::{append, sha256, WORK_A};
use crate::replica_epoch_accept::{self as accept, causes, control, oid, relayed, X, Z};
use crate::replica_hostile::{faults, forbidden};
use crate::replica_send_repair::{closed, receipted};
use crate::replica_sender::*;

const HELD: &[u8] = b"TOKEN=SYNTHETIC-HELD-BEHIND\n";

/// A session whose state frame, of `epoch`, says `verdict` at home's
/// `head` and opens the scope with repair pages, its observations left as
/// given.
fn repairing(o: &Origin, epoch: &str, verdict: &str, head: &Value) -> Peer {
    let mut p = Peer::spawn(o.unaged(&["--stdio"]));
    p.expect(HELLO);
    let mut v = state(&o.scope, verdict, head.clone());
    v["epoch"] = json!(epoch);
    v["repair"] = json!(true);
    p.send(STATE, &v);
    p
}

/// A scope home holds past the offer, at a record the origin first saw an
/// hour ago, is `replica_behind`: an id outside its receipted range that is
/// neither held, erased nor carried is `gone` and no fault, and the bytes
/// only that record names are never served, the request ending the session
/// as an organization fault.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_behind_scope_answers_an_outside_id_gone_and_a_held_id_is_a_fault() {
    let (o, records, _) = receipted("behind-repair", &[b"repair behind\n"]);
    let past = append(&o.vault, &[WORK_A], Some(HELD));
    let home = head_of(2, &past);
    let outside = format!("object:{}", sha256(b"named by home's chain alone\n"));
    o.observe(&[(1, &records[0], 25), (2, &past, 1)]);
    let mut p = repairing(&o, "1", "noop", &home);
    p.send(NEED, &json!({ "ids": [outside] }));
    assert_eq!(p.answer(), Sent::Gone(outside.clone()));
    let r = closed(&o, p, 1);
    assert_eq!(r["code"], "replica_behind", "{r}");
    assert_eq!(o.stored()["receipt"], head_of(1, &records[0]));
    assert!(faults(&o).is_empty(), "an outside id is no fault");
    o.observe(&[(1, &records[0], 25), (2, &past, 1)]);
    let mut p = repairing(&o, "1", "noop", &home);
    p.send(NEED, &json!({ "ids": [oid(HELD)] }));
    forbidden(&o, p, "TOKEN=SYNTHETIC-HELD-BEHIND");
}

/// A carried id in a repair page for a scope of the accepted epoch 2 the
/// sender judged behind, home at a record past the offer, or diverged,
/// home at a record off the chain, ends the session with no byte of it
/// sent and makes the organization sticky, though the origin still holds
/// its bytes.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_carried_id_asked_of_a_behind_or_diverged_scope_is_an_organization_fault() {
    for judged in ["behind", "diverged"] {
        let (o, r) = accept::receipted(&format!("carried-{judged}"), true);
        let c = control(&o, 2, head_of(2, &r[1]), head_of(3, &r[2]), &[X, Z]);
        relayed(&o, &c, "histor-control");
        assert_eq!(o.stored()["epoch"], "2");
        let (verdict, home) = match judged {
            "behind" => {
                let past = append(&o.vault, &[WORK_A], Some(HELD));
                o.observe(&[(3, &r[2], 25), (4, &past, 1)]);
                ("noop", head_of(4, &past))
            }
            _ => ("send", head_of(2, &format!("record:{}", "e".repeat(64)))),
        };
        let mut p = repairing(&o, "2", verdict, &home);
        p.send(NEED, &json!({ "ids": [oid(Z)] }));
        while let Some((kind, _)) = p.next() {
            assert!(kind != OBJECT && kind != DATA, "{judged}: no byte of Z");
        }
        assert_eq!(p.finish().0, 1, "{judged}");
        assert_eq!(causes(&o), vec![json!("request")], "{judged}");
    }
}
