//! Each record's checks and the unit's coverage and tree closure, through
//! `chain::admit`. §FS-replica.6 items 1 and 2

use super::*;

/// §FS-replica.6 item 6: a fast-forward unit of two records is one append;
/// `HEAD`, the view and the derived files move to its last record.
#[test]
fn a_fast_forward_unit_moves_head_to_its_last_record() {
    let mut h = home("admit-ff");
    let g = h.tip();
    let r1 = capture(&g, b"one", &[]);
    let r2 = capture(&tip(&r1), b"two", &[]);
    let unit = h.unit(&[&r1, &r2], &[POLICY, b"one", b"two"]);
    let a = h.admit(&unit).unwrap();
    let (id1, id2) = (tip(&r1).0, tip(&r2).0);
    assert_eq!(
        a,
        Appended {
            record: id2.clone(),
            new: true,
            unsynced: None,
        }
    );
    assert_eq!(h.store.head().unwrap(), id2);
    assert_eq!((h.view.head(), h.view.at(1)), (&id2, Some(&id1)));
    assert_eq!(h.store.chain(&id2).unwrap().len(), 3);
    for b in [POLICY, b"one", b"two"] {
        assert!(objects::check(&h.store.vault, &objects::hash(b)).is_ok());
    }
    let index = fs::read_to_string(h.store.vault.index().join("head")).unwrap();
    assert_eq!(index, format!("{id2}\n"));
    assert!(h.tmp_is_empty());
}

/// §FS-replica.6 item 1: a session checks each record as it arrives, before
/// any need, against the view and the unit's earlier records; what an
/// earlier record of the unit erases is withheld for the later ones.
#[test]
fn records_are_checked_as_they_arrive() {
    let h = home("admit-arrive");
    let secret = objects::hash(b"secret");
    let c = capture(&h.tip(), b"body", &[&secret]);
    let i = erasure(&tip(&c), &[&secret], None);
    let mut check = UnitCheck::new(&h.view);
    assert_eq!(check.push(c.encode().1).unwrap().id, tip(&c).0);
    assert!(!check.withheld(&secret));
    check.push(i.encode().1).unwrap();
    assert!(check.withheld(&secret) && !h.view.withheld(&secret));
    let err = check
        .push(capture(&tip(&c), b"x", &[]).encode().1)
        .unwrap_err();
    assert_eq!(err.code, "sequence_invalid");
    assert_eq!(check.records().len(), 2);
    assert_eq!(h.view.pins().scope, scope());
}

/// §FS-replica.6 item 1 steps 6 and 7: a record with a wrong parent, a
/// wrong `seq` or another scope is refused, and the vault is unchanged.
#[test]
fn a_wrong_parent_seq_or_scope_writes_nothing() {
    let mut h = home("admit-wrong");
    let g = h.tip();
    let before = h.files();
    let other = (RecordId::from_hex(&"e".repeat(64)).unwrap(), 0);
    let mut skipped = capture(&g, b"one", &[]);
    skipped.seq = 2;
    let mut foreign = capture(&g, b"one", &[]);
    foreign.scope = ScopeId::from_hex(&"6".repeat(32)).unwrap();
    for (r, want) in [
        (capture(&other, b"one", &[]), "sequence_invalid"),
        (skipped, "sequence_invalid"),
        (foreign, "scope_mismatch"),
    ] {
        let unit = h.unit(&[&r], &[POLICY, b"one"]);
        assert_eq!(code(h.admit(&unit)), want);
        assert_eq!(h.files(), before, "{want} wrote nothing");
        assert_eq!(h.store.head().unwrap(), g.0);
    }
}

/// §FS-replica.5 item 1 §FS-replica.6 item 6 step 4: a capture, the intent
/// erasing one of its objects and the complete commit as one unit with
/// that object `gone`; `HEAD` ends at the complete and the bytes never
/// arrive. A missing object no erasure withholds, and a `gone` one, are
/// `bytes_missing`, and a withheld buffer is `erased`.
#[test]
fn a_unit_with_its_erasure_is_admitted_without_the_erased_bytes() {
    let mut h = home("admit-erase");
    let secret = objects::hash(b"secret");
    let c = capture(&h.tip(), b"body", &[&secret]);
    let i = erasure(&tip(&c), &[&secret], None);
    let e = erasure(&tip(&i), &[&secret], Some(tip(&i).0));
    let mut unit = h.unit(&[&c, &i, &e], &[POLICY, b"body"]);
    unit.gone.insert(secret.clone());
    let a = h.admit(&unit).unwrap();
    assert_eq!(a.record, tip(&e).0);
    assert_eq!(h.store.head().unwrap(), tip(&e).0);
    assert!(!objects::held(&h.store.vault, &secret));
    assert!(h.view.withheld(&secret));

    let before = h.files();
    let other = objects::hash(b"never sent");
    let missing = capture(&tip(&e), b"next", &[&other]);
    let unit = h.unit(&[&missing], &[b"next"]);
    assert_eq!(code(h.admit(&unit)), "bytes_missing");
    let mut gone = h.unit(&[&missing], &[b"next"]);
    gone.gone.insert(other.clone());
    assert_eq!(
        code(h.admit(&gone)),
        "bytes_missing",
        "gone without an erasure"
    );
    let again = capture(&tip(&e), b"next", &[&secret]);
    let unit = h.unit(&[&again], &[b"next", b"secret"]);
    assert_eq!(code(h.admit(&unit)), "erased");
    assert_eq!(h.files(), before);
    assert!(h.tmp_is_empty());
}

/// §FS-replica.6 items 1 and 2: the checks in their order, and D-8's kind
/// rules, each refused with its code.
#[test]
fn records_are_refused_by_their_checks_and_kind_rules() {
    let mut h = home("admit-kinds");
    let g = h.tip();
    let unpinned = objects::hash(b"another policy");
    let mut null_capture = capture(&g, b"one", &[]);
    null_capture.policy = None;
    let mut unpinned_capture = capture(&g, b"one", &[&unpinned]);
    unpinned_capture.policy = Some(unpinned.clone());
    let mut declare = after(&g, Kind::Declare);
    declare.policy = Some(policy());
    declare.objects = vec![policy()];
    let observe = after(&g, Kind::Observe);
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (null_capture.encode().1, "record_invalid"),
        (unpinned_capture.encode().1, "policy_unpinned"),
        (declare.encode().1, "record_invalid"),
        (observe.encode().1, "protocol_unsupported"),
        (after(&g, Kind::Bind).encode().1, "record_invalid"),
        (Record::genesis(scope()).encode().1, "sequence_invalid"),
        (b"{\"a\": 1}\n".to_vec(), "record_noncanonical"),
    ];
    let before = h.files();
    for (bytes, want) in cases {
        let unit = Unit {
            records: vec![bytes],
            buffers: vec![h.buffer(POLICY), h.buffer(b"one")],
            gone: BTreeSet::new(),
        };
        let err = chain::admit(&h.store, &mut h.view, &unit, LIMIT).unwrap_err();
        assert_eq!(err.code, want, "{}", err.detail);
        if want == "policy_unpinned" {
            assert!(err.detail.ends_with(&unpinned.to_string()));
        }
    }
    let mut v2 = after(&g, Kind::Declare).to_value();
    v2["schema"] = "histor.record.v2".into();
    let unit = Unit {
        records: vec![crate::store::canonical::to_bytes(&v2).unwrap()],
        ..Unit::default()
    };
    assert_eq!(code(h.admit(&unit)), "protocol_unsupported");

    // An erase-complete whose reason differs from its intent's, or that
    // names no intent of the chain.
    let i = erasure(&g, &[&policy()], None);
    let mut e = erasure(&tip(&i), &[&policy()], Some(tip(&i).0));
    e.erasure.as_mut().unwrap().reason_code = "secret_exposure".into();
    let unit = h.unit(&[&i, &e], &[]);
    assert_eq!(code(h.admit(&unit)), "record_invalid");
    let stray = erasure(&g, &[&policy()], Some(other_id()));
    let unit = h.unit(&[&stray], &[]);
    assert_eq!(code(h.admit(&unit)), "record_invalid");
    assert_eq!(h.files(), before);

    // A record past the session's limit, named as the typed limit.
    let small = Pins {
        max_record_bytes: 16,
        ..pins(scope())
    };
    let mut view = SessionView::build(&h.store.vault, small).unwrap();
    let unit = h.unit(&[&capture(&g, b"one", &[])], &[POLICY, b"one"]);
    let err = chain::admit(&h.store, &mut view, &unit, LIMIT).unwrap_err();
    assert_eq!(
        (err.code, err.detail.as_str()),
        ("unit_too_large", "record")
    );
}

fn other_id() -> RecordId {
    RecordId::from_hex(&"e".repeat(64)).unwrap()
}

/// A tree of one file entry naming `object`.
fn tree_of(object: &[u8]) -> Vec<u8> {
    let t = Tree::new(vec![Entry {
        path: b"f".to_vec(),
        kind: "file".into(),
        mode: Mode::File,
        object: Some(objects::hash(object)),
        bytes: object.len() as u64,
    }])
    .unwrap();
    crate::store::canonical::to_bytes(&t.to_value()).unwrap()
}

/// §FS-replica.6 item 6 step 5 §FS-records.4: a tree entry its record's
/// `objects` lacks is `record_invalid`, whether the tree arrives in a
/// buffer or the vault already holds it.
#[test]
fn a_tree_entry_missing_from_objects_is_record_invalid() {
    let mut h = home("admit-tree");
    let g = h.tip();
    let tree = tree_of(b"entry");
    let tree_id = objects::hash(&tree);
    let mut open = capture(&g, b"body", &[&tree_id]);
    open.tree = Some(tree_id.clone());
    let unit = h.unit(&[&open], &[POLICY, &tree, b"body"]);
    assert_eq!(code(h.admit(&unit)), "record_invalid");
    assert!(h.tmp_is_empty());

    let entry = objects::hash(b"entry");
    let mut closed = capture(&g, b"body", &[&tree_id, &entry]);
    closed.tree = Some(tree_id.clone());
    let unit = h.unit(&[&closed], &[POLICY, &tree, b"body", b"entry"]);
    h.admit(&unit).unwrap();
    // The vault holds the tree now: closure reads it from there.
    let mut held = capture(&tip(&closed), b"later", &[&tree_id]);
    held.tree = Some(tree_id);
    let unit = h.unit(&[&held], &[b"later"]);
    assert_eq!(code(h.admit(&unit)), "record_invalid");
}
