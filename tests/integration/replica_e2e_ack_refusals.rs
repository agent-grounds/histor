//! An erasure end to end over a real send and a real receive, with the
//! acknowledgements the sender refuses (§FS-replica.10, §FS-replica.13
//! item 6): home withholds the bytes it still holds; a statement bound to
//! another digest, milestone, scope, epoch or intent is counted, listed
//! `binding` in status and relayed in every session, while the one the
//! host signs after `erase-confirm` is verified, stored, echoed and counted;
//! one with no signature file is never relayed; a forged or an empty
//! signature is an organization fault that holds every unit, read at home,
//! until the host removes the statement and a resume home relays names the
//! fault. Only a `failpoints` build reads the self-owned enrollment a test
//! can write.
#![cfg(feature = "failpoints")]

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::{canonical, object_path, sha256};
use crate::fixture::has_git;
use crate::replica_acks::{ack, digest, keyed, verifier};
use crate::replica_e2e_hold::{placed, UNRUN};
use crate::replica_hold::{logged_hold, on_terminal};
use crate::replica_pair::{ended, Pair};
use crate::replica_peer::read_only;
use crate::replica_repair::findings;
use crate::replica_resume::{control_verifier, statement};
use crate::replica_status::status;
use crate::replica_wire::ledger;

/// A pair whose sender verifies with the synthetic verifiers, after an
/// erasure of a body home holds was sent: the erased body, the intent and
/// the bound acknowledgement of it, not yet placed.
struct Erased {
    p: Pair,
    body: String,
    intent: String,
    good: Value,
}

impl Erased {
    fn new(tag: &str) -> Erased {
        let p = Pair::with(tag, &[(UNRUN, &verifier())]);
        control_verifier(&p.o);
        let body = p.body(&p.keep("secret.txt"));
        assert_eq!(p.send().0, 0);
        p.erase(&body);
        let (code, r) = p.send();
        assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
        assert_eq!(r["units"], json!(2), "the intent, then its completion");
        let intent = p.o.stored()["intents"][0]["intent"].clone();
        let intent = intent.as_str().unwrap().to_string();
        let good = ack(&p.o.scope, "1", &intent, &digest(&[&body]), "live_removed");
        Erased {
            p,
            body,
            intent,
            good,
        }
    }

    fn hex(&self) -> &str {
        self.intent.trim_start_matches("record:")
    }

    /// Where the host places an acknowledgement named for `intent_hex`.
    fn at(&self, intent_hex: &str) -> PathBuf {
        let name = format!("{}.e1.{intent_hex}.json", self.p.o.scope);
        self.p.home.control.join("acks").join(name)
    }
}

/// Signs `v` as the host's signer does for the synthetic verifier.
fn signed(v: &Value) -> (Vec<u8>, Vec<u8>) {
    let bytes = canonical(v);
    let sig = sha256(&bytes).into_bytes();
    (bytes, sig)
}

/// The organization's fault entries, as the sender stored them.
fn faults(p: &Pair) -> Option<Vec<Value>> {
    let bytes = fs::read(p.o.state.join("faults.json")).ok()?;
    Some(serde_json::from_slice(&bytes).unwrap())
}

/// Home withholds an erased body it still holds from its readers and
/// deletes it only by `erase-confirm`. Acknowledgements bound to another
/// digest, milestone, scope, epoch or intent are counted and listed
/// `binding`, session after session, and are no fault; one with no
/// signature file is never relayed. The one the host signs after the
/// deletion is verified, stored, shown and echoed, beside the rest; the
/// failed ones stop counting and are listed no more once the host removes
/// them.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_erasure_is_withheld_and_only_a_signed_bound_acknowledgement_counts() {
    if !has_git() {
        return;
    }
    let x = Erased::new("e2e-ack-binding");
    let (p, s, epoch) = (&x.p, x.p.o.scope.clone(), x.p.epoch());
    assert!(
        object_path(&epoch, &x.body).exists(),
        "home deletes nothing"
    );
    assert_eq!(findings(&p.home, &epoch), ["erased", "erased_present"]);
    let store = epoch.to_str().unwrap();
    let shown = p
        .home
        .env
        .histor(&["show", "--store", store, "--raw", &x.body]);
    let e: Value = serde_json::from_slice(&shown.stderr).unwrap();
    assert_eq!((shown.code, &e["code"]), (1, &json!("erased")), "withheld");
    assert!(shown.stdout.is_empty());
    let (d, intent) = (digest(&[&x.body]), &x.intent);
    let never = format!("record:{}", "e".repeat(64));
    let other = format!("object:{}", "0".repeat(64));
    let wrong = [
        ack(&s, "1", intent, &digest(&[&other]), "live_removed"),
        ack(&s, "1", intent, &d, "confirmed"),
        ack(&"f".repeat(32), "1", intent, &d, "live_removed"),
        ack(&s, "2", intent, &d, "live_removed"),
        ack(&s, "1", &never, &d, "live_removed"),
    ];
    for (n, a) in wrong.iter().enumerate() {
        let (bytes, sig) = signed(a);
        placed(&x.at(&n.to_string().repeat(64)), &bytes, &sig);
    }
    read_only(&x.at(&"a".repeat(64)), &canonical(&x.good));
    let mut why = [intent, intent, intent, intent, &never].map(|i| keyed(i, "binding"));
    why[3]["epoch"] = json!("2");
    for _ in 0..2 {
        let (code, r) = p.send();
        let counted = (code, &r["status"], &r["acks_rejected"]);
        assert_eq!(counted, (0, &json!("noop"), &json!(5)), "{r}");
        let (st, shown) = (p.o.stored(), status(&p.o));
        let listed = (&st["rejected"], &shown["rejected"]);
        assert_eq!(listed, (&json!(why), &json!(why)));
        let unacked = (&st["echo"], &st["intents"][0]["ack"]);
        assert_eq!(unacked, (&json!([]), &Value::Null));
        assert_eq!(shown["intents"]["pending"][0]["intent"], json!(intent));
        assert_eq!(faults(p), None, "a failed binding is no fault");
    }

    let mut cmd = p.home.env.command(&["--json", "replica", "erase-confirm"]);
    cmd.arg("--enrollment").arg(&p.home.enrollment);
    let out = cmd.args([&s, "1", x.hex()]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(!object_path(&epoch, &x.body).exists());
    assert_eq!(findings(&p.home, &epoch), ["erased"]);
    assert_eq!(ledger(&p.home).last().unwrap()["event"], "erase_confirmed");
    let (bytes, sig) = signed(&x.good);
    placed(&x.at(x.hex()), &bytes, &sig);
    let (code, r) = p.send();
    assert_eq!((code, &r["acks_rejected"]), (0, &json!(5)), "{r}");
    let shown = status(&p.o)["intents"].clone();
    let acked = &shown["acknowledged"][0];
    let fields = (&shown["pending"], &acked["intent"], &acked["attests"]);
    assert_eq!(
        fields,
        (&json!([]), &json!(intent), &json!("live_removal_only"))
    );
    assert_eq!(acked["snapshot"], "tank/replica@daily-1");
    let echo = json!([{"epoch": "1", "intent": intent}]);
    assert_eq!(p.o.stored()["echo"], echo);
    assert_eq!(p.send().1["acks_rejected"], json!(5));
    let acked = fs::read_to_string(p.home.tree.join(format!("{s}.e1.acked")));
    let echoed = (acked.unwrap(), p.o.stored()["echo"].clone());
    assert_eq!(echoed, (format!("{}\n", x.hex()), json!([])));

    // Once the host removes them they are relayed no more: counted nowhere,
    // and listed neither in the state nor in status.
    for n in 0..wrong.len() {
        let at = x.at(&n.to_string().repeat(64));
        let mut sig = at.clone().into_os_string();
        sig.push(".sig");
        fs::remove_file(&at).unwrap();
        fs::remove_file(sig).unwrap();
    }
    let (code, r) = p.send();
    assert_eq!((code, &r["acks_rejected"]), (0, &json!(0)), "{r}");
    let listed = (&p.o.stored()["rejected"], &status(&p.o)["rejected"]);
    assert_eq!(listed, (&json!([]), &json!([])));
}

/// A forged signature and an empty one on statements home relays are one
/// organization fault: every unit is held, `--hold 0` included, and home
/// reads the fault id. A resume of another fault changes nothing; one of
/// this fault, while the statements are still relayed, clears it and the
/// same session faults again; once the host removed them, a resume of the
/// new fault clears it for the runs after, and the held record is sent.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_forged_or_empty_signature_holds_every_unit_until_a_resume_of_its_fault() {
    if !has_git() {
        return;
    }
    let x = Erased::new("e2e-ack-forged");
    let p = &x.p;
    let bytes = canonical(&x.good);
    let (forged, unsigned) = (x.at(&"b".repeat(64)), x.at(&"c".repeat(64)));
    placed(&forged, &bytes, &[b'0'; 64]);
    placed(&unsigned, &bytes, b"");
    let held = p.origin_head();
    p.keep("later.txt");
    let refused = ("refused", &json!("replica_refused"));
    let (code, r) = p.send();
    let ends = (code, ended(&r), &r["acks_rejected"]);
    assert_eq!(ends, (1, refused, &json!(2)), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(0), &held));
    let entries = faults(p).unwrap();
    assert_eq!((entries.len(), &entries[0]["cause"]), (1, &json!("ack")));
    let fault = sha256(&canonical(&entries[0]));
    let why = [&x.intent, &x.intent].map(|i| keyed(i, "signature"));
    assert_eq!(p.o.stored()["rejected"], json!(why));
    assert!(p.o.stored()["intents"][0]["ack"].is_null(), "not counted");
    assert_eq!(status(&p.o)["fault"], json!(fault));
    let code = on_terminal(&p.unaged(&["--hold", "0"]));
    let r = p.o.logged().remove(0);
    let ends = (code, ended(&r), logged_hold(&p.o));
    assert_eq!(ends, (1, refused, json!("0")), "no flag clears it");

    let resume = |f: &str| {
        let bytes = statement("demo", f);
        let sig = format!("histor-control:{}", sha256(&bytes));
        let at = p.home.control.join("resume/demo.json");
        placed(&at, &bytes, sig.as_bytes());
    };
    resume(&"d".repeat(64));
    assert_eq!(ended(&p.send().1), refused, "a resume of another fault");
    let offered = ledger(&p.home).into_iter().rev();
    let line = offered.into_iter().find(|l| l["event"] == "offered");
    assert_eq!(line.unwrap()["fault"], json!(fault), "read at home");
    assert_eq!(faults(p).unwrap(), entries, "recorded once");

    resume(&fault);
    assert_eq!(ended(&p.send().1), refused);
    let again = faults(p).unwrap();
    assert_eq!((again.len(), &again[0]["prior"]), (1, &Value::Null));
    assert_ne!(
        again, entries,
        "a new fault, which the resume does not name"
    );
    let fault = sha256(&canonical(&again[0]));
    assert_eq!(status(&p.o)["fault"], json!(fault));
    fs::remove_file(&forged).unwrap();
    fs::remove_file(&unsigned).unwrap();
    resume(&fault);
    let (code, r) = p.send();
    assert_eq!((code, ended(&r)), (1, refused), "as its hello said");
    assert_eq!((faults(p), &status(&p.o)["fault"]), (None, &Value::Null));
    let (code, r) = p.send();
    let head = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!((&r["receipt"], &r["acks_rejected"]), (&head, &json!(0)));
}
