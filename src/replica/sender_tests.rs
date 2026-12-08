//! The sender's configuration, its state directory and its result.
//! §FS-replica.9 items 1, 6 and 7

use std::fs;
use std::os::unix::fs::PermissionsExt;

use serde_json::json;

use super::config::{duration, parse, Invalid};
use super::guard::Process;
use super::output::{exit, Detail, Ended, Report, Status};
use super::proto::{Head, Limit};
use super::state::{Refusal, ScopeState, StateDir};
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::store::canonical;
use crate::store::testing::TempDir;

const PIN: &str =
    "/usr/bin/v@sha256:0000000000000000000000000000000000000000000000000000000000000000";

fn text(extra: &str, rows: &[(&str, char)]) -> String {
    let mut t = format!(
        "schema = \"histor.sender.v1\"\norganization = \"demo-1\"\norigin_uid = 1000\n\
         state = \"/var/lib/histor-sender\"\nmax_record_bytes = 65536\n\
         max_object_bytes = 1048576\nack_verifier = \"{PIN}\"\ncontrol_verifier = \"{PIN}\"\n{extra}"
    );
    for (name, c) in rows {
        let id = c.to_string().repeat(32);
        t.push_str(&format!(
            "[[scope]]\nname = \"{name}\"\nid = \"{id}\"\nvault = \"/v/{name}\"\n"
        ));
    }
    t
}

/// §FS-replica.9 item 1: every key, typed; the hold at least a day; rows
/// distinct by name and id; `--scope` selects one row by name.
#[test]
fn a_configuration_has_exactly_its_keys_and_a_hold_of_a_day() {
    let c = parse(&text("", &[("work", 'a'), ("home", 'b')])).unwrap();
    assert_eq!(
        (c.organization.as_str(), c.origin_uid, c.hold_hours),
        ("demo-1", 1000, 24)
    );
    assert_eq!(
        c.select(Some("home")).unwrap()[0].id,
        ScopeId::from_hex(&"b".repeat(32)).unwrap()
    );
    assert_eq!(c.select(None).unwrap().len(), 2);
    assert!(c.select(Some("nope")).is_none());
    assert_eq!(
        parse(&text("hold = \"48h\"\n", &[("w", 'a')]))
            .unwrap()
            .hold_hours,
        48
    );
    for (extra, rows) in [
        ("hold = \"23h\"\n", vec![("w", 'a')]),
        ("hold = \"0\"\n", vec![("w", 'a')]),
        ("color = 1\n", vec![("w", 'a')]),
        ("", vec![]),
        ("", vec![("w", 'a'), ("w", 'b')]),
        ("", vec![("w", 'a'), ("v", 'a')]),
        ("", vec![("W", 'a')]),
    ] {
        assert!(parse(&text(extra, &rows)).is_err(), "{extra} {rows:?}");
    }
    let relative = text("", &[("w", 'a')]).replace("\"/var/lib/histor-sender\"", "\"state\"");
    assert_eq!(
        parse(&relative),
        Err(Invalid("state is not an absolute path"))
    );
    let bad_pin = text("", &[("w", 'a')]).replace(
        &format!("ack_verifier = \"{PIN}\""),
        "ack_verifier = \"/v\"",
    );
    assert!(parse(&bad_pin).is_err());
}

/// §FS-replica.1 item 5: a DURATION is whole hours, without a leading zero
/// and at most 2³²; `0` only where it is allowed.
#[test]
fn a_duration_is_canonical_whole_hours() {
    assert_eq!(
        (duration("24h", false), duration("4294967296h", false)),
        (Some(24), Some(1 << 32))
    );
    assert_eq!((duration("0", true), duration("0", false)), (Some(0), None));
    for bad in [
        "024h",
        "h",
        "1d",
        "24",
        "+1h",
        " 1h",
        "0h",
        "00h",
        "4294967297h",
    ] {
        assert_eq!(duration(bad, true), None, "{bad}");
    }
}

/// §FS-replica.9 item 6: the state directory is created 0755, a
/// group-writable one is `usage`, a second open is `lock_failed`, and a
/// scope's state and the rotation read back as stored.
#[test]
fn the_state_directory_is_private_locked_and_durable() {
    let t = TempDir::new("sender-state");
    let root = t.0.join("state");
    let p = Process::current();
    let dir = StateDir::open(&root, &p).unwrap();
    assert_eq!(
        fs::metadata(&root).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(StateDir::open(&root, &p).err(), Some(Refusal::Locked));
    let id = ScopeId::from_hex(&"c".repeat(32)).unwrap();
    assert_eq!(dir.scope(&id), Ok(ScopeState::default()));
    let s = ScopeState {
        receipt: Some(Head {
            seq: 3,
            head: RecordId::parse(&format!("record:{}", "d".repeat(64))).unwrap(),
        }),
        record_bytes: 512,
        policy: ObjectId::parse(&format!("object:{}", "e".repeat(64))),
        ..ScopeState::default()
    };
    dir.store(&id, &s).unwrap();
    assert_eq!(dir.scope(&id), Ok(s.clone()));
    assert_eq!(
        ScopeState::from_bytes(&canonical::to_bytes(&s.to_value()).unwrap()),
        Some(s)
    );
    let mut extra = ScopeState::default().to_value();
    extra["note"] = json!("x");
    assert_eq!(
        ScopeState::from_bytes(&canonical::to_bytes(&extra).unwrap()),
        None
    );
    assert_eq!(dir.rotation(), None);
    dir.set_rotation(&id).unwrap();
    assert_eq!(dir.rotation(), Some(id));
    drop(dir);
    fs::set_permissions(&root, fs::Permissions::from_mode(0o775)).unwrap();
    let writable = StateDir::open(&root, &p).err();
    assert_eq!(
        writable,
        Some(Refusal::Usage(
            "the state directory is group- or world-writable"
        ))
    );
}

/// §FS-replica.9 item 7: a code gives its status, a detail is typed, and the
/// run exits 0 only when every scope ended `sent`, `noop` or `held`.
#[test]
fn a_result_is_typed_and_the_exit_follows_the_worst_scope() {
    let pairs = [
        ("origin_rewritten", Status::Rewritten),
        ("replica_home_regressed", Status::Regressed),
        ("transport_failed", Status::Failed),
        ("io_failed", Status::Failed),
        ("replica_behind", Status::Refused),
    ];
    for (code, status) in pairs {
        assert_eq!(Status::of(code), status, "{code}");
    }
    assert_eq!(
        Detail::Limit(Limit::Record).to_value(),
        json!({"limit": "record"})
    );
    assert_eq!(
        Detail::ProtocolViolation.to_value(),
        json!("protocol_violation")
    );
    let report = |ended: Ended| Report {
        scope: ScopeId::from_hex(&"a".repeat(32)).unwrap(),
        epoch: 1,
        ended,
        receipt: None,
        eligible: None,
        units: 0,
        erased_in_flight: 0,
        acks_rejected: 0,
    };
    let held = report(Ended::ok(Status::Held));
    let v = held.to_value();
    assert_eq!(
        (&v["epoch"], &v["status"], &v["code"]),
        (&json!("1"), &json!("held"), &json!(null))
    );
    assert_eq!(exit(&[held.clone(), report(Ended::ok(Status::Sent))]), 0);
    assert_eq!(
        exit(&[held, report(Ended::code("replica_behind", None))]),
        1
    );
}

/// §FS-replica.9 item 1: a missing key and a 257th row are `usage`.
#[test]
fn a_missing_key_or_a_257th_row_is_refused() {
    let no_state = text("", &[("w", 'a')]).replace("state = \"/var/lib/histor-sender\"\n", "");
    assert_eq!(
        parse(&no_state),
        Err(Invalid("a key is missing or unknown"))
    );
    let mut many = text("", &[]);
    for i in 0..257 {
        many.push_str(&format!(
            "[[scope]]\nname = \"s{i}\"\nid = \"{i:032x}\"\nvault = \"/v/{i}\"\n"
        ));
    }
    assert_eq!(
        parse(&many),
        Err(Invalid("it names no scope, or more than 256"))
    );
}

/// §FS-replica.9 item 6: a state path that is a file or a symlink to a
/// directory, or a `lock` that is no regular file, is `usage`; each
/// directory the sender makes is 0755 and each file it writes 0644.
#[test]
fn the_state_directory_refuses_what_is_not_its_own_and_sets_its_modes() {
    let t = TempDir::new("sender-state-refusals");
    let p = Process::current();
    let file = t.0.join("file");
    fs::write(&file, b"").unwrap();
    let real = t.0.join("real");
    fs::create_dir(&real).unwrap();
    let link = t.0.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    for path in [&file, &link] {
        let not_dir = Refusal::Usage("the state directory is not a directory");
        assert_eq!(StateDir::open(path, &p).err(), Some(not_dir), "{path:?}");
    }
    fs::create_dir(real.join("lock")).unwrap();
    assert!(matches!(
        StateDir::open(&real, &p).err(),
        Some(Refusal::Usage(_))
    ));
    let root = t.0.join("state");
    let dir = StateDir::open(&root, &p).unwrap();
    let id = ScopeId::from_hex(&"c".repeat(32)).unwrap();
    dir.store(&id, &ScopeState::default()).unwrap();
    dir.log("2026-01-01T00:00:00Z", "24h", &[json!({})])
        .unwrap();
    dir.set_rotation(&id).unwrap();
    let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let scope = root.join("scopes").join(id.hex());
    for d in [root.clone(), root.join("scopes"), scope.clone()] {
        assert_eq!(mode(&d), 0o755, "{d:?}");
    }
    for f in [
        scope.join("state.json"),
        root.join("log.jsonl"),
        root.join("rotation"),
        root.join("lock"),
    ] {
        assert_eq!(mode(&f), 0o644, "{f:?}");
    }
}

/// §FS-replica.9 item 6: a line a full device cut short never joins the
/// next run's: that run's lines start after a LF, each a canonical line.
#[test]
fn a_log_line_cut_short_never_joins_the_next_runs() {
    let t = TempDir::new("sender-log-torn");
    let root = t.0.join("state");
    let dir = StateDir::open(&root, &Process::current()).unwrap();
    let log = root.join("log.jsonl");
    fs::write(&log, b"{\"at\":\"2026-01-01T00:00:00").unwrap();
    for run in ["2026-01-02T00:00:00Z", "2026-01-03T00:00:00Z"] {
        dir.log(run, "24h", &[json!({"n": 1}), json!({"n": 2})])
            .unwrap();
    }
    let text = fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!((lines.len(), text.ends_with('\n')), (5, true), "{text}");
    for l in &lines[1..] {
        let v: serde_json::Value = serde_json::from_str(l).unwrap();
        assert_eq!(
            canonical::to_bytes(&v).unwrap(),
            format!("{l}\n").as_bytes()
        );
    }
}

/// §FS-replica.9 item 5: a code only the sender judges, coming from home,
/// is `replica_refused`, so home never makes a scope rewritten or
/// regressed; home's own transient failures stay `failed`.
#[test]
fn home_cannot_name_a_code_only_the_sender_judges() {
    for code in [
        "replica_behind",
        "replica_diverged",
        "replica_home_regressed",
        "origin_rewritten",
        "origin_file_refused",
        "transport_failed",
        "usage",
        "scope_unknown",
        "selector_invalid",
    ] {
        let e = Ended::home(code, Some(Detail::Limit(Limit::Unit)));
        assert_eq!(
            (e.status, e.code, e.detail),
            (Status::Refused, Some("replica_refused"), None)
        );
    }
    let e = Ended::home("lock_failed", None);
    assert_eq!((e.status, e.code), (Status::Failed, Some("lock_failed")));
    let e = Ended::home("unit_too_large", Some(Detail::Limit(Limit::Object)));
    assert_eq!(
        e,
        Ended::code("unit_too_large", Some(Detail::Limit(Limit::Object)))
    );
}
