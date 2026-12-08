//! The commit under the bounded lock: a moved `HEAD`, a waiting local
//! append, a refused buffer, a crash before `HEAD`, and the modes a replica
//! vault's files get. §FS-replica.6 item 6 §FS-replica.14 item 5

use super::*;

/// §FS-replica.6 item 6 step 3: a `HEAD` another writer moved after the
/// view was built is seen under the lock; the view is rebuilt from it, the
/// stale unit refused, and a unit on the new head admitted.
#[test]
fn a_head_moved_by_a_second_writer_is_rechecked() {
    let mut h = home("admit-moved");
    let stale = capture(&h.tip(), b"one", &[]);
    let moved =
        chain::append::<Error, _>(&h.store, |_| Ok(Plan::Append(Draft::new(Kind::Declare))))
            .unwrap()
            .unwrap();
    let unit = h.unit(&[&stale], &[POLICY, b"one"]);
    assert_eq!(code(h.admit(&unit)), "sequence_invalid");
    assert_eq!(h.view.head(), &moved.record);
    let fresh = capture(&h.tip(), b"one", &[]);
    let unit = h.unit(&[&fresh], &[POLICY, b"one"]);
    assert_eq!(h.admit(&unit).unwrap().record, tip(&fresh).0);
}

/// §FS-replica.13 item 1: admission waits for the lock within its limit
/// and then gives up `lock_failed`, the vault unchanged; once free, it
/// admits.
#[test]
fn the_bounded_lock_gives_up_with_lock_failed() {
    let mut h = home("admit-lock");
    let held = lock::exclusive(&h.store.vault).unwrap();
    let before = h.files();
    let unit = h.unit(&[&capture(&h.tip(), b"one", &[])], &[POLICY, b"one"]);
    let start = Instant::now();
    let err = chain::admit(
        &h.store,
        &mut h.view,
        unit.clone(),
        Duration::from_millis(200),
    )
    .unwrap_err();
    assert_eq!(err.code, "lock_failed");
    assert!(start.elapsed() >= Duration::from_millis(200));
    assert_eq!(h.files(), before);
    drop(held);
    h.admit(&unit).unwrap();
}

/// §FS-append.2 item 3 §FS-replica.6 item 6 step 1: a local append holding
/// the lock while admission waits on it completes as it always did, and
/// admission, once it has the lock, sees the `HEAD` it moved. Admission
/// ends after the instant the append, still under the lock, read last,
/// however late either thread is woken.
#[test]
fn a_local_append_while_admission_waits_is_unaffected() {
    let mut h = home("admit-beside");
    let unit = h.unit(&[&capture(&h.tip(), b"one", &[])], &[POLICY, b"one"]);
    let (tx, rx) = std::sync::mpsc::channel();
    let store = &h.store;
    let (local, refused, ended) = std::thread::scope(|s| {
        let local = s.spawn(move || {
            let mut held = None;
            let appended = chain::append::<Error, _>(store, |_| {
                tx.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(300));
                held = Some(Instant::now());
                Ok(Plan::Append(Draft::new(Kind::Declare)))
            });
            (appended, held.unwrap())
        });
        rx.recv().unwrap();
        let refused = chain::admit(store, &mut h.view, unit.clone(), LIMIT);
        let ended = Instant::now();
        (local.join().unwrap(), refused, ended)
    });
    let (local, held) = (local.0.unwrap().unwrap(), local.1);
    assert!(local.new && local.unsynced.is_none());
    assert_eq!(h.store.head().unwrap(), local.record);
    assert!(ended > held, "admission waited for the append's lock");
    assert_eq!(code(refused), "sequence_invalid");
}

/// §FS-replica.14 item 5: a buffer whose bytes are not its id's, and a
/// FIFO or a symlink at a buffer, refuse the unit; the staging and the
/// object files the unit made are removed.
#[test]
fn a_refused_buffer_leaves_nothing_staged() {
    let mut h = home("admit-buffer");
    let before = h.files();
    let r = capture(&h.tip(), b"one", &[]);
    let mut unit = h.unit(&[&r], &[POLICY, b"one"]);
    fs::write(&unit.buffers[1].1, b"changed before its re-stage").unwrap();
    assert_eq!(code(h.admit(&unit)), "object_mismatch");
    let p = unit.buffers[1].1.clone();
    fs::remove_file(&p).unwrap();
    let fifo = std::process::Command::new("mkfifo").arg(&p).status();
    assert!(fifo.unwrap().success());
    assert_eq!(code(h.admit(&unit)), "object_mismatch");
    fs::remove_file(&p).unwrap();
    std::os::unix::fs::symlink(h.buffer(b"one").1, &p).unwrap();
    assert_eq!(code(h.admit(&unit)), "object_mismatch");
    assert_eq!(h.files(), before);
    unit.buffers[1] = h.buffer(b"one");
    h.admit(&unit).unwrap();
}

/// §FS-append.2 item 1 §FS-replica.14 item 5: a crash before `HEAD`, after
/// the unit's objects and records are published, confers nothing: `HEAD`
/// and the view stay, the records are orphans `HEAD` does not reach, the
/// objects unreferenced, and a retry admits.
#[test]
fn a_crash_before_head_leaves_only_orphans() {
    let mut h = home("admit-crash");
    let g = h.tip();
    let r = capture(&g, b"torn", &[]);
    let unit = h.unit(&[&r], &[POLICY, b"torn"]);
    CRASH_BEFORE_HEAD.with(|c| c.set(true));
    let err = h.admit(&unit).unwrap_err();
    CRASH_BEFORE_HEAD.with(|c| c.set(false));
    assert_eq!(err.code, "io_failed");
    assert_eq!(
        (h.store.head().unwrap(), h.view.head()),
        (g.0.clone(), &g.0)
    );
    assert!(records::list(&h.store.vault).contains(&tip(&r).0));
    assert!(objects::held(&h.store.vault, &objects::hash(b"torn")));
    assert!(h.tmp_is_empty());
    assert_eq!(h.admit(&unit).unwrap().record, tip(&r).0);
}

/// §FS-replica.3 items 1 and 5: two scope ids sharing their first 8 hex
/// digits get their own epoch vaults; under a setgid tree and umask 022,
/// every directory a replica creates reads 02750 and every file 0640, its
/// records, objects and `HEAD` among them.
#[test]
fn replica_vaults_have_their_own_paths_and_explicit_modes() {
    if !under_umask_022(
        "store::admit_tests::commit::replica_vaults_have_their_own_paths_and_explicit_modes",
    ) {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let t = TempDir::new("admit-modes");
    let tree = t.0.join("tree");
    fs::create_dir(&tree).unwrap();
    fs::set_permissions(&tree, fs::Permissions::from_mode(0o2750)).unwrap();
    assert_eq!(
        fs::metadata(&tree).unwrap().permissions().mode() & 0o7777,
        0o2750
    );
    let a = ScopeId::from_hex(&format!("01234567{}", "a".repeat(24))).unwrap();
    let b = ScopeId::from_hex(&format!("01234567{}", "b".repeat(24))).unwrap();
    let (store_a, mut view) = epoch(&tree, &a);
    let (store_b, _) = epoch(&tree, &b);
    assert_ne!(store_a.vault.root(), store_b.vault.root());
    for (s, store) in [(&a, &store_a), (&b, &store_b)] {
        let name = format!("{}.e1", s.hex());
        assert_eq!(store.vault.root(), tree.join(name), "the full id names it");
    }
    assert_eq!(store_a.scope_id().unwrap(), a);
    assert_eq!(store_b.scope_id().unwrap(), b);

    let mut r = capture(&(store_a.head().unwrap(), 0), b"one", &[]);
    r.scope = a.clone();
    let buffers = [POLICY, b"one"].map(|bytes| {
        let p = t.0.join(objects::hash(bytes).hex());
        fs::write(&p, bytes).unwrap();
        (objects::hash(bytes), p)
    });
    let unit = Unit {
        records: vec![r.encode().1],
        buffers: buffers.to_vec(),
        gone: BTreeSet::new(),
    };
    chain::admit(&store_a, &mut view, unit.clone(), LIMIT).unwrap();
    let mut todo = vec![store_a.vault.root().to_path_buf()];
    let (mut dirs, mut files) = (0, 0);
    while let Some(dir) = todo.pop() {
        assert_eq!(mode(&dir), 0o2750, "{}", dir.display());
        dirs += 1;
        for e in fs::read_dir(&dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                todo.push(e.path());
            } else {
                assert_eq!(mode(&e.path()), 0o640, "{}", e.path().display());
                files += 1;
            }
        }
    }
    // HEAD, lock, VAULT_FORMAT, index/head, two records and two objects.
    assert!(
        dirs >= 10 && files >= 8,
        "{dirs} directories, {files} files"
    );
}

/// §FS-replica.13 item 1: a replica epoch's genesis waits for the vault
/// lock within its bound, then gives up `lock_failed` and writes no `HEAD`.
#[test]
fn a_replica_genesis_waits_for_the_lock_within_its_bound() {
    let t = TempDir::new("genesis-bound");
    let root = vault::replica_root(&t.0, &scope(), 1);
    let v = Vault::create_replica(&root, Modes::REPLICA).unwrap();
    let held = lock::exclusive(&v).unwrap();
    let err = chain::genesis_within(&v, &scope(), Duration::from_millis(200)).unwrap_err();
    assert_eq!(err.code, "lock_failed");
    assert_eq!(chain::read_head(&v).unwrap_err().code, "head_missing");
    drop(held);
    chain::genesis(&v, &scope()).unwrap();
}

fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p).unwrap().permissions().mode() & 0o7777
}

/// §AR-store item 1 §FS-replica.6 item 6: no file under `src/replica/`, and
/// no file under `src/store/` but `chain.rs`, writes a vault's `HEAD`.
/// `src/restore/image.rs` publishes a fresh image vault's and stays
/// outside the rule.
#[test]
fn only_chain_writes_a_vaults_head() {
    let call = concat!(".head_", "file()");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut todo = vec![root.join("store"), root.join("replica")];
    let mut writers = Vec::new();
    while let Some(dir) = todo.pop() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if fs::read_to_string(&p).unwrap().contains(call) {
                writers.push(p.strip_prefix(&root).unwrap().to_path_buf());
            }
        }
    }
    assert_eq!(writers, vec![PathBuf::from("store/chain.rs")]);
}
