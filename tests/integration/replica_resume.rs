//! The organization's faults and `histor.resume.v1` (§FS-replica.13 item 6,
//! §FS-replica.9 item 6): a request home may not make records a fault the
//! hello carries and status shows; only a resume signed under
//! `histor-control` that names this organization and that fault, relayed
//! in the first state frame, clears it, for the runs after; and no resume
//! clears a scope's own `origin_rewritten` or `replica_home_regressed`.

use std::collections::BTreeSet;
use std::fs;

use serde_json::{json, Value};

use crate::common::{append, canonical, set_head, sha256, WORK_A};
use crate::replica_hold::{failed_run, quiet};
use crate::replica_observe::ago;
use crate::replica_peer::script;
use crate::replica_sender::*;
use crate::replica_status::status;

/// A synthetic `control_verifier`: it accepts a statement whose `.sig`
/// holds `histor-control:` and its SHA-256, the namespace a pinned program
/// fixes for itself.
pub fn control_verifier(o: &Origin) {
    pinned(
        o,
        &script(
            "#!/bin/sh\n[ \"histor-control:$(sha256sum < \"$1\" | cut -d ' ' -f 1)\" = \
             \"$(cat \"$1.sig\")\" ]\n",
        ),
    );
}

/// Pins `pin` as `o`'s `control_verifier`.
pub fn pinned(o: &Origin, pin: &str) {
    let text = fs::read_to_string(&o.config).unwrap();
    let lines: Vec<String> = (text.lines())
        .map(|l| match l.starts_with("control_verifier = ") {
            true => format!("control_verifier = \"{pin}\""),
            false => l.to_string(),
        })
        .collect();
    fs::write(&o.config, lines.join("\n") + "\n").unwrap();
}

/// Standard padded base64, as the wire relays a file.
fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            match i <= c.len() {
                true => out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char),
                false => out.push('='),
            }
        }
    }
    out
}

/// The relay of `statement` signed under `namespace`, as a state frame
/// carries it.
pub fn relay(statement: &[u8], namespace: &str) -> Value {
    let sig = format!("{namespace}:{}", sha256(statement));
    json!({"statement": base64(statement), "sig": base64(sig.as_bytes())})
}

/// A resume of `(organization, fault)`, canonical.
pub fn statement(organization: &str, fault: &str) -> Vec<u8> {
    canonical(&json!({"schema": "histor.resume.v1", "organization": organization, "fault": fault}))
}

/// A state frame of `o`'s scope relaying a resume of `(organization,
/// fault)` signed under `namespace`.
fn resuming(o: &Origin, organization: &str, fault: &str, namespace: &str) -> Value {
    let mut v = state(&o.scope, "send", Value::Null);
    v["resume"] = relay(&statement(organization, fault), namespace);
    v
}

/// One session, unaged, whose state frame is `frame` and in which the
/// sender sends no unit: the hello's one scope.
fn relayed(o: &Origin, frame: &Value) -> Value {
    let mut p = Peer::spawn(o.unaged(&["--stdio"]));
    let hello = p.expect(HELLO);
    p.send(STATE, frame);
    p.expect(NEXT);
    p.expect(BYE);
    p.finish();
    hello["scopes"][0].clone()
}

/// Plants one fault entry for `o`'s scope: its id.
fn planted(o: &Origin) -> String {
    let entry = json!({"organization": "demo", "cause": "ack", "scope": o.scope,
                       "epoch": "1", "at": ago(1), "prior": null});
    fs::create_dir_all(&o.state).unwrap();
    fs::write(o.state.join("faults.json"), canonical(&json!([entry]))).unwrap();
    sha256(&canonical(&entry))
}

/// A forbidden need makes the organization sticky: the hello carries the
/// fault id, status shows the entry, and no unit is offered. A resume
/// naming another fault, another organization, or signed under another
/// namespace changes nothing, nor does one signed rightly that is not the
/// exact canonical shape: an extra key, another schema, or other bytes of
/// the same object. The right one clears the fault for the next run, which
/// sends.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn only_a_resume_of_this_fault_clears_the_organization() {
    let o = Origin::new("resume-org");
    control_verifier(&o);
    let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
    let mut p = o.stdio(&[]);
    p.expect(HELLO);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.record();
    p.send(
        NEED,
        &json!({"ids": [format!("object:{}", "ab".repeat(32))]}),
    );
    assert!(p.next().is_none());
    assert_eq!(p.finish().0, 1);
    let bytes = fs::read(o.state.join("faults.json")).unwrap();
    let entries: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        (entries.len(), &entries[0]["cause"]),
        (1, &json!("request"))
    );
    let fault = sha256(&canonical(&entries[0]));
    let s = status(&o);
    assert_eq!(
        (&s["fault"], &s["faults"][0]["id"]),
        (&json!(fault), &json!(fault))
    );

    let sticky = json!({"code": "replica_refused", "fault": fault});
    for (org, f, ns) in [
        ("demo", "cd".repeat(32), "histor-control"),
        ("other", fault.clone(), "histor-control"),
        ("demo", fault.clone(), "histor-ack"),
    ] {
        let hello = relayed(&o, &resuming(&o, org, &f, ns));
        assert_eq!((&hello["sticky"], &hello["kinds"]), (&sticky, &json!([])));
        assert_eq!(
            fs::read(o.state.join("faults.json")).unwrap(),
            bytes,
            "{org} {ns}"
        );
    }
    let (schema, org) = ("histor.resume.v1", "demo");
    let spaced = format!(
        "{{\"fault\": \"{fault}\", \"organization\": \"{org}\", \"schema\": \"{schema}\"}}\n"
    );
    let shapes = [
        canonical(&json!({"schema": schema, "organization": org, "fault": fault, "x": 1})),
        canonical(&json!({"schema": "histor.resume.v2", "organization": org, "fault": fault})),
        spaced.into_bytes(),
    ];
    for shape in shapes {
        let mut frame = state(&o.scope, "send", Value::Null);
        frame["resume"] = relay(&shape, "histor-control");
        assert_eq!(relayed(&o, &frame)["sticky"], sticky);
        let kept = fs::read(o.state.join("faults.json")).unwrap();
        assert_eq!(kept, bytes, "{}", String::from_utf8_lossy(&shape));
    }
    let hello = relayed(&o, &resuming(&o, "demo", &fault, "histor-control"));
    assert_eq!(
        hello["sticky"], sticky,
        "the session stays as its hello said"
    );
    assert_eq!(o.logged()[0]["code"], "replica_refused");
    assert!(!o.state.join("faults.json").exists(), "cleared");
    assert_eq!(status(&o)["fault"], Value::Null);

    let mut p = o.stdio(&[]);
    let hello = p.expect(HELLO);
    assert_eq!(hello["scopes"][0]["sticky"], Value::Null);
    p.send(STATE, &state(&o.scope, "send", Value::Null));
    p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
    p.expect(NEXT);
    p.expect(BYE);
    assert_eq!(p.finish().0, 0);
}

/// A resume clears the organization's fault but never a scope's own
/// `origin_rewritten` or `replica_home_regressed`, which the hello still
/// carries; with no fault left, a resume is read as nothing.
#[cfg_attr(not(feature = "replica-proof"), test)]
pub fn no_resume_clears_a_scopes_own_code() {
    for code in ["origin_rewritten", "replica_home_regressed"] {
        let o = Origin::new(&format!("resume-{}", &code[..6]));
        control_verifier(&o);
        let r1 = append(&o.vault, &[WORK_A], Some(b"one\n"));
        if code == "origin_rewritten" {
            append(&o.vault, &[WORK_A], Some(b"two\n"));
            failed_run(&o, &[]);
            set_head(&o.vault, &r1);
            failed_run(&o, &[]);
        } else {
            let mut p = o.stdio(&[]);
            p.expect(HELLO);
            p.send(STATE, &state(&o.scope, "send", Value::Null));
            p.unit(&o, &[(1, &r1)], &mut BTreeSet::new());
            p.expect(NEXT);
            p.expect(BYE);
            assert_eq!(p.finish().0, 0);
            quiet(&o, "send", Value::Null);
        }
        let fault = planted(&o);
        let frame = resuming(&o, "demo", &fault, "histor-control");
        let hello = relayed(&o, &frame);
        assert_eq!(hello["sticky"], json!({"code": code, "fault": fault}));
        assert!(!o.state.join("faults.json").exists(), "{code}");
        for _ in 0..2 {
            let hello = relayed(&o, &frame);
            assert_eq!(hello["sticky"], json!({"code": code, "fault": null}));
            assert_eq!(o.logged()[0]["code"], code);
        }
        assert_eq!(status(&o)["sticky"], code);
    }
}
