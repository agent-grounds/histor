//! What a refusal leaves: nothing of its unit, whichever step refused it.
//! A `HEAD` or a record that fails to publish, a record or an object whose
//! directory fsync fails after its rename, a buffer judged unfit after
//! others, and an object over the cap. §FS-replica.14 item 5
//! §FS-replica.13 items 2 and 3

use super::*;

/// §FS-replica.14 item 5 §FS-replica.13 item 3: a `HEAD` that cannot be
/// published refuses the unit, and the records and objects the unit
/// published before it are removed, so the vault is as it was; a retry
/// admits.
#[test]
fn a_head_that_fails_to_publish_leaves_the_vault_as_it_was() {
    let mut h = home("admit-head-fails");
    let g = h.tip();
    let before = h.files();
    let r = capture(&g, b"one", &[]);
    let unit = h.unit(&[&r], &[POLICY, b"one"]);
    let root = h.store.vault.root().to_path_buf();
    // Only the rename into the root, `HEAD`'s, needs to write the root.
    set_mode(&root, 0o550);
    if !read_only_binds(&root) {
        return set_mode(&root, 0o750);
    }
    let err = h.admit(&unit).unwrap_err();
    set_mode(&root, 0o750);
    assert_eq!(err.code, "io_failed", "{}", err.detail);
    assert_eq!(
        (h.store.head().unwrap(), h.view.head()),
        (g.0.clone(), &g.0)
    );
    assert_eq!(h.files(), before);
    assert_eq!(h.admit(&unit).unwrap().record, tip(&r).0);
}

/// §FS-replica.14 item 5: a record that fails to publish refuses the unit;
/// the unit's earlier records and the objects it created are removed, and
/// an object the vault held before stays.
#[test]
fn a_record_that_fails_to_publish_takes_the_units_files_along() {
    let mut h = home("admit-record-fails");
    let first = capture(&h.tip(), b"held", &[]);
    let unit = h.unit(&[&first], &[POLICY, b"held"]);
    h.admit(&unit).unwrap();
    let held = objects::hash(b"held");
    let r1 = capture(&tip(&first), b"one", &[&held]);
    let r2 = capture(&tip(&r1), b"two", &[]);
    // A directory where the second record goes turns its rename into EISDIR.
    fs::create_dir_all(records::path(&h.store.vault, &tip(&r2).0)).unwrap();
    let before = h.files();
    let unit = h.unit(&[&r1, &r2], &[b"held", b"one", b"two"]);
    assert_eq!(code(h.admit(&unit)), "io_failed");
    assert_eq!(h.store.head().unwrap(), tip(&first).0);
    assert_eq!(h.files(), before);
    assert!(objects::held(&h.store.vault, &held));
    assert!(!objects::held(&h.store.vault, &objects::hash(b"one")));
}

/// Runs `f` with the directory fsync after a rename into `target` failing.
fn failing_fsync_after<T>(target: PathBuf, f: impl FnOnce() -> T) -> T {
    FAIL_FSYNC_AFTER.with(|t| t.replace(Some((target, 0))));
    let out = f();
    FAIL_FSYNC_AFTER.with(|t| t.replace(None));
    out
}

/// §FS-replica.14 item 5: a record renamed into place whose directory
/// fsync then fails is the unit's too, and goes with the unit's earlier
/// record and the objects it created; a retry admits.
#[test]
fn a_record_whose_fsync_fails_after_its_rename_goes_with_the_unit() {
    let mut h = home("admit-record-fsync");
    let g = h.tip();
    let before = h.files();
    let r1 = capture(&g, b"one", &[]);
    let r2 = capture(&tip(&r1), b"two", &[]);
    let unit = h.unit(&[&r1, &r2], &[POLICY, b"one", b"two"]);
    let second = records::path(&h.store.vault, &tip(&r2).0);
    let err = failing_fsync_after(second, || h.admit(&unit)).unwrap_err();
    assert_eq!(err.code, "io_failed", "{}", err.detail);
    assert_eq!(h.store.head().unwrap(), g.0);
    assert_eq!(h.files(), before);
    assert_eq!(h.admit(&unit).unwrap().record, tip(&r2).0);
}

/// §FS-replica.14 item 5: an object renamed into place whose directory
/// fsync then fails was created by the unit, and is removed with it.
#[test]
fn an_object_whose_fsync_fails_after_its_rename_is_removed() {
    let mut h = home("admit-object-fsync");
    let g = h.tip();
    let before = h.files();
    let r = capture(&g, b"one", &[]);
    let unit = h.unit(&[&r], &[POLICY, b"one"]);
    let first = objects::path(&h.store.vault, &policy());
    let err = failing_fsync_after(first, || h.admit(&unit)).unwrap_err();
    assert_eq!(err.code, "io_failed", "{}", err.detail);
    assert_eq!(h.store.head().unwrap(), g.0);
    assert_eq!(h.files(), before);
    assert!(!objects::held(&h.store.vault, &policy()));
    assert!(h.tmp_is_empty());
    assert_eq!(h.admit(&unit).unwrap().record, tip(&r).0);
}

/// §FS-replica.6 item 6: every buffer is judged before the first is
/// re-staged. With `tmp/` unwritable, a FIFO, a symlink, a second link or
/// an oversize file at the last buffer is refused for what it is, not for
/// the staging of the buffer before it; the opener names the case.
#[test]
fn every_buffer_is_judged_before_any_is_staged() {
    let mut h = home("admit-judged");
    let zero = capture(&h.tip(), b"zero", &[]);
    let unit = h.unit(&[&zero], &[POLICY, b"zero"]);
    h.admit(&unit).unwrap();
    let tmp = h.store.vault.tmp();
    set_mode(&tmp, 0o550);
    if !read_only_binds(&tmp) {
        return set_mode(&tmp, 0o750);
    }
    let before = h.files();
    let r = capture(&tip(&zero), b"one", &[&objects::hash(b"two")]);
    let mut unit = h.unit(&[&r], &[b"one", b"two"]);
    let last = unit.buffers[1].1.clone();
    let other = h.buffer(b"two").1;
    fs::remove_file(&last).unwrap();
    let fifo = std::process::Command::new("mkfifo").arg(&last).status();
    assert!(fifo.unwrap().success());
    let symlink = |p: &Path| std::os::unix::fs::symlink(&other, p).unwrap();
    let hardlink = |p: &Path| fs::hard_link(&other, p).unwrap();
    for (case, next) in [("fifo", &symlink as &dyn Fn(&Path)), ("symlink", &hardlink)] {
        let err = h.admit(&unit).unwrap_err();
        assert_eq!(err.code, "object_mismatch");
        assert!(err.detail.ends_with(case), "{}", err.detail);
        fs::remove_file(&last).unwrap();
        next(&last);
    }
    let err = h.admit(&unit).unwrap_err();
    assert!(err.detail.ends_with("hardlink"), "{}", err.detail);
    fs::remove_file(&last).unwrap();
    fs::write(&last, b"two, and longer").unwrap();
    let small = Pins {
        max_object_bytes: 3,
        ..pins(scope())
    };
    let mut view = SessionView::build(&h.store.vault, small).unwrap();
    let err = chain::admit(&h.store, &mut view, unit.clone(), LIMIT).unwrap_err();
    assert_eq!(
        (err.code, err.detail.as_str()),
        ("unit_too_large", "object")
    );
    assert_eq!(h.files(), before);
    set_mode(&tmp, 0o750);
    unit.buffers[1] = h.buffer(b"two");
    h.admit(&unit).unwrap();
}

/// §FS-replica.13 item 2 §FS-replica.6 item 6 steps 5 and 6: past
/// `max_object_bytes`, a buffered body, a buffered tree and a held tree are
/// each `unit_too_large` with limit `object`, and nothing is staged; the
/// capped stage refuses a source that grows past its cap.
#[test]
fn objects_over_the_cap_are_unit_too_large() {
    let mut h = home("admit-cap");
    let tree = tree_of(b"e");
    let tree_id = objects::hash(&tree);
    let entry = objects::hash(b"e");
    let mut c = capture(&h.tip(), b"body", &[&tree_id, &entry]);
    c.tree = Some(tree_id.clone());
    let unit = h.unit(&[&c], &[POLICY, &tree, b"body", b"e"]);
    h.admit(&unit).unwrap();
    let small = Pins {
        max_object_bytes: 4,
        ..pins(scope())
    };
    h.view = SessionView::build(&h.store.vault, small).unwrap();
    let before = h.files();

    let body = capture(&tip(&c), b"12345", &[]);
    let in_buffer = tree_of(b"f");
    let in_buffer_id = objects::hash(&in_buffer);
    let mut buffered = capture(&tip(&c), b"abcd", &[&in_buffer_id, &objects::hash(b"f")]);
    buffered.tree = Some(in_buffer_id);
    let mut held = capture(&tip(&c), b"abcd", &[&tree_id, &entry]);
    held.tree = Some(tree_id);
    let units = [
        h.unit(&[&body], &[b"12345"]),
        h.unit(&[&buffered], &[&in_buffer, b"abcd", b"f"]),
        h.unit(&[&held], &[b"abcd"]),
    ];
    for unit in units {
        let err = h.admit(&unit).unwrap_err();
        assert_eq!(
            (err.code, err.detail.as_str()),
            ("unit_too_large", "object")
        );
        assert_eq!(h.files(), before);
    }

    let err = objects::stage_capped(&h.store.vault, &b"12345"[..], 4).unwrap_err();
    assert_eq!(
        (err.code, err.detail.as_str()),
        ("unit_too_large", "object")
    );
    assert!(h.tmp_is_empty());
    let s = objects::stage_capped(&h.store.vault, &b"1234"[..], 4).unwrap();
    assert_eq!(s.len, 4);
}
