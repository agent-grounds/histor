//! End to end over a real send and a real receive, the hold and the codes
//! that stick (§FS-replica.9 items 3-4 and 9, §FS-replica.13 item 6):
//! records younger than the hold, counted from the sender's first sight of
//! them, are not sent, a capture with them when its erasure is younger, and
//! an attended `--hold 0` sends them; an origin whose observed head left
//! its chain, before a run or during its session, is `origin_rewritten`,
//! sticky over every later run, and a resume home relays clears the
//! organization's fault but never that code; `replica status` shows each
//! state. Only a `failpoints` build reads the self-owned enrollment a test
//! can write.
#![cfg(feature = "failpoints")]

use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use crate::common::{object_path, sha256};
use crate::fixture::has_git;
use crate::replica_acks::verifier;
use crate::replica_hold::{logged_hold, on_terminal};
use crate::replica_pair::{ended, event, level, Pair};
use crate::replica_peer::{read_only, tree_hash};
use crate::replica_resume::{control_verifier, statement};
use crate::replica_status::status;
use crate::replica_wire::ledger;

/// The pin the scratch configuration starts with, which runs nothing.
pub const UNRUN: &str =
    "/usr/bin/true@sha256:0000000000000000000000000000000000000000000000000000000000000000";

/// Copies the directory `from` to `to`, replacing what `to` held: an
/// origin vault put back from a copy, as a restore from a backup does.
pub fn copied(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    let cp = Command::new("cp").arg("-a").arg(from).arg(to).status();
    assert!(cp.unwrap().success(), "{}", from.display());
}

/// Places a host's statement and its `.sig` at `path` in home's control
/// directory, as the site's signer does.
pub fn placed(path: &Path, statement: &[u8], sig: &[u8]) {
    read_only(path, statement);
    let mut s = path.as_os_str().to_owned();
    s.push(".sig");
    read_only(Path::new(&s), sig);
}

/// Seeds the first sight of the origin's head `head` at `hours` ago.
fn seen(p: &Pair, head: &Value, hours: u64) {
    let seq: u64 = head["seq"].as_str().unwrap().parse().unwrap();
    p.o.observe(&[(seq, head["head"].as_str().unwrap(), hours)]);
}

/// A record kept now waits a day from the sender's first sight of it, and
/// a record time never shortens that: seen 23 h ago it waits, 25 h ago it
/// is sent, though written minutes ago. A capture that passed the hold
/// waits with its erasure while the erasure has not; `--hold 0` from a
/// terminal sends both as one unit, the body `gone`. Status shows the
/// newest observation, the next eligibility, the custody gap and the
/// erasure's intent pending once a receipt covers it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn records_younger_than_the_hold_wait_and_an_attended_zero_hold_sends_them() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-hold");
    assert_eq!(p.send().0, 0);
    let first = p.origin_head();
    p.keep("c.txt");
    let c = p.origin_head();
    let before = tree_hash(&p.epoch());
    let from = ledger(&p.home).len();
    let (code, r) = p.outcome(p.unaged(&[]));
    assert_eq!((code, ended(&r)), (0, ("held", &Value::Null)), "{r}");
    let fields = (&r["units"], &r["receipt"], &r["eligible"]);
    assert_eq!(fields, (&json!(0), &first, &Value::Null));
    assert_eq!(tree_hash(&p.epoch()), before, "home is as it was");
    assert_eq!(p.events(from), [event("offered", "noop")]);
    let s = status(&p.o);
    let seen_at = s["observed"]["first_seen"].clone();
    assert_eq!(
        (&s["observed"]["head"], &s["eligible"], &s["next"]["head"]),
        (&c["head"], &Value::Null, &c["head"])
    );
    assert!(s["next"]["at"].as_str().unwrap() > seen_at.as_str().unwrap());
    let gap = json!({"records": "1", "since": seen_at});
    assert_eq!((&s["gap"], &s["regression_evidence"]), (&gap, &first));
    assert_eq!(s["last"]["status"], "held");

    seen(&p, &c, 23);
    let (code, r) = p.outcome(p.unaged(&[]));
    assert_eq!((code, ended(&r)), (0, ("held", &Value::Null)), "{r}");
    seen(&p, &c, 25);
    let (code, r) = p.outcome(p.unaged(&[]));
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!((&r["receipt"], &r["eligible"]), (&c, &c));
    level(&p, &c, &[]);

    let body = p.body(&p.keep("d.txt"));
    let d = p.origin_head();
    assert_eq!(p.outcome(p.unaged(&[])).1["status"], "held");
    seen(&p, &d, 25);
    p.erase(&body);
    let erased = p.origin_head();
    let (code, r) = p.outcome(p.unaged(&[]));
    assert_eq!((code, ended(&r)), (0, ("held", &Value::Null)), "{r}");
    assert_eq!(
        (&r["eligible"], &r["receipt"]),
        (&d, &c),
        "the capture waits with its erasure"
    );
    let s = status(&p.o);
    assert_eq!((&s["eligible"], &s["next"]["head"]), (&d, &erased["head"]));
    assert_eq!(s["intents"], json!({"pending": [], "acknowledged": []}));

    let code = on_terminal(&p.unaged(&["--hold", "0"]));
    let r = p.o.logged().remove(0);
    let last = p.origin_head();
    assert_eq!((code, ended(&r)), (0, ("sent", &Value::Null)), "{r}");
    assert_eq!(
        (&r["units"], &r["receipt"], logged_hold(&p.o)),
        (&json!(1), &last, json!("0"))
    );
    assert!(!object_path(&p.epoch(), &body).exists(), "sent `gone`");
    level(&p, &last, &["erased"]);
    let s = status(&p.o);
    let pending = &s["intents"]["pending"];
    assert_eq!(pending.as_array().unwrap().len(), 1, "{s}");
    let nothing = (&s["gap"]["records"], &s["next"]);
    assert_eq!(nothing, (&json!("0"), &Value::Null), "nothing sent waits");
}

/// An origin put back from an older copy is cut short of what the sender
/// observed, and written again has forked from it: `origin_rewritten`,
/// `truncated`, then a fork, before any unit, read at home in the hello,
/// and sticky over a run in which the observed chain is back, an attended
/// `--hold 0` and a forged acknowledgement's organization fault. The
/// resume home relays clears that fault, never the scope's own code; only
/// an accepted epoch would. §FS-replica.9 item 4 §FS-replica.13 item 6
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_rewritten_origin_sticks_across_runs_and_no_resume_clears_it() {
    if !has_git() {
        return;
    }
    let p = Pair::with("e2e-rewritten", &[(UNRUN, &verifier())]);
    control_verifier(&p.o);
    assert_eq!(p.send().0, 0);
    let first = p.origin_head();
    let dir = p.o.env.dir.clone();
    copied(&p.o.vault, &dir.join("older"));
    p.keep("c.txt");
    assert_eq!(p.outcome(p.unaged(&[])).1["status"], "held");
    copied(&p.o.vault, &dir.join("observed"));
    copied(&dir.join("older"), &p.o.vault);
    let rewritten = ("rewritten", &json!("origin_rewritten"));
    let (code, r) = p.send();
    let cut = (code, ended(&r), &r["detail"]);
    assert_eq!(cut, (1, rewritten, &json!("truncated")), "only cut short");
    p.keep("d.txt");
    let before = tree_hash(&p.epoch());
    let from = ledger(&p.home).len();
    let (code, r) = p.send();
    assert_eq!(
        (code, ended(&r), &r["detail"]),
        (1, rewritten, &Value::Null)
    );
    assert_eq!((&r["units"], &r["receipt"]), (&json!(0), &first));
    assert_eq!(tree_hash(&p.epoch()), before, "home is as it was");
    let offered = &ledger(&p.home)[from];
    let said = (&offered["sticky"], &offered["fault"]);
    assert_eq!(
        said,
        (&json!("origin_rewritten"), &Value::Null),
        "read at home"
    );
    let s = status(&p.o);
    let last = (s["last"]["status"].as_str().unwrap(), &s["last"]["code"]);
    assert_eq!(
        (&s["sticky"], last),
        (&json!("origin_rewritten"), rewritten)
    );

    copied(&dir.join("observed"), &p.o.vault);
    assert_eq!(ended(&p.send().1), rewritten, "the observed chain is back");
    let code = on_terminal(&p.unaged(&["--hold", "0"]));
    assert_eq!((code, ended(&p.o.logged()[0])), (1, rewritten));

    let (scope, hex) = (p.o.scope.clone(), "7".repeat(64));
    let forged = p.home.control.join(format!("acks/{scope}.e1.{hex}.json"));
    placed(&forged, b"{}", &[b'0'; 64]);
    let (code, r) = p.send();
    assert_eq!(
        (code, ended(&r), &r["acks_rejected"]),
        (1, rewritten, &json!(1))
    );
    let fault = status(&p.o)["fault"].as_str().unwrap().to_string();
    std::fs::remove_file(&forged).unwrap();
    let resume = statement("demo", &fault);
    let sig = format!("histor-control:{}", sha256(&resume));
    let at = p.home.control.join("resume/demo.json");
    placed(&at, &resume, sig.as_bytes());
    assert_eq!(ended(&p.send().1), rewritten);
    let line = ledger(&p.home)
        .into_iter()
        .rev()
        .find(|l| l["event"] == "offered");
    let said = line.map(|l| (l["sticky"].clone(), l["fault"].clone()));
    assert_eq!(
        said,
        Some((json!("origin_rewritten"), json!(fault))),
        "both at home"
    );
    let s = status(&p.o);
    assert_eq!(
        (&s["fault"], &s["sticky"]),
        (&Value::Null, &json!("origin_rewritten"))
    );
    for _ in 0..2 {
        let (code, r) = p.send();
        assert_eq!((code, ended(&r)), (1, rewritten), "no resume clears it");
    }
    assert_eq!(tree_hash(&p.epoch()), before, "nothing was sent");
}

/// A `HEAD` read again during a session that left the cut's chain, an
/// older copy put back and written again while a unit is under way, is
/// `origin_rewritten` too: the unit is aborted, home discards it, and the
/// code sticks to the next run. §FS-replica.9 item 4 §FS-replica.5 item 2
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_origin_rewritten_while_a_unit_is_under_way_aborts_it_and_sticks() {
    if !has_git() {
        return;
    }
    let p = Pair::new("e2e-rewritten-mid");
    assert_eq!(p.send().0, 0);
    let first = p.origin_head();
    let dir = p.o.env.dir.clone();
    copied(&p.o.vault, &dir.join("older"));
    p.keep("c.txt");
    let pause = dir.join("pause");
    std::fs::create_dir_all(&pause).unwrap();
    let (before, from) = (tree_hash(&p.epoch()), ledger(&p.home).len());
    let point = "send.between_object_and_commit";
    let directive = format!("{point}=pause");
    let env = [
        ("HISTOR_FAILPOINT", directive.as_str()),
        ("HISTOR_FAILPOINT_PAUSE", pause.to_str().unwrap()),
    ];
    let child = p.command(&env).stdout(std::process::Stdio::piped()).spawn();
    let child = child.unwrap();
    crate::replica_wire::paused(&pause, point);
    copied(&dir.join("older"), &p.o.vault);
    p.keep("d.txt");
    crate::replica_wire::resume(&pause, point);
    let out = child.wait_with_output().unwrap();
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    let rewritten = ("rewritten", &json!("origin_rewritten"));
    assert_eq!((out.status.code(), ended(&r)), (Some(1), rewritten), "{r}");
    assert_eq!((&r["units"], &r["receipt"]), (&json!(0), &first));
    assert_eq!(tree_hash(&p.epoch()), before, "home discarded the unit");
    assert_eq!(p.events(from), [event("offered", "send")]);
    assert_eq!(p.o.stored()["sticky"], json!({"code": "origin_rewritten"}));
    let (code, r) = p.send();
    assert_eq!((code, ended(&r), &r["units"]), (1, rewritten, &json!(0)));
    assert_eq!(status(&p.o)["sticky"], "origin_rewritten");
}
