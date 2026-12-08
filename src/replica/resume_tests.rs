//! The organization's fault entries as `faults.json` holds them: each names
//! the one before as its `prior`, the last is the organization's fault, a
//! fault already recorded for its cause, scope and epoch adds none, and a
//! file whose entries do not chain, or that holds none, is refused rather
//! than read as no fault. §FS-replica.13 item 6 §FS-replica.9 item 6

use std::fs;

use super::guard::Process;
use super::resume::{Cause, Faults};
use super::state::StateDir;
use crate::model::ids::ScopeId;
use crate::store::testing::TempDir;

const AT: &str = "2026-01-01T00:00:00.000000Z";

fn scope(c: char) -> ScopeId {
    ScopeId::from_hex(&c.to_string().repeat(32)).unwrap()
}

#[test]
fn a_fault_names_the_one_before_and_a_repeat_adds_none() {
    let t = TempDir::new("faults-chain");
    let dir = StateDir::open(&t.0.join("state"), &Process::current()).unwrap();
    let mut f = Faults::read(&dir).unwrap();
    assert_eq!((f.0.len(), f.sticky()), (0, None));
    let (a, b) = (scope('a'), scope('b'));
    f.add(&dir, "demo", (Cause::Request, &a, 1), AT).unwrap();
    let first = f.0[0].id();
    assert_eq!(f.0[0].prior, None);
    f.add(&dir, "demo", (Cause::Request, &a, 1), AT).unwrap();
    assert_eq!(f.0.len(), 1, "the same cause, scope and epoch");
    f.add(&dir, "demo", (Cause::Control, &b, 1), AT).unwrap();
    assert_eq!(f.0[1].prior, Some(first.clone()));
    let last = f.0[1].id();
    assert_eq!(f.sticky(), Some(("epoch_control_invalid", last)));
    assert_eq!(Faults::read(&dir).unwrap(), f, "read back as written");
}

#[test]
fn faults_that_do_not_chain_or_hold_none_are_refused() {
    let t = TempDir::new("faults-refused");
    let dir = StateDir::open(&t.0.join("state"), &Process::current()).unwrap();
    let mut f = Faults::default();
    f.add(&dir, "demo", (Cause::Ack, &scope('a'), 1), AT)
        .unwrap();
    f.add(&dir, "demo", (Cause::Request, &scope('b'), 1), AT)
        .unwrap();
    let file = t.0.join("state").join("faults.json");
    let whole = fs::read(&file).unwrap();
    let text = String::from_utf8(whole.clone()).unwrap();
    let first = f.0[0].id().hex().to_string();
    for bad in [
        text.replace(&first, &"e".repeat(64)),
        text.replacen("\"prior\":null", &format!("\"prior\":\"{first}\""), 1),
        "[]\n".to_string(),
    ] {
        fs::write(&file, &bad).unwrap();
        assert_eq!(Faults::read(&dir), Err(()), "{bad}");
    }
    fs::write(&file, &whole).unwrap();
    assert_eq!(Faults::read(&dir).unwrap(), f);
}
