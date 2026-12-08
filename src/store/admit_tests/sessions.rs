//! The session's view across units and rebuilds, and the refusals each of
//! its checks owes: erasures an earlier session committed, trees read once,
//! the carried set and the rejected suffix. §FS-replica.6 items 1, 6 and 7

use super::*;

/// §FS-replica.6 item 7: a view built from a chain that holds erasures
/// withholds their targets, so a unit buffering one is `erased`; an intent
/// committed before the view was built is completed by a later unit, and a
/// second complete of it is `record_invalid`, before a rebuild and after.
#[test]
fn a_view_built_from_a_chain_with_erasures_withholds_their_targets() {
    let mut h = home("view-erasures");
    let secret = objects::hash(b"secret");
    let c = capture(&h.tip(), b"body", &[&secret]);
    let i = erasure(&tip(&c), &[&secret], None);
    let e = erasure(&tip(&i), &[&secret], Some(tip(&i).0));
    let mut unit = h.unit(&[&c, &i, &e], &[POLICY, b"body"]);
    unit.gone.insert(secret.clone());
    h.admit(&unit).unwrap();
    h.view = SessionView::build(&h.store.vault, pins(scope())).unwrap();
    assert!(h.view.withheld(&secret));
    let before = h.files();
    let again = capture(&tip(&e), b"next", &[&secret]);
    let unit = h.unit(&[&again], &[b"next", b"secret"]);
    assert_eq!(code(h.admit(&unit)), "erased");
    assert_eq!(h.files(), before);

    let body = objects::hash(b"body");
    let i2 = erasure(&tip(&e), &[&body], None);
    let unit = h.unit(&[&i2], &[]);
    h.admit(&unit).unwrap();
    h.view = SessionView::build(&h.store.vault, pins(scope())).unwrap();
    let e2 = erasure(&tip(&i2), &[&body], Some(tip(&i2).0));
    let unit = h.unit(&[&e2], &[]);
    assert_eq!(h.admit(&unit).unwrap().record, tip(&e2).0);
    let e3 = erasure(&tip(&e2), &[&body], Some(tip(&i2).0));
    let unit = h.unit(&[&e3], &[]);
    assert_eq!(code(h.admit(&unit)), "record_invalid");
    h.view = SessionView::build(&h.store.vault, pins(scope())).unwrap();
    assert_eq!(code(h.admit(&unit)), "record_invalid");
}

/// §FS-replica.6 item 7: a view of a vault whose chain is of another scope
/// than the pin is `identity_conflict`.
#[test]
fn a_view_of_another_scopes_chain_is_identity_conflict() {
    let t = TempDir::new("view-identity");
    let other = ScopeId::from_hex(&"6".repeat(32)).unwrap();
    let (store, _) = epoch(&t.0, &other);
    let err = SessionView::build(&store.vault, pins(scope())).unwrap_err();
    assert_eq!(err.code, "identity_conflict");
}

/// §FS-replica.6 item 1 steps 4 and 8, item 6 steps 4 and 6: an empty
/// unit is `record_invalid`, a buffer no record names `object_mismatch`, a
/// record of the rejected suffix `record_rejected`, and a known schema of
/// an unknown kind `protocol_unsupported`; none writes anything.
#[test]
fn a_unit_is_refused_for_each_check_it_fails() {
    let mut h = home("admit-each");
    let g = h.tip();
    let before = h.files();
    let r = capture(&g, b"one", &[]);
    let empty = Unit {
        buffers: vec![h.buffer(POLICY)],
        ..Unit::default()
    };
    assert_eq!(code(h.admit(&empty)), "record_invalid");
    let extra = h.unit(&[&r], &[POLICY, b"one", b"extra"]);
    assert_eq!(code(h.admit(&extra)), "object_mismatch");
    let mut teleport = after(&g, Kind::Declare).to_value();
    teleport["kind"] = "teleport".into();
    let unknown = Unit {
        records: vec![crate::store::canonical::to_bytes(&teleport).unwrap()],
        ..Unit::default()
    };
    assert_eq!(code(h.admit(&unknown)), "protocol_unsupported");
    let unit = h.unit(&[&r], &[POLICY, b"one"]);
    h.view.rejected.insert(tip(&r).0);
    assert_eq!(code(h.admit(&unit)), "record_rejected");
    assert_eq!(h.files(), before);
    h.view.rejected.clear();
    h.admit(&unit).unwrap();
}

/// §FS-replica.6 item 3 and item 6 steps 4 and 5: an erasure in the unit
/// withholds a tree, which closure then does not read; a symlink at an
/// object's path is not a held object; and the carried set outlives a
/// rebuild of the view after `HEAD` moved.
#[test]
fn withheld_trees_symlinks_and_carried_ids() {
    let mut h = home("admit-withheld");
    let tree = tree_of(b"e");
    let tree_id = objects::hash(&tree);
    let entry = objects::hash(b"e");
    let mut c = capture(&h.tip(), b"body", &[&tree_id, &entry]);
    c.tree = Some(tree_id.clone());
    let i = erasure(&tip(&c), &[&tree_id], None);
    let e = erasure(&tip(&i), &[&tree_id], Some(tip(&i).0));
    let mut unit = h.unit(&[&c, &i, &e], &[POLICY, b"body", b"e"]);
    unit.gone.insert(tree_id.clone());
    assert_eq!(h.admit(&unit).unwrap().record, tip(&e).0);

    let linked = objects::hash(b"linked");
    let at = objects::path(&h.store.vault, &linked);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    let frame = h
        .buffer(&zstd::stream::encode_all(&b"linked"[..], 3).unwrap())
        .1;
    std::os::unix::fs::symlink(frame, &at).unwrap();
    let before = h.files();
    let r = capture(&tip(&e), b"next", &[&linked]);
    let unit = h.unit(&[&r], &[b"next"]);
    assert_eq!(code(h.admit(&unit)), "bytes_missing");
    assert_eq!(h.files(), before);

    let carried = objects::hash(b"carried");
    h.view.carried.insert(carried.clone());
    chain::append::<Error, _>(&h.store, |_| Ok(Plan::Append(Draft::new(Kind::Declare))))
        .unwrap()
        .unwrap();
    let r = capture(&h.tip(), b"next", &[&carried]);
    let unit = h.unit(&[&r], &[b"next", b"carried"]);
    assert_eq!(code(h.admit(&unit)), "erased");
    assert_eq!(h.view.head(), &h.tip().0, "the view was rebuilt");
}

/// §FS-replica.6 item 6 step 5: a tree is read and parsed once a session,
/// and a later unit naming it is closed from what the view keeps; a fresh
/// view reads it from the vault again.
#[test]
fn a_tree_is_read_once_a_session() {
    let mut h = home("admit-tree-once");
    let tree = tree_of(b"e");
    let tree_id = objects::hash(&tree);
    let entry = objects::hash(b"e");
    let mut c = capture(&h.tip(), b"body", &[&tree_id, &entry]);
    c.tree = Some(tree_id.clone());
    let unit = h.unit(&[&c], &[POLICY, &tree, b"body", b"e"]);
    h.admit(&unit).unwrap();
    // Home judges no held object, and a damaged tree shows who reads it.
    fs::write(objects::path(&h.store.vault, &tree_id), b"not a frame").unwrap();
    let mut later = capture(&tip(&c), b"later", &[&tree_id, &entry]);
    later.tree = Some(tree_id.clone());
    let mut twice = capture(&tip(&later), b"twice", &[&tree_id, &entry]);
    twice.tree = Some(tree_id);
    let unit = h.unit(&[&later, &twice], &[b"later", b"twice"]);
    let mut fresh = SessionView::build(&h.store.vault, pins(scope())).unwrap();
    let err = chain::admit(&h.store, &mut fresh, unit.clone(), LIMIT).unwrap_err();
    assert_eq!(err.code, "object_mismatch");
    assert_eq!(h.admit(&unit).unwrap().record, tip(&twice).0);
}
