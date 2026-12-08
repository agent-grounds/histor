//! Admission's failpoints armed as a proof arms them, in a child process
//! whose `HISTOR_FAILPOINT` names them: an injected ENOSPC or EDQUOT
//! refuses the unit `disk_full` and cleans it, and a bare point aborts the
//! process where it stands. §FS-replica.13 item 3 §FS-replica.14 item 5
//! §FS-acceptance.7 item 2

use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Output};

use super::*;

/// Where the child of an armed test works, when this process is one.
const DIR: &str = "HISTOR_UNIT_FAILPOINT_DIR";

/// Runs the test `name` again in a child whose `HISTOR_FAILPOINT` is
/// `directive`, working in `dir`; an abort there dumps no core.
fn child(name: &str, directive: &str, dir: &Path) -> Output {
    Command::new("sh")
        .args(["-c", "ulimit -c 0 && exec \"$0\" \"$@\""])
        .arg(std::env::current_exe().unwrap())
        .args([name, "--exact", "--test-threads=1"])
        .env("HISTOR_FAILPOINT", directive)
        .env(DIR, dir)
        .output()
        .unwrap()
}

/// The capture every armed child admits, on its vault's genesis.
fn unit_of(h: &mut Home) -> (Record, Unit) {
    let r = capture(&h.tip(), b"armed", &[]);
    let unit = h.unit(&[&r], &[POLICY, b"armed"]);
    (r, unit)
}

/// §FS-replica.13 item 3: ENOSPC or EDQUOT injected after the lock, after
/// the re-stage or after the objects are published refuses the unit
/// `disk_full`; `HEAD` stays and the vault is as it was.
#[test]
fn an_injected_full_disk_refuses_the_unit_and_cleans_it() {
    let name = "store::admit_tests::armed::an_injected_full_disk_refuses_the_unit_and_cleans_it";
    if let Some(dir) = std::env::var_os(DIR) {
        let mut h = home_in(Path::new(&dir));
        let g = h.tip();
        let before = h.files();
        let (_, unit) = unit_of(&mut h);
        let err = h.admit(&unit).unwrap_err();
        assert_eq!(err.code, "disk_full", "{}", err.detail);
        assert_eq!(h.store.head().unwrap(), g.0);
        assert_eq!(h.files(), before);
        return;
    }
    for directive in [
        "admit.after_lock=enospc",
        "admit.after_restage=edquot",
        "admit.after_object_publish=edquot",
    ] {
        let t = TempDir::new("armed-full");
        let out = child(name, directive, &t.0);
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{directive}: {text}");
        assert!(
            text.contains("1 passed"),
            "{directive}: the child ran no test"
        );
    }
}

/// §FS-replica.14 item 5 §FS-append.2: a bare point aborts the process,
/// and leaves only the orphan kinds of item 5. After the re-stage, staged
/// files in `tmp/`, which the retry's lock reclaims; after the objects,
/// held bytes the retry reuses; after the records, records `HEAD` does not
/// reach. After `HEAD`'s rename the unit is committed and the derived
/// files are behind it.
#[test]
fn a_bare_point_aborts_where_it_stands() {
    let name = "store::admit_tests::armed::a_bare_point_aborts_where_it_stands";
    if let Some(dir) = std::env::var_os(DIR) {
        let mut h = home_in(Path::new(&dir));
        let (_, unit) = unit_of(&mut h);
        let _ = h.admit(&unit);
        return;
    }
    let points = [
        "admit.after_restage",
        "admit.after_object_publish",
        "admit.after_records_publish",
        "admit.after_head_rename",
    ];
    for (step, point) in points.into_iter().enumerate() {
        let t = TempDir::new("armed-abort");
        let out = child(name, point, &t.0);
        assert_eq!(out.status.signal(), Some(libc::SIGABRT), "{point}");
        let root = vault::replica_root(&t.0.join("tree"), &scope(), 1);
        let store = Store::open_replica(&root, Modes::REPLICA).unwrap();
        let genesis = Record::genesis(scope()).encode().0;
        let mut h = Home {
            _t: None,
            view: SessionView::build(&store.vault, pins(scope())).unwrap(),
            store,
            incoming: t.0.join("incoming"),
            buffers: 100,
        };
        let r = capture(&(genesis.clone(), 0), b"armed", &[]);
        let index = fs::read_to_string(h.store.vault.index().join("head")).unwrap();
        assert_eq!(
            index,
            format!("{genesis}\n"),
            "{point}: the index is behind"
        );
        assert_eq!(h.tmp_is_empty(), step > 0, "{point}: staged files");
        let ids = [policy(), objects::hash(b"armed")];
        let inodes = ids.clone().map(|o| inode(&h, &o));
        assert_eq!(inodes.map(|i| i.is_some()), [step > 0; 2], "{point}");
        let published = records::list(&h.store.vault).contains(&tip(&r).0);
        assert_eq!(published, step > 1, "{point}: the record");
        let head = if step > 2 { tip(&r).0 } else { genesis };
        assert_eq!(h.store.head().unwrap(), head, "{point}");
        if step > 2 {
            continue;
        }
        let unit = h.unit(&[&r], &[POLICY, b"armed"]);
        assert_eq!(h.admit(&unit).unwrap().record, tip(&r).0, "a retry admits");
        assert!(h.tmp_is_empty(), "{point}: the retry's lock reclaims tmp/");
        if step > 0 {
            let reused = ids.map(|o| inode(&h, &o));
            assert_eq!(reused, inodes, "{point}: the retry reuses held bytes");
        }
    }
}

/// The inode of the object `id`'s file, when the vault holds one.
fn inode(h: &Home, id: &ObjectId) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::symlink_metadata(objects::path(&h.store.vault, id));
    m.ok().map(|m| m.ino())
}
