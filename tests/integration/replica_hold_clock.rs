//! What the hold counts and from when (§FS-replica.9 items 1, 3, 4 and 9):
//! the configuration's hold, or the one `--hold` gives the run, decides
//! what is sent and when status says it will be; a run of one scope still
//! observes every configured scope, so a fork of another is seen; and a
//! cut is first seen when the sender reads it, never earlier.

use std::collections::BTreeSet;
use std::fs;

use serde_json::{json, Value};

use crate::common::{append, read_record, set_head, write_record, WORK_A, WORK_B};
use crate::replica_hold::{failed_run, logged_hold};
use crate::replica_observe::ago;
use crate::replica_sender::*;
use crate::replica_status::status;

/// A session, unaged, with `args`, in which home holds nothing and answers
/// `noop`: the exit, the hello's offer and the result.
fn noop(o: &Origin, args: &[&str]) -> (i32, Value, Value) {
    let mut p = Peer::spawn(o.unaged(&[&["--stdio"], args].concat()));
    let hello = p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "noop", Value::Null));
    p.expect(NEXT);
    p.expect(BYE);
    let code = p.finish().0;
    (
        code,
        hello["scopes"][0]["offer"].clone(),
        o.logged().remove(0),
    )
}

/// A record first seen 25 h ago waits under `hold = "48h"` and under
/// `--hold 48h` from a pipe, each logged as `48h`, and status puts its
/// release in the future; with 48 h configured, `--hold 24h` sends it.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_longer_hold_from_the_configuration_or_the_flag_is_applied() {
    let o = Origin::new("clock-48h");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let row = [("work", o.scope.as_str(), o.vault.as_path())];
    o.configure(&row, "hold = \"48h\"\n");
    o.observe(&[(1, &r1, 25)]);
    let (code, offer, r) = noop(&o, &[]);
    assert_eq!(
        (code, offer, &r["status"]),
        (0, Value::Null, &json!("held"))
    );
    assert_eq!(logged_hold(&o), "48h");
    let s = status(&o);
    assert_eq!(
        (&s["eligible"], &s["next"]["seq"]),
        (&Value::Null, &json!("1"))
    );
    assert!(
        s["next"]["at"].as_str().unwrap() > ago(0).as_str(),
        "{}",
        s["next"]
    );

    o.configure(&row, "");
    let (code, offer, r) = noop(&o, &["--hold", "48h"]);
    assert_eq!(
        (code, offer, &r["status"]),
        (0, Value::Null, &json!("held"))
    );
    assert_eq!(logged_hold(&o), "48h");

    o.configure(&row, "hold = \"48h\"\n");
    let mut p = Peer::spawn(o.unaged(&["--stdio", "--hold", "24h"]));
    let hello = p.expect(HELLO);
    assert_eq!(hello["scopes"][0]["offer"], head_of(1, &r1));
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    assert_eq!(
        (o.logged()[0]["status"].clone(), logged_hold(&o)),
        (json!("sent"), json!("24h"))
    );
}

/// Runs of `--scope work` alone observe `second` too: a fork of `second`
/// made between two of them is stored as its own `origin_rewritten` at
/// once, and a run of `second` after `HEAD` is put back is `rewritten`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_run_of_one_scope_observes_every_configured_scope() {
    let o = Origin::new("clock-every");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    let vault = o.env.init("second");
    let y1 = append(&vault, &[WORK_A], Some(b"y one\n"));
    let y2 = append(&vault, &[WORK_A], Some(b"y two\n"));
    let b = read_record(&vault, &y1)["scope"]
        .as_str()
        .unwrap()
        .to_string();
    let rows = [
        ("work", o.scope.as_str(), o.vault.as_path()),
        ("second", &b, &vault),
    ];
    o.configure(&rows, "");
    failed_run(&o, &["--scope", "work"]);
    let state_of = |f: &str| o.state.join("scopes").join(&b).join(f);
    assert!(fs::read_to_string(state_of("observations.json"))
        .unwrap()
        .contains(&y2));
    let fork = write_record(&vault, &y1, &[WORK_B], None);
    set_head(&vault, &fork);
    let (_, r) = failed_run(&o, &["--scope", "work"]);
    assert_eq!(r["scope"], json!(o.scope), "only work is reported");
    let stored: Value = serde_json::from_slice(&fs::read(state_of("state.json")).unwrap()).unwrap();
    assert_eq!(stored["sticky"], json!({"code": "origin_rewritten"}));
    set_head(&vault, &y2);
    let (code, r) = failed_run(&o, &["--scope", "second"]);
    assert_eq!((code, &r["code"]), (1, &json!("origin_rewritten")));
}

/// A cut is first seen when the sender reads it, not when the run began:
/// a run held before its cut is read stamps the cut after its release.
#[cfg(feature = "failpoints")]
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_cut_is_first_seen_when_it_is_read() {
    use crate::replica_wire::{paused, resume};
    let o = Origin::new("clock-seen");
    append(&o.vault, &[WORK_A], Some(b"one\n"));
    let pause = o.env.dir.join("pause");
    fs::create_dir_all(&pause).unwrap();
    let mut cmd = o.unaged(&["--via", crate::replica_hold::NOWHERE]);
    cmd.env("HISTOR_FAILPOINT", "send.before_cut=pause")
        .env("HISTOR_FAILPOINT_PAUSE", &pause)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().unwrap();
    paused(&pause, "send.before_cut");
    std::thread::sleep(std::time::Duration::from_millis(50));
    let released = ago(0);
    resume(&pause, "send.before_cut");
    assert_eq!(child.wait().unwrap().code(), Some(1));
    let log = fs::read_to_string(o.state.join("log.jsonl")).unwrap();
    let line: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    let first = o.observations()[0]["first_seen"]
        .as_str()
        .unwrap()
        .to_string();
    let at = line["at"].as_str().unwrap();
    assert!(
        at < released.as_str() && released <= first,
        "{at} {released} {first}"
    );
}

/// Under the longest hold, 2³² hours, the record's release falls past the
/// year 9999: status shows it next with `at` null, never a time of six
/// digits of year. §FS-replica.9 item 9 §FS-canonical-json.4
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_release_past_the_year_9999_is_shown_null() {
    let o = Origin::new("clock-longest");
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let row = [("work", o.scope.as_str(), o.vault.as_path())];
    o.configure(&row, "hold = \"4294967296h\"\n");
    o.observe(&[(1, &r1, 25)]);
    let (code, offer, r) = noop(&o, &[]);
    assert_eq!(
        (code, offer, &r["status"]),
        (0, Value::Null, &json!("held"))
    );
    let s = status(&o);
    assert_eq!(
        (&s["next"]["seq"], &s["next"]["at"]),
        (&json!("1"), &Value::Null)
    );
}
