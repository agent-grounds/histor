//! The session's buffers: fresh, private and hashed; filled exactly to
//! their size or cut between two data frames; and no receive code that
//! could decode an object. §FS-replica.3 item 3 §FS-replica.6 items 4-5

use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

use super::frame::{self, Type};
use super::limits::Progress;
use super::proto::{abort, empty};
use super::receive_tests::id;
use super::stage::{Filled, Staging};
use crate::store::objects;
use crate::store::testing::TempDir;

const CHUNK: usize = 64 * 1024;

fn data(bytes: &[u8], frames: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for c in bytes.chunks(bytes.len().div_ceil(frames).max(1)) {
        frame::write(&mut out, Type::Data, c).unwrap();
    }
    out
}

/// §FS-replica.3 item 3: a fresh, flocked session directory of mode
/// 0750 and buffers of mode 0600, whatever the umask, removed with it.
#[test]
fn a_buffer_is_fresh_hashed_and_private() {
    let t = TempDir::new("stage");
    let id = id('a');
    let progress = Progress::new();
    let mut s = Staging::open(&t.0, &id, 1, &progress).unwrap();
    let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o777;
    assert_eq!(mode(s.dir()), 0o750);
    assert!(
        File::open(s.dir()).unwrap().try_lock().is_err(),
        "its flock is held"
    );
    let bytes = vec![7u8; 3 * CHUNK + 5];
    let oid = objects::hash(&bytes);
    let input = data(&bytes, 3);
    let got = s
        .fill(&mut &input[..], (&oid, bytes.len() as u64), None)
        .unwrap();
    let Filled::Buffer(p) = got else {
        panic!("{got:?}")
    };
    assert_eq!((fs::read(&p).unwrap(), mode(&p)), (bytes.clone(), 0o600));
    let other = objects::hash(b"other");
    let input = data(&bytes, 2);
    let got = s.fill(&mut &input[..], (&other, bytes.len() as u64), None);
    assert_eq!(got, Ok(Filled::Refused("object_mismatch")));
    let cut = &input[..input.len() - 1];
    assert_eq!(
        s.fill(&mut &cut[..], (&oid, bytes.len() as u64), None),
        Ok(Filled::End)
    );
    assert_eq!(
        fs::read_dir(s.dir()).unwrap().count(),
        1,
        "only the good buffer"
    );
    let dir = s.dir().to_path_buf();
    drop(s);
    assert!(!dir.exists());
}

/// Every Rust file below `dir`, however deep.
fn sources(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        match e.file_type().unwrap().is_dir() {
            true => out.extend(sources(&e.path())),
            false => out.push(e.path()),
        }
    }
    out
}

/// §FS-replica.6 item 5: no receive code decodes an object or reads a held
/// one: no file below `src/replica/`, however deep, names the compressor's
/// crate at all, under any import path, nor the store's object readers,
/// those that open, read or check one, or the module they live in. The
/// needles are split so no file holds them.
/// The sender's origin reader and the server of its objects alone name the
/// store's bounded decoder, through which the sender decodes origin objects
/// (§FS-replica.9 item 2, §AR-replica.2 item 1); every other needle holds
/// for them too.
#[test]
fn no_replica_code_decodes_an_object() {
    let bounded = concat!("store::", "checked");
    let needles = [
        concat!("zs", "td"),
        concat!("Deco", "der"),
        concat!("objects::", "open"),
        concat!("objects::", "read"),
        concat!("objects::", "check"),
        concat!("objects::", "{"),
        concat!("checked::", "open"),
        bounded,
    ];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/replica");
    let sender = [dir.join("origin.rs"), dir.join("serve.rs")];
    for p in sources(&dir) {
        let text = fs::read_to_string(&p).unwrap();
        for n in needles {
            if n == bounded && sender.contains(&p) {
                continue;
            }
            assert!(!text.contains(n), "{} names {n}", p.display());
        }
    }
}

/// §FS-replica.4 item 4: data frames that are empty, overrun the size
/// or are of another type are a violation, and no buffer stays.
#[test]
fn data_frames_must_fill_the_size_exactly() {
    let t = TempDir::new("stage-frames");
    let progress = Progress::new();
    let mut s = Staging::open(&t.0, &id('a'), 1, &progress).unwrap();
    let oid = objects::hash(b"abc");
    let mut empty = Vec::new();
    frame::write(&mut empty, Type::Data, b"").unwrap();
    let mut gone = Vec::new();
    frame::write(&mut gone, Type::Gone, b"{}\n").unwrap();
    for input in [data(b"abcd", 1), empty, gone] {
        assert_eq!(
            s.fill(&mut &input[..], (&oid, 3), None),
            Err("protocol_violation")
        );
    }
    assert_eq!(fs::read_dir(s.dir()).unwrap().count(), 0);
    fs::set_permissions(s.dir(), fs::Permissions::from_mode(0o500)).unwrap();
    let input = data(b"abc", 1);
    if File::create(s.dir().join("probe")).is_err() {
        assert_eq!(
            s.fill(&mut &input[..], (&oid, 3), None),
            Ok(Filled::Refused("io_failed"))
        );
    }
    fs::set_permissions(s.dir(), fs::Permissions::from_mode(0o750)).unwrap();
}

/// §FS-replica.4 item 4: in a unit's page an `abort` of its scope, or a
/// `next`, may come between two data frames: the buffer is removed and the
/// cut said. An `abort` of another scope, or either in a repair page, is a
/// violation.
#[test]
fn a_unit_may_be_cut_between_two_data_frames() {
    let t = TempDir::new("stage-cut");
    let progress = Progress::new();
    let mut s = Staging::open(&t.0, &id('a'), 1, &progress).unwrap();
    let oid = objects::hash(b"abcdef");
    let then = |t: Type, v: &serde_json::Value| {
        let mut input = data(b"abc", 1);
        frame::write_json(&mut input, t, v).unwrap();
        input
    };
    let (a, b) = (id('a'), id('b'));
    for (input, cuts, want) in [
        (then(Type::Abort, &abort(&a)), Some(&a), Ok(Filled::Aborted)),
        (then(Type::Next, &empty()), Some(&a), Ok(Filled::Next)),
        (
            then(Type::Abort, &abort(&b)),
            Some(&a),
            Err("protocol_violation"),
        ),
        (
            then(Type::Next, &abort(&a)),
            Some(&a),
            Err("protocol_violation"),
        ),
        (
            then(Type::Abort, &abort(&a)),
            None,
            Err("protocol_violation"),
        ),
        (then(Type::Next, &empty()), None, Err("protocol_violation")),
    ] {
        assert_eq!(s.fill(&mut &input[..], (&oid, 6), cuts), want);
        assert_eq!(fs::read_dir(s.dir()).unwrap().count(), 0, "{want:?}");
    }
}
