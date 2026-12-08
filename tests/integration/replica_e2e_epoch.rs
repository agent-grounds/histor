//! A live epoch's record the sender refuses, set aside for a corrected one
//! of the same epoch, end to end over a real send and a real receive
//! (§FS-replica.11 item 3, §FS-replica.12 item 1): home relays the record it
//! finds in each session, the sender keeps nothing of the refused one but
//! its fault, and once the owner's resume is read it judges the corrected
//! one afresh and accepts it, so the next run sends the new epoch from
//! genesis. Past that window, a record of the epoch the sender accepted and
//! sent into is never taken in place of the one it kept, and one the host
//! puts in its place refuses the live epoch until it is back. Only a
//! `failpoints` build reads the self-owned enrollment and control files a
//! test can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::sha256;
use crate::fixture::has_git;
use crate::replica_e2e_hold::placed;
use crate::replica_epoch_accept::{causes, control, kept, relayed, X};
use crate::replica_epoch_readers::reader_verifier;
use crate::replica_pair::{ended, Pair};
use crate::replica_peer::read_only;
use crate::replica_resume::{control_verifier, pinned, statement};
use crate::replica_sender::head_of;
use crate::replica_status::status;

/// Where the host places epoch 2's record of `p`'s scope.
fn record_at(p: &Pair) -> PathBuf {
    let name = format!("epochs/{}.e2.json", p.o.scope);
    p.home.control.join(name)
}

/// Places `bytes` as the host signs them for home's synthetic verifier.
fn signed(path: &std::path::Path, bytes: &[u8]) {
    placed(path, bytes, sha256(bytes).as_bytes());
}

/// Epoch 2's vault at home.
fn two(p: &Pair) -> PathBuf {
    p.home.tree.join(format!("{}.e2", p.o.scope))
}

/// Makes epoch 2 the live one at home, epoch 1 frozen.
fn live_two(p: &Pair) {
    let text = fs::read_to_string(&p.home.enrollment).unwrap();
    let text = text.replace("epoch = 1\nfrozen = []", "epoch = 2\nfrozen = [1]");
    read_only(&p.home.enrollment, text.as_bytes());
}

/// The host opens epoch 2, epoch 1 frozen, under `record`; the refused
/// record it sets aside under `withdrawn/`, where home never reads it, and
/// places `corrected` for the same epoch; then it signs a resume of the
/// fault. Neither record makes epoch 2's vault, and once the resume is read
/// the corrected record is accepted. The next run sends epoch 2 from
/// genesis; then another record of epoch 2 relayed to the sender, which
/// accepted and sent into it, fails `old_epoch`, a fault that changes
/// nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_refused_live_record_set_aside_for_a_corrected_one_is_judged_afresh() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-epoch-replaced");
    pinned(&p.o, &reader_verifier());
    assert_eq!(p.send().0, 0);
    let receipt = p.o.stored()["receipt"].clone();
    let corrected = p.origin_head();
    let elsewhere = head_of(1, &format!("record:{}", "e".repeat(64)));
    let refused = control(&p.o, 2, elsewhere, corrected.clone(), &[]);
    signed(&record_at(&p), &refused);
    live_two(&p);
    let invalid = ("refused", &json!("epoch_control_invalid"));
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (1, invalid), "{r}");
    assert_eq!(causes(&p.o), vec![json!("control")]);
    assert_eq!(
        (&p.o.stored()["epoch"], two(&p).exists()),
        (&json!("1"), false)
    );
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (1, invalid), "sticky until the resume");

    let withdrawn = p.home.control.join("withdrawn");
    fs::create_dir(&withdrawn).unwrap();
    let name = format!("{}.e2.json", p.o.scope);
    for f in [name.clone(), format!("{name}.sig")] {
        fs::rename(record_at(&p).with_file_name(&f), withdrawn.join(&f)).unwrap();
    }
    let good = control(&p.o, 2, receipt.clone(), corrected.clone(), &[]);
    signed(&record_at(&p), &good);
    let fault = status(&p.o)["fault"].as_str().unwrap().to_string();
    signed(
        &p.home.control.join("resume/demo.json"),
        &statement("demo", &fault),
    );
    let (code, r) = p.send();
    let unaccepted = ("refused", &json!("epoch_unaccepted"));
    assert_eq!((code, ended(&r)), (1, unaccepted), "{r}");
    assert_eq!((&r["epoch"], &r["receipt"]), (&json!("2"), &Value::Null));
    assert!(causes(&p.o).is_empty(), "the resume cleared the fault");
    assert_eq!(kept(&p.o, "epoch.json"), Some(good.clone()));
    assert!(!two(&p).exists(), "nothing admitted in epoch 2 yet");
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!((&r["epoch"], &r["receipt"]), (&json!("2"), &corrected));
    let home = fs::read_to_string(two(&p).join("HEAD")).unwrap();
    assert_eq!(home.trim_end(), corrected["head"], "from genesis");

    control_verifier(&p.o);
    let before = kept(&p.o, "state.json");
    let other = control(&p.o, 2, receipt, corrected, &[X]);
    let (code, r) = relayed(&p.o, &other, "histor-control");
    assert_eq!((code, &r["code"]), (1, &json!("epoch_control_invalid")));
    assert_eq!(kept(&p.o, "state.json"), before, "nothing changes");
    assert_eq!(kept(&p.o, "epoch.json"), Some(good));
    assert_eq!(causes(&p.o), vec![json!("control")]);
}

/// The host replaces epoch 2's record after the sender accepted its own,
/// as a tool acting on a status read before that run would: the next run
/// offers epoch 2 naming the record it kept, and home refuses it
/// `epoch_control_invalid`, no fault and no vault made, until the record
/// is back; once epoch 2 holds records, a replacement is refused so again
/// and home's head stays. §FS-replica.11 items 2-3 §FS-replica.12 item 1
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_record_replaced_after_the_sender_accepted_its_own_is_refused() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-epoch-swapped");
    pinned(&p.o, &reader_verifier());
    assert_eq!(p.send().0, 0);
    let (receipt, corrected) = (p.o.stored()["receipt"].clone(), p.origin_head());
    let good = control(&p.o, 2, receipt.clone(), corrected.clone(), &[]);
    signed(&record_at(&p), &good);
    live_two(&p);
    let (code, r) = p.send();
    assert_eq!(
        (code, ended(&r)),
        (1, ("refused", &json!("epoch_unaccepted")))
    );
    assert_eq!(kept(&p.o, "epoch.json"), Some(good.clone()));
    let other = control(&p.o, 2, receipt, corrected, &[X]);
    let invalid = ("refused", &json!("epoch_control_invalid"));
    signed(&record_at(&p), &other);
    let state = kept(&p.o, "state.json");
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (1, invalid), "{r}");
    assert!(!two(&p).exists(), "nothing admitted under another record");
    assert_eq!(kept(&p.o, "state.json"), state);
    assert!(causes(&p.o).is_empty(), "home's refusal is no fault");

    signed(&record_at(&p), &good);
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    let head = fs::read(two(&p).join("HEAD")).unwrap();
    signed(&record_at(&p), &other);
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (1, invalid), "{r}");
    assert_eq!(fs::read(two(&p).join("HEAD")).unwrap(), head);
    assert_eq!(kept(&p.o, "epoch.json"), Some(good));
}
