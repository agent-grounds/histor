//! The payloads, decoded strictly: the hello judged for its protocol
//! first, and every other frame held to exactly its fields.
//! §FS-replica.4 items 1-3 and 6

use serde_json::{json, Value};

use super::hello::{ControlDigest, Hello, KindName, Refusal};
use super::proto::{
    is_empty, Code, Detail, Head, Limit, Malformed, Need, Object, Refused, MAX_IDS,
};
use super::state_frame::{base64, Relayed, State, Verdict, MAX_RELAYED, STATEMENT_CAP};
use crate::model::ids::{RecordId, ScopeId};
use crate::store::canonical;
use crate::store::records::Kind;

fn hello_value() -> Value {
    json!({
        "schema": "histor.replica.v1", "protocol": 1, "histor": "0.1.0",
        "record_schema": "histor.record.v1", "max_record_bytes": "1048576",
        "scopes": [{"scope": "0123456789abcdef0123456789abcdef", "epoch": "1", "control": null,
                    "origin": null, "offer": null, "sticky": null,
                    "kinds": ["capture", "zz-new"]}],
        "acked": [],
    })
}

fn hello(v: &Value) -> Result<Hello, Refusal> {
    Hello::decode(&canonical::to_bytes(v).unwrap())
}

/// §FS-replica.4 items 2 and 6: another protocol is unsupported whatever
/// else it holds; a version 1 hello decodes strictly, keeping an unknown
/// kind by its form only.
#[test]
fn a_hello_is_version_one_and_strict() {
    let h = hello(&hello_value()).unwrap();
    assert_eq!(
        h.scopes[0]
            .kinds
            .iter()
            .map(KindName::kind)
            .collect::<Vec<_>>(),
        vec![Some(Kind::Capture), None]
    );
    let mut named = hello_value();
    named["scopes"][0]["control"] = json!("c".repeat(64));
    assert_eq!(
        (
            h.scopes[0].control.clone(),
            hello(&named).unwrap().scopes[0].control.clone()
        ),
        (None, ControlDigest::from_hex(&"c".repeat(64)))
    );
    let unsupported = |k: &str, x: Value| {
        let mut v = hello_value();
        v[k] = x;
        v["extra"] = json!("field");
        hello(&v)
    };
    assert_eq!(unsupported("protocol", json!(2)), Err(Refusal::Unsupported));
    assert_eq!(
        unsupported("schema", json!("histor.replica.v2")),
        Err(Refusal::Unsupported)
    );
    assert_eq!(
        unsupported("record_schema", json!("histor.record.v2")),
        Err(Refusal::Unsupported)
    );
    let malformed = |f: &dyn Fn(&mut Value)| {
        let mut v = hello_value();
        f(&mut v);
        assert!(matches!(hello(&v), Err(Refusal::Malformed(_))), "{v}");
    };
    malformed(&|v| v["name"] = json!("work"));
    malformed(&|v| v["histor"] = json!("Version 1"));
    malformed(&|v| v["max_record_bytes"] = json!("01"));
    malformed(&|v| v["scopes"][0]["epoch"] = json!("0"));
    malformed(&|v| v["scopes"][0]["control"] = json!("A".repeat(64)));
    malformed(&|v| v["scopes"][0]["control"] = json!("a".repeat(63)));
    malformed(&|v| v["scopes"][0]["kinds"] = json!(["zz", "capture"]));
    malformed(&|v| v["scopes"][0]["kinds"] = json!(["Capture"]));
    malformed(&|v| v["scopes"][0]["offer"] = json!({"seq": "1", "head": "a".repeat(64)}));
    malformed(&|v| v["scopes"][0]["sticky"] = json!({"code": "Free text!", "fault": null}));
    malformed(&|v| {
        let s = v["scopes"][0].clone();
        v["scopes"] = json!([s.clone(), s]);
    });
    malformed(&|v| v["scopes"] = json!(vec![json!(null); 257]));
    let ack = json!({"scope": "a".repeat(32), "epoch": "1", "intent": format!("record:{}", "b".repeat(64))});
    malformed(&|v| v["acked"] = json!(vec![ack.clone(); 1025]));
    let mut acked = hello_value();
    acked["acked"] = json!(vec![ack.clone(); 1024]);
    assert_eq!(hello(&acked).map(|h| h.acked.len()), Ok(1024));
    // A scope's kinds have no count but the hello's cap. §FS-replica.4 item 2
    let mut kinds = hello_value();
    let many: Vec<String> = (0..300u32)
        .map(|n| {
            format!(
                "k-{}{}",
                (b'a' + (n / 26) as u8) as char,
                (b'a' + (n % 26) as u8) as char
            )
        })
        .collect();
    kinds["scopes"][0]["kinds"] = json!(many);
    assert_eq!(hello(&kinds).map(|h| h.scopes[0].kinds.len()), Ok(300));
    let unknown = Code::from_value(&json!("a_code_from_later")).unwrap();
    assert_eq!(
        (unknown, unknown.as_str()),
        (Code::Unknown, "replica_refused")
    );
    assert!(matches!(
        Hello::decode(b"{\"protocol\": 1}"),
        Err(Refusal::Malformed(_))
    ));
}

/// §FS-replica.4 items 1 and 3: every frame refuses a field it does not
/// have, unsorted or too many ids, and a state whose fields do not fit its
/// verdict; relayed bytes are padded base64 within their caps.
#[test]
fn payloads_refuse_what_their_frame_does_not_carry() {
    let id = |c: char| format!("object:{}", c.to_string().repeat(64));
    assert!(Need::from_value(&json!({"ids": [id('a'), id('b')]})).is_ok());
    assert!(Need::from_value(&json!({"ids": [id('b'), id('a')]})).is_err());
    assert!(Need::from_value(&json!({"ids": [id('a'), id('a')]})).is_err());
    let many: Vec<Value> = (0..=MAX_IDS)
        .map(|n| json!(format!("object:{:064x}", n)))
        .collect();
    assert!(Need::from_value(&json!({ "ids": many })).is_err());
    assert!(Object::header(&json!({"id": id('a'), "size": "1", "x": 1})).is_err());
    assert!(
        Object::gone(&json!({"id": "a".repeat(64)})).is_err(),
        "an untyped id"
    );
    assert!(is_empty(&json!({"x": 1})).is_err());
    assert_eq!(
        Detail::from_value(&json!({"limit": "unit"})),
        Ok(Detail::Limit(Limit::Unit))
    );
    assert!(Detail::from_value(&json!({"limit": "unit", "record": null})).is_err());
    assert!(Detail::from_value(&json!({"message": "free text"})).is_err());
    let r =
        Refused::from_value(&json!({"scope": null, "code": "protocol_violation", "detail": null}))
            .unwrap();
    assert_eq!(r, Refused::session("protocol_violation"));
    let s = State {
        scope: ScopeId::from_hex(&"a".repeat(32)).unwrap(),
        epoch: Some(1),
        verdict: Verdict::Noop,
        code: None,
        head: Some(Head {
            seq: 4,
            head: RecordId::from_hex(&"b".repeat(64)).unwrap(),
        }),
        fork_seq: None,
        max_record_bytes: 1,
        max_object_bytes: 2,
        session_bytes: 3,
        repair: true,
        acks: vec![],
        resume: Some(Relayed {
            statement: b"resume".to_vec(),
            sig: b"sig".to_vec(),
        }),
        control: None,
    };
    assert!(State::from_value(&s.to_value()).is_ok());
    let relayed = s.resume.clone();
    let refusal = |code: &'static str| State {
        verdict: Verdict::Refused,
        code: Some(Code::of(code)),
        head: None,
        ..s.clone()
    };
    let unaccepted = State {
        control: relayed.clone(),
        ..refusal("epoch_unaccepted")
    };
    let forbidden = State {
        epoch: None,
        ..refusal("scope_forbidden")
    };
    for good in [&unaccepted, &forbidden, &refusal("home_suspended")] {
        assert_eq!(State::from_value(&good.to_value()).as_ref(), Ok(good));
    }
    for bad in [
        State {
            code: Some(Code::of("scope_forbidden")),
            ..s.clone()
        },
        State {
            fork_seq: Some(3),
            ..s.clone()
        },
        State {
            epoch: None,
            ..s.clone()
        },
        State {
            control: relayed.clone(),
            ..s.clone()
        },
        State {
            verdict: Verdict::Behind,
            head: None,
            ..s.clone()
        },
        State {
            head: s.head.clone(),
            ..refusal("home_suspended")
        },
        State {
            epoch: None,
            ..refusal("home_suspended")
        },
        State {
            epoch: Some(1),
            ..forbidden.clone()
        },
        State {
            control: relayed.clone(),
            ..refusal("epoch_control_invalid")
        },
        refusal("epoch_unaccepted"),
        State {
            acks: relayed.clone().into_iter().collect(),
            ..unaccepted.clone()
        },
    ] {
        assert_eq!(
            State::from_value(&bad.to_value()),
            Err(Malformed("fields that do not fit the verdict"))
        );
    }
    let mut v = s.to_value();
    v["acks"] = json!(vec![json!({"statement": "", "sig": ""}); MAX_RELAYED + 1]);
    assert!(State::from_value(&v).is_err());
    let relayed = |st: &str| Relayed::from_value(&json!({"statement": st, "sig": ""}));
    assert_eq!(relayed("aGk=").unwrap().statement, b"hi");
    assert!(relayed("aGk").is_err() && relayed("aGk==").is_err() && relayed("aG=k").is_err());
    let over = base64(&vec![0; STATEMENT_CAP + 1]);
    assert!(relayed(&over).is_err());
}
