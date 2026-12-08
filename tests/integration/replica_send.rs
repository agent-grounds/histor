//! `histor replica send` (§FS-replica.9): its forms, its configuration and
//! state directory, and a session against a scripted home that sends two
//! units, each record with its need pages and each receipt stored.

use std::collections::BTreeSet;
use std::fs;

use serde_json::{json, Value};

use crate::common::{append, head, read_record, WORK_A};
use crate::replica_peer::{json as frame, tree_hash};
use crate::replica_sender::*;

/// §FS-replica.4 item 4 §FS-replica.5 item 6 §FS-replica.9 items 6-7: two
/// units, each record followed by its need pages, each object in data
/// frames whose plaintext hashes to its id, each receipt stored.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn two_units_are_sent_and_each_receipt_is_stored() {
    let o = Origin::new("send-two");
    let r1 = append(&o.vault, &[WORK_A], Some(b"first body\n"));
    let r2 = append(&o.vault, &[WORK_A], Some(b"second body\n"));
    let before = tree_hash(&o.vault);
    let mut p = o.stdio(&[]);
    let hello = p.expect(HELLO);
    assert_eq!(hello["schema"], "histor.replica.v1");
    assert_eq!(hello["max_record_bytes"], "65536");
    assert_eq!(hello["acked"], json!([]));
    let offered = &hello["scopes"][0];
    assert_eq!(offered["scope"], o.scope);
    assert_eq!(offered["offer"], head_of(2, &r2));
    assert_eq!(offered["origin"], head_of(2, &r2));
    assert_eq!(offered["kinds"], json!(["capture"]));
    assert_eq!(offered["sticky"], Value::Null);
    assert!(offered.get("name").is_none());
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    for (seq, id) in [(1, &r1), (2, &r2)] {
        assert_eq!(p.record(), o.record_bytes(id));
        if seq == 2 {
            assert_eq!(
                o.stored()["receipt"],
                head_of(1, &r1),
                "stored before unit 2"
            );
        }
        let rec = read_record(&o.vault, id);
        let objects: Vec<Value> = rec["objects"].as_array().unwrap().clone();
        let need: Vec<&Value> = match seq {
            1 => objects.iter().collect(),
            _ => objects.iter().filter(|x| **x == rec["body"]).collect(),
        };
        p.send(NEED, &json!({ "ids": need }));
        for id in &need {
            match p.answer() {
                Sent::Object(got, _) => assert_eq!(got, id.as_str().unwrap()),
                Sent::Gone(got) => panic!("{got} answered gone"),
            }
        }
        p.send(NEED, &json!({"ids": []}));
        p.expect(COMMIT);
        p.send(
            RECEIPT,
            &json!({"scope": o.scope, "epoch": "1", "head": head_of(seq, id)}),
        );
    }
    p.expect(NEXT);
    p.expect(BYE);
    let (code, err) = p.finish();
    assert_eq!(
        (code, err),
        (0, Vec::new()),
        "--stdio prints nothing and succeeds"
    );
    let r = &o.logged()[0];
    assert_eq!(r["schema"], "histor.replica.result.v1");
    assert_eq!(
        (&r["status"], &r["code"], &r["units"]),
        (&json!("sent"), &Value::Null, &json!(2))
    );
    assert_eq!(r["receipt"], head_of(2, &r2));
    assert_eq!(r["eligible"], head_of(2, &r2));
    let stored = o.stored();
    assert_eq!(stored["schema"], "histor.sender-state.v1");
    assert_eq!(stored["receipt"], head_of(2, &r2));
    let big = o.record_bytes(&r1).len().max(o.record_bytes(&r2).len());
    assert_eq!(stored["capacity"]["record_bytes"], big.to_string());
    assert_eq!(
        tree_hash(&o.vault),
        before,
        "the origin vault is byte-identical"
    );
}

/// §FS-replica.1 item 1 §FS-cli.2 item 3: a relative `--via` program, both
/// forms or neither are `usage`, exit 2; so is `--via` under `--offline`,
/// before the configuration is read, which leaves no state directory.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_bad_form_is_usage_before_the_configuration_is_read() {
    let o = Origin::new("send-forms");
    for args in [
        &["--via", "ssh", "home"][..],
        &["--stdio", "--via", "/bin/true"],
        &[],
    ] {
        let r = o.env.histor(
            &[
                &["replica", "send", "--config", o.config.to_str().unwrap()],
                args,
            ]
            .concat(),
        );
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(r.error()["code"], "usage");
        assert!(r.stdout.is_empty());
    }
    let r = o.env.histor(&[
        "--offline",
        "replica",
        "send",
        "--config",
        "/nonexistent",
        "--via",
        "/bin/true",
    ]);
    assert_eq!((r.code, r.error()["code"].clone()), (2, json!("usage")));
    assert!(r.error()["detail"].as_str().unwrap().contains("--offline"));
    let r = o.env.histor(&[
        "--store", "/x", "replica", "send", "--config", "/y", "--stdio",
    ]);
    assert_eq!((r.code, r.error()["code"].clone()), (2, json!("usage")));
    assert!(!o.state.exists(), "nothing touched the state directory");
}

/// §FS-replica.9 item 1 §FS-replica.1 item 5: a configured hold of 23h is
/// `usage`, while 24h and 48h are accepted; `--hold 0` from a pipe is
/// `usage`; an unknown key is `usage`; a `--scope` no row names is
/// `scope_unknown`, exit 2.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn the_configuration_holds_at_least_a_day_and_knows_its_keys() {
    let o = Origin::new("send-config");
    let rows = [("work", o.scope.as_str(), o.vault.as_path())];
    let run = |args: &[&str]| {
        let mut p = Peer::spawn(o.command(&[&["--stdio"], args].concat()));
        p.raw(b"");
        p.finish()
    };
    let code = |err: &[u8]| serde_json::from_slice::<Value>(err).unwrap()["code"].clone();
    for (extra, usage) in [
        ("hold = \"23h\"\n", true),
        ("hold = \"24h\"\n", false),
        ("hold = \"48h\"\n", false),
        ("color = 1\n", true),
    ] {
        o.configure(&rows, extra);
        let (exit, err) = run(&[]);
        match usage {
            true => assert_eq!((exit, code(&err)), (2, json!("usage")), "{extra}"),
            false => assert_eq!(
                (exit, code(&err)),
                (1, json!("transport_failed")),
                "{extra}"
            ),
        }
    }
    o.configure(&rows, "");
    let (exit, err) = run(&["--hold", "0"]);
    assert_eq!((exit, code(&err)), (2, json!("usage")));
    let r = o.env.histor(&[
        "--scope",
        "nope",
        "replica",
        "send",
        "--config",
        o.config.to_str().unwrap(),
        "--stdio",
    ]);
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (2, json!("scope_unknown"))
    );
}

/// §FS-cli.3 item 5 §FS-cli.4: a planted `HISTOR_SCOPES` and home file are
/// ignored; a config id other than the vault's genesis is
/// `identity_conflict` for that scope alone, in its own result, and the
/// process exits 1, never 2.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn identity_conflict_refuses_one_scope_and_exits_1() {
    let o = Origin::new("send-identity");
    let other = "0123456789abcdef0123456789abcdef";
    o.configure(
        &[("work", &o.scope, &o.vault), ("other", other, &o.vault)],
        "",
    );
    fs::create_dir_all(o.env.dir.join("config/histor")).unwrap();
    fs::write(o.env.dir.join("config/histor/home"), "planted\n").unwrap();
    let mut cmd = o.command(&["--stdio"]);
    cmd.env("HISTOR_SCOPES", "nothing-here");
    let mut p = Peer::spawn(cmd);
    let hello = p.expect(HELLO);
    let ids: Vec<&Value> = hello["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["scope"])
        .collect();
    assert_eq!(ids, [&json!(o.scope), &json!(other)]);
    assert_eq!(hello["scopes"][1]["origin"], Value::Null);
    p.send(STATE, &state(&o.scope, "noop", Value::Null));
    p.send(STATE, &state(other, "noop", Value::Null));
    for kind in [NEXT, NEXT, BYE] {
        p.expect(kind);
    }
    let (code, err) = p.finish();
    assert_eq!(code, 1);
    let e: Value = serde_json::from_slice(&err).unwrap();
    assert_eq!(
        (&e["code"], &e["exit_code"]),
        (&json!("identity_conflict"), &json!(1))
    );
    let logged = o.logged();
    assert_eq!(
        (&logged[0]["status"], &logged[0]["code"]),
        (&json!("noop"), &Value::Null)
    );
    assert_eq!(
        (&logged[1]["status"], &logged[1]["code"]),
        (&json!("refused"), &json!("identity_conflict"))
    );
    assert_eq!(
        fs::read_to_string(o.state.join("rotation")).unwrap(),
        format!("{other}\n")
    );
}

/// §FS-replica.9 item 6: a second run while the first holds the state
/// lock is `lock_failed`, exit 1; a group-writable state directory is
/// `usage`.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn a_second_run_is_lock_failed_and_a_writable_state_is_usage() {
    let o = Origin::new("send-lock");
    let mut first = o.stdio(&[]);
    first.expect(HELLO);
    let r = o.env.histor(&[
        "replica",
        "send",
        "--config",
        o.config.to_str().unwrap(),
        "--stdio",
    ]);
    assert_eq!(
        (r.code, r.error()["code"].clone()),
        (1, json!("lock_failed"))
    );
    drop(first);
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&o.state, fs::Permissions::from_mode(0o775)).unwrap();
    let r = o.env.histor(&[
        "replica",
        "send",
        "--config",
        o.config.to_str().unwrap(),
        "--stdio",
    ]);
    assert_eq!((r.code, r.error()["code"].clone()), (2, json!("usage")));
}

/// §FS-replica.9 item 8 §FS-replica.1 item 1: a transport that exits at
/// once is `transport_failed`; the receipt an earlier run stored survives,
/// and the marker the program writes to its stderr appears nowhere.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn an_early_exit_is_transport_failed_and_keeps_the_receipt() {
    let o = Origin::new("send-early");
    let r1 = append(&o.vault, &[WORK_A], Some(b"kept\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
    append(&o.vault, &[WORK_A], Some(b"later\n"));
    let marker = "SENDER-STDERR-MARKER-7f3a";
    let script = format!("echo {marker} >&2; exit 3");
    let cfg = o.config.to_str().unwrap();
    let args = [
        "--json", "replica", "send", "--config", cfg, "--via", "/bin/sh", "-c", &script,
    ];
    let r = o.env.histor(&args);
    assert_eq!(r.code, 1);
    assert!(r.stderr.is_empty(), "--via leaves stderr empty");
    let v = r.json();
    assert_eq!(
        (&v["status"], &v["code"]),
        (&json!("failed"), &json!("transport_failed"))
    );
    assert_eq!(v["receipt"], head_of(1, &r1));
    assert_eq!(o.stored()["receipt"], head_of(1, &r1));
    let log = fs::read_to_string(o.state.join("log.jsonl")).unwrap();
    assert!(!r.out().contains(marker) && !log.contains(marker));
}

/// §FS-replica.9 item 7 §FS-cli.4: scopes ending `noop`, refused by home
/// and `identity_conflict` print three envelopes in the offered order, with
/// an empty stderr, and exit 1.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn mixed_outcomes_print_three_envelopes_and_exit_1() {
    let o = Origin::new("send-mixed");
    let second = o.env.init("second");
    let id2 = read_record(&second, &head(&second))["scope"]
        .as_str()
        .unwrap()
        .to_string();
    let other = "0123456789abcdef0123456789abcdef";
    let rows = [
        ("work", o.scope.as_str(), o.vault.as_path()),
        ("second", &id2, &second),
        ("other", other, &o.vault),
    ];
    o.configure(&rows, "");
    let refused = refused_state(&id2, "scope_forbidden");
    let canned = [
        frame(STATE, &state(&o.scope, "noop", Value::Null)),
        frame(STATE, &refused),
        frame(STATE, &state(other, "noop", Value::Null)),
    ]
    .concat();
    let file = o.env.dir.join("home.frames");
    fs::write(&file, canned).unwrap();
    let cfg = o.config.to_str().unwrap();
    let home = "cat \"$0\"; cat >/dev/null";
    let r = o.env.histor(&[
        "--json",
        "replica",
        "send",
        "--config",
        cfg,
        "--via",
        "/bin/sh",
        "-c",
        home,
        file.to_str().unwrap(),
    ]);
    assert_eq!(r.code, 1, "{}", String::from_utf8_lossy(&r.stderr));
    assert!(r.stderr.is_empty());
    let got: Vec<Value> = r
        .out()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let ended: Vec<(&Value, &Value)> = got.iter().map(|v| (&v["status"], &v["code"])).collect();
    assert_eq!(
        ended,
        [
            (&json!("noop"), &Value::Null),
            (&json!("refused"), &json!("scope_forbidden")),
            (&json!("refused"), &json!("identity_conflict"))
        ]
    );
    assert_eq!(o.logged(), got);
}
