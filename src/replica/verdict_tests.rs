//! Each offered scope's verdict: home's chain against the offer, and the
//! live epoch's control, exactly its fields and verified by its pinned
//! verifier before home's vault is read. §FS-replica.4 item 3
//! §FS-replica.11 items 1-2

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::enroll::Receiver;
use super::epoch::Control;
use super::frame::Type;
use super::hello::Offered;
use super::layout;
use super::proto::{Code, Head};
use super::receive_tests::{entry, hello, id, offered, pin, row, serve, wire};
use super::state_frame::Verdict;
use super::verdict::judge;
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::store::chain::{self, Draft, Plan};
use crate::store::records::Kind;
use crate::store::testing::TempDir;
use crate::store::vault::{Modes, Vault};
use crate::store::view::{Pins, SessionView};
use crate::store::{canonical, Error, Store};

/// A replica epoch of `scope` holding genesis and `n` declares, and its
/// ids from genesis.
fn vault(tree: &Path, scope: &ScopeId, n: usize) -> (Vault, Vec<RecordId>) {
    let root = layout::vault(tree, scope, 1);
    let v = Vault::create_replica(&root, Modes::REPLICA).unwrap();
    chain::genesis(&v, scope).unwrap();
    let store = Store::open_replica(&root, Modes::REPLICA).unwrap();
    for _ in 0..n {
        chain::append::<Error, _>(&store, |_| Ok(Plan::Append(Draft::new(Kind::Declare)))).unwrap();
    }
    let mut ids: Vec<RecordId> = store
        .chain(&store.head().unwrap())
        .unwrap()
        .into_iter()
        .map(|(i, _)| i)
        .collect();
    ids.reverse();
    (v, ids)
}

/// §FS-replica.4 item 3: the verdict of each offer against home's chain.
#[test]
fn the_verdict_compares_the_offer_with_homes_chain() {
    let t = TempDir::new("receive-verdict");
    let (v, ids) = vault(&t.0, &id('a'), 2);
    let pins = Pins {
        scope: id('a'),
        policies: Default::default(),
        max_record_bytes: 4096,
        max_object_bytes: 4096,
    };
    let view = SessionView::build(&v, pins.clone()).unwrap();
    let at = |seq: u64, r: &RecordId| {
        Some(Head {
            seq,
            head: r.clone(),
        })
    };
    let other = RecordId::from_hex(&"9".repeat(64)).unwrap();
    let head = at(2, &ids[2]);
    for (offer, verdict, fork) in [
        (None, Verdict::Behind, None),
        (at(2, &ids[2]), Verdict::Noop, None),
        (at(1, &ids[1]), Verdict::Behind, None),
        (at(2, &other), Verdict::Diverged, Some(2)),
        (at(1, &other), Verdict::Diverged, Some(1)),
        (at(3, &other), Verdict::Send, None),
    ] {
        assert_eq!(
            judge(Some(&view), offer.as_ref()),
            (verdict, head.clone(), fork),
            "{offer:?}"
        );
    }
    assert_eq!(judge(None, None), (Verdict::Noop, None, None));
    assert_eq!(
        judge(None, at(1, &other).as_ref()),
        (Verdict::Send, None, None)
    );
    let (g, ids) = vault(&t.0, &id('b'), 0);
    let genesis = SessionView::build(
        &g,
        Pins {
            scope: id('b'),
            ..pins
        },
    )
    .unwrap();
    assert_eq!(
        judge(Some(&genesis), None),
        (Verdict::Noop, at(0, &ids[0]), None)
    );
}

/// §FS-replica.4 item 3 §FS-replica.11 item 2: with a control the pinned
/// verifier passes, the verdict comes from the live epoch's vault; another
/// epoch is `epoch_unaccepted` with the control attached; a control that
/// names another epoch, or that its verifier rejects, is invalid; a vault
/// of another scope is `identity_conflict`. Only a `failpoints` build
/// accepts the self-owned control files a test can write.
#[cfg(feature = "failpoints")]
#[test]
fn a_verified_control_lets_home_judge_its_vault() {
    use super::receive::Ended;
    use super::state_frame::State;

    let t = TempDir::new("receive-control");
    let mut rejecting = row('c');
    rejecting.control_verifier = pin("/bin/false");
    let e = entry(
        &t.0,
        vec![row('a'), row('b'), rejecting, row('d'), row('e')],
    );
    let control = |c: char, epoch: u64| place(&e, c, epoch);
    control('a', 1);
    control('b', 2);
    control('c', 1);
    control('d', 1);
    let e_control = control('e', 1);
    let (_, ids) = vault(&e.tree, &id('a'), 2);
    vault(&e.tree, &id('f'), 0);
    fs::rename(
        layout::vault(&e.tree, &id('f'), 1),
        layout::vault(&e.tree, &id('d'), 1),
    )
    .unwrap();
    let mut later = offered(id('e'), None, &[]);
    later.epoch = 2;
    let offer = Some(Head {
        seq: 1,
        head: ids[1].clone(),
    });
    let h = hello(vec![
        offered(id('a'), offer, &[Kind::Declare]),
        offered(id('b'), None, &[]),
        offered(id('c'), None, &[]),
        offered(id('d'), None, &[]),
        later,
    ]);
    let (got, states, _) = serve(&e, &wire(&[(Type::Hello, h)]));
    assert_eq!(got.map(|s| s.ended), Ok(Ended::EndOfInput));
    let code = |s: &State| s.code.map(Code::as_str);
    assert_eq!(
        (states[0].verdict, code(&states[0])),
        (Verdict::Behind, None)
    );
    assert_eq!(
        states[0].head,
        Some(Head {
            seq: 2,
            head: ids[2].clone()
        })
    );
    assert_eq!(code(&states[1]), Some("epoch_control_invalid"));
    assert_eq!(code(&states[2]), Some("epoch_control_invalid"));
    assert_eq!(code(&states[3]), Some("identity_conflict"));
    assert_eq!(
        (code(&states[4]), states[4].epoch),
        (Some("epoch_unaccepted"), Some(1))
    );
    let relayed = states[4].control.as_ref().unwrap();
    assert_eq!(
        (relayed.statement.as_slice(), relayed.sig.as_slice()),
        (e_control.as_slice(), &b"sig"[..])
    );
    assert!(states[..4].iter().all(|s| s.control.is_none()));
}

/// Places epoch 1's control of `c`, naming `epoch`, and its signature,
/// each 0444, and returns the record's bytes.
pub(super) fn place(e: &Receiver, c: char, epoch: u64) -> Vec<u8> {
    let path = layout::control_epoch(&e.control, &id(c), 1);
    let rec = Control {
        scope: id(c),
        epoch,
        endpoint: "demo.e1".into(),
        ..control(1)
    };
    for (p, bytes) in [
        (path.clone(), canonical::to_bytes(&rec.to_value()).unwrap()),
        (layout::sig(&path), b"sig".to_vec()),
    ] {
        fs::write(&p, bytes).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o444)).unwrap();
    }
    fs::read(path).unwrap()
}

/// §FS-replica.4 item 3: the first refusal in the order is the code. An
/// unenrolled scope is `scope_forbidden` with a null epoch whatever kinds it
/// declares, and a scope whose control is missing or rejected is
/// `epoch_control_invalid` before its epoch is compared, with no control
/// relayed. In a default build the self-owned control is refused by the
/// guard instead of its verifier, and the code is the same.
#[test]
fn a_control_is_judged_before_the_epoch_it_binds() {
    let t = TempDir::new("verdict-order");
    let mut rejecting = row('c');
    rejecting.control_verifier = pin("/bin/false");
    let e = entry(&t.0, vec![row('b'), rejecting]);
    place(&e, 'c', 1);
    let at = |c: char, epoch: u64, kinds: &[Kind]| Offered {
        epoch,
        ..offered(id(c), None, kinds)
    };
    let h = hello(vec![
        at('a', 1, &[Kind::Observe]),
        at('b', 2, &[]),
        at('c', 2, &[]),
    ]);
    let (_, states, refused) = serve(&e, &wire(&[(Type::Hello, h)]));
    assert_eq!(refused, None);
    let got: Vec<_> = states
        .iter()
        .map(|s| (s.epoch, s.code.map(Code::as_str), s.control.is_some()))
        .collect();
    assert_eq!(
        got,
        vec![
            (None, Some("scope_forbidden"), false),
            (Some(1), Some("epoch_control_invalid"), false),
            (Some(1), Some("epoch_control_invalid"), false),
        ]
    );
}

/// The paths, modes and bytes under `dir`, symlinks unfollowed.
#[cfg(feature = "failpoints")]
fn listing(dir: &Path) -> Vec<(std::path::PathBuf, u32, Vec<u8>)> {
    use std::os::unix::fs::MetadataExt;
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let meta = fs::symlink_metadata(entry.path()).unwrap();
        let bytes = if meta.is_file() {
            fs::read(entry.path()).unwrap()
        } else {
            vec![]
        };
        out.push((entry.path(), meta.mode(), bytes));
        if meta.is_dir() {
            out.extend(listing(&entry.path()));
        }
    }
    out.sort();
    out
}

/// §FS-replica.4 item 3 §FS-replica.6 item 7: an epoch vault created
/// before its genesis was admitted, as a crash after
/// `epoch.after_vault_create` leaves it, has no `HEAD`: home's head is null,
/// so a null offer is `noop` and any other `send`, from genesis, and the
/// vault is left as it was.
#[cfg(feature = "failpoints")]
#[test]
fn a_vault_with_no_genesis_yet_is_sent_from_genesis() {
    let t = TempDir::new("verdict-genesisless");
    let e = entry(&t.0, vec![row('a')]);
    place(&e, 'a', 1);
    let root = layout::vault(&e.tree, &id('a'), 1);
    Vault::create_replica(&root, Modes::REPLICA).unwrap();
    let before = listing(&root);
    let offer = Head {
        seq: 3,
        head: RecordId::from_hex(&"9".repeat(64)).unwrap(),
    };
    for (o, verdict) in [(None, Verdict::Noop), (Some(offer), Verdict::Send)] {
        let h = hello(vec![offered(id('a'), o, &[Kind::Declare])]);
        let (_, states, _) = serve(&e, &wire(&[(Type::Hello, h)]));
        assert_eq!(
            (states[0].verdict, states[0].code, &states[0].head),
            (verdict, None, &None)
        );
    }
    assert_eq!(listing(&root), before);
}

fn control(epoch: u64) -> Control {
    Control {
        scope: ScopeId::from_hex(&"a".repeat(32)).unwrap(),
        old_epoch: None,
        old_head: None,
        receipted: None,
        corrected: None,
        epoch,
        endpoint: "demo-m1.e1".into(),
        rejected: Default::default(),
        carried: Default::default(),
    }
}

/// §FS-replica.11 item 1: a control record decodes exactly, and epoch 1's
/// names nothing before it.
#[test]
fn a_control_record_is_exactly_its_fields() {
    let bytes = |c: &Control| canonical::to_bytes(&c.to_value()).unwrap();
    let first = control(1);
    assert_eq!(Control::from_bytes(&bytes(&first)), Ok(first.clone()));
    let head = Head {
        seq: 9,
        head: RecordId::from_hex(&"b".repeat(64)).unwrap(),
    };
    let second = Control {
        old_epoch: Some(1),
        old_head: Some(head.clone()),
        receipted: Some(head.clone()),
        corrected: Some(head),
        carried: [ObjectId::from_hex(&"c".repeat(64)).unwrap()].into(),
        ..control(2)
    };
    assert_eq!(Control::from_bytes(&bytes(&second)), Ok(second.clone()));
    assert!(Control::from_bytes(&bytes(&Control { epoch: 1, ..second })).is_err());
    let mut v = first.to_value();
    v["endpoint"] = "a/b".into();
    assert!(Control::from_bytes(&canonical::to_bytes(&v).unwrap()).is_err());
    let mut v = first.to_value();
    v["schema"] = "histor.witness.v1".into();
    assert!(Control::from_bytes(&canonical::to_bytes(&v).unwrap()).is_err());
    let mut v = first.to_value();
    v["carried"] = serde_json::json!([
        format!("object:{}", "d".repeat(64)),
        format!("object:{}", "c".repeat(64))
    ]);
    v["epoch"] = "2".into();
    assert!(
        Control::from_bytes(&canonical::to_bytes(&v).unwrap()).is_err(),
        "unsorted"
    );
    assert!(Control::from_bytes(b"{}").is_err());
}
