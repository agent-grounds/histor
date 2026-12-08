//! The enrollment's keys, limits and rows. §FS-replica.2

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::enroll::{load, parse, Invalid, CAP, DEFAULT_PATH};
use super::guard::Process;
use crate::model::ids::{ObjectId, ScopeId};
use crate::store::testing::TempDir;

const ENTRY: &str = r#"schema = "histor.home.v1"

[[receiver]]
user = "replica-m1-demo"
uid = 2001
organization = "demo"
tree = "/srv/replica/demo/m1"
incoming = "/srv/replica-incoming/demo/m1"
control = "/srv/replica-control/demo/m1"
session_lock = "/run/lock/replica-demo-m1.lock"
retired = false
max_object_bytes = 268435456
max_record_bytes = 1048576
session_bytes = 4294967296
day_bytes = 8589934592
day_records = 100000

[[receiver.scope]]
id = "0123456789abcdef0123456789abcdef"
policies = ["1111111111111111111111111111111111111111111111111111111111111111"]
epoch = 2
frozen = [1]
control_verifier = "/usr/local/libexec/demo-control-verify@sha256:2222222222222222222222222222222222222222222222222222222222222222"
"#;

/// §FS-replica.2 items 3-5: the synthetic entry reads as written, and a
/// retired entry owns no connection.
#[test]
fn the_synthetic_enrollment_reads() {
    let e = parse(ENTRY).unwrap();
    let r = e.receiver(Some(2001)).unwrap();
    assert_eq!(
        (r.user.as_str(), r.organization.as_str()),
        ("replica-m1-demo", "demo")
    );
    assert_eq!(r.limits.max_record_bytes, 1 << 20);
    assert_eq!(r.limits.session_bytes, 4294967296);
    assert!(!r.allow_same_device);
    let id = ScopeId::from_hex("0123456789abcdef0123456789abcdef").unwrap();
    let row = r.row(&id).unwrap();
    assert_eq!(
        (row.epoch, row.frozen.iter().copied().collect::<Vec<_>>()),
        (2, vec![1])
    );
    assert!(row
        .policies
        .contains(&ObjectId::from_hex(&"1".repeat(64)).unwrap()));
    assert!(e.receiver(Some(2002)).is_none() && e.receiver(None).is_none());
    let retired = parse(&ENTRY.replace("retired = false", "retired = true")).unwrap();
    assert!(retired.receiver(Some(2001)).is_none());
}

/// §FS-replica.2 items 1, 3 and 4: a missing or unknown key, a value of
/// the wrong form, a repeated uid or scope id each make it invalid.
#[test]
fn an_enrollment_missing_a_limit_or_naming_an_unknown_key_is_invalid() {
    let invalid = |text: String| parse(&text).map(drop);
    assert!(invalid(ENTRY.replace("max_record_bytes = 1048576\n", "")).is_err());
    assert!(invalid(ENTRY.replace("retired = false", "retired = false\nnote = \"x\"")).is_err());
    assert!(invalid(ENTRY.replace("frozen = [1]\n", "")).is_err());
    assert!(invalid(ENTRY.replace("frozen = [1]", "frozen = [1]\nname = \"work\"")).is_err());
    assert!(invalid(ENTRY.replace("histor.home.v1", "histor.home.v2")).is_err());
    assert!(invalid(ENTRY.replace("day_records = 100000", "day_records = 0")).is_err());
    assert!(invalid(ENTRY.replace("uid = 2001", "uid = 4294967296")).is_err());
    assert!(invalid(ENTRY.replace("uid = 2001", "uid = \"2001\"")).is_err());
    assert!(invalid(ENTRY.replace("\"demo\"", "\"Demo\"")).is_err());
    assert!(invalid(ENTRY.replace("replica-m1-demo\"", "replica m1\"")).is_err());
    assert!(invalid(ENTRY.replace("/srv/replica/demo/m1", "srv/replica")).is_err());
    assert!(invalid(ENTRY.replace(
        "\"0123456789abcdef0123456789abcdef\"",
        "\"0123456789abcdef\""
    ))
    .is_err());
    assert!(invalid(ENTRY.replace("\"1111", "\"object:1111")).is_err());
    assert!(invalid(ENTRY.replace("epoch = 2", "epoch = 0")).is_err());
    assert!(invalid(ENTRY.replace("frozen = [1]", "frozen = [2]")).is_err());
    assert!(invalid(ENTRY.replace("frozen = [1]", "frozen = [1, 1]")).is_err());
    assert!(invalid(ENTRY.replace("@sha256:2222", "@sha256:22")).is_err());
    assert_eq!(
        parse("schema = [").map(drop),
        Err(Invalid("it is not TOML"))
    );
    let second = ENTRY.split_once("[[receiver]]").unwrap().1;
    assert_eq!(
        parse(&format!("{ENTRY}\n[[receiver]]{second}")).map(drop),
        Err(Invalid("two entries name one uid"))
    );
    let row = ENTRY.split_once("[[receiver.scope]]").unwrap().1;
    assert_eq!(
        parse(&format!("{ENTRY}\n[[receiver.scope]]{row}")).map(drop),
        Err(Invalid("two rows of one entry name one scope id"))
    );
    let other = second
        .replace("2001", "2002")
        .replace("0123456789abcdef0123456789abcdef", &"f".repeat(32));
    assert!(parse(&format!("{ENTRY}\n[[receiver]]{other}")).is_ok());
}

/// §FS-replica.3 item 3: only a `failpoints` test build accepts
/// `allow_same_device = true`.
#[test]
fn only_a_test_build_lifts_the_device_check() {
    let same = ENTRY.replace(
        "retired = false",
        "retired = false\nallow_same_device = true",
    );
    match cfg!(feature = "failpoints") {
        true => assert!(parse(&same).unwrap().receivers[0].allow_same_device),
        false => assert!(parse(&same).is_err()),
    }
    let off = ENTRY.replace(
        "retired = false",
        "retired = false\nallow_same_device = false",
    );
    assert!(parse(&off).is_ok());
}

/// §FS-replica.2 items 1-2: `load` reads through the file guard: a file
/// it may write never, a self-owned one only read-only and only in a
/// `failpoints` build, and none past its cap.
#[test]
fn load_reads_only_what_the_guard_passes() {
    let t = TempDir::new("enroll-load");
    let p = Process::current();
    let path = t.0.join("home.toml");
    fs::write(&path, ENTRY).unwrap();
    assert!(load(&path, &p).is_err(), "writable");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    assert_eq!(load(&path, &p).is_ok(), cfg!(feature = "failpoints"));
    let big = t.0.join("big.toml");
    fs::write(&big, format!("{ENTRY}{}", "#".repeat(CAP as usize))).unwrap();
    fs::set_permissions(&big, fs::Permissions::from_mode(0o444)).unwrap();
    assert!(load(&big, &p).is_err(), "past the cap");
    assert!(load(&t.0.join("absent.toml"), &p).is_err());
    assert_eq!(DEFAULT_PATH, "/etc/histor/home.toml");
}
