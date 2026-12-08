//! Tree closure at admission, step 5 of §FS-replica.6 item 6: each tree a
//! record names lists only objects in that record's `objects`. The tree is
//! read from its buffer or, when the vault holds it, through the store's
//! checked reader, both capped, one entry at a time of at most 64 KiB, and
//! the first entry outside the record's `objects` refuses it: what closure
//! holds is bounded by the record, not by the tree, whatever bytes a peer
//! chose. A withheld tree has no bytes to read, and no body is parsed.
//! §FS-replica.6 item 6 step 5 §FS-records.4 §FS-replica.13 item 4

use std::collections::{BTreeSet, HashMap};
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::admit::{open_buffer, Encoded, Unit, UnitCheck};
use super::vault::Vault;
use super::{canonical, checked, Error};
use crate::model::ids::{hex, ObjectId};
use crate::model::trees::{Tree, TREE_SCHEMA};

/// The longest tree entry closure reads. §FS-replica.6 item 6 step 5
pub const ENTRY_CAP: usize = 64 * 1024;

/// Why a tree's scan stopped.
#[derive(Debug)]
pub(super) enum Stop {
    /// Its bytes are not a canonical tree.
    Shape(String),
    /// An entry names an object the record's `objects` lack.
    Outside(ObjectId),
    Io(io::Error),
}

fn shape<T>(d: &str) -> Result<T, Stop> {
    Err(Stop::Shape(d.to_string()))
}

/// The next byte, or `None` at the end of input.
fn byte(r: &mut impl BufRead) -> Result<Option<u8>, Stop> {
    let b = r.fill_buf().map_err(Stop::Io)?.first().copied();
    if b.is_some() {
        r.consume(1);
    }
    Ok(b)
}

/// Reads exactly `want`.
fn expect(r: &mut impl BufRead, want: &[u8]) -> Result<(), Stop> {
    for w in want {
        if byte(r)? != Some(*w) {
            return shape("a tree is {entries, schema: \"histor.tree.v1\"}");
        }
    }
    Ok(())
}

/// One entry's bytes after its `{`, through its `}`: string values or
/// null only, as every tree entry holds, within [`ENTRY_CAP`].
fn entry(r: &mut impl BufRead) -> Result<Vec<u8>, Stop> {
    let mut e = vec![b'{'];
    let (mut string, mut escaped) = (false, false);
    loop {
        let Some(b) = byte(r)? else {
            return shape("the tree ends inside an entry");
        };
        if e.len() >= ENTRY_CAP {
            return shape("a tree entry is over 64 KiB");
        }
        e.push(b);
        match (string, escaped, b) {
            (true, true, _) => escaped = false,
            (true, false, b'\\') => escaped = true,
            (true, false, b'"') => string = false,
            (true, ..) => {}
            (false, _, b'"') => string = true,
            (false, _, b'}') => return Ok(e),
            (false, _, b'{' | b'[') => return shape("a tree entry nests a value"),
            _ => {}
        }
    }
}

/// An entry's path and object, judged as a one-entry tree is: canonical,
/// exactly its fields, a path histor accepts. §FS-objects.2
fn judge(e: &[u8]) -> Result<(Vec<u8>, Option<ObjectId>), Stop> {
    let Ok(v) = serde_json::from_slice::<Value>(e) else {
        return shape("a tree entry is not JSON");
    };
    if canonical::to_line(&v).ok().as_deref().map(str::as_bytes) != Some(e) {
        return shape("a tree entry is not canonical");
    }
    let t =
        Tree::from_value(&json!({"schema": TREE_SCHEMA, "entries": [v]})).map_err(Stop::Shape)?;
    let one = t.entries.into_iter().next().expect("a one-entry tree");
    Ok((one.path, one.object))
}

/// The object ids of the canonical tree on `r`, each in `allowed` as its
/// entry is read, the entries strictly sorted by raw path bytes, and
/// nothing after the tree. §FS-records.4
pub(super) fn scan(r: &mut impl BufRead, allowed: &[ObjectId]) -> Result<BTreeSet<ObjectId>, Stop> {
    expect(r, b"{\"entries\":[")?;
    let (mut out, mut prev) = (BTreeSet::new(), None::<Vec<u8>>);
    let mut b = byte(r)?;
    if b != Some(b']') {
        loop {
            if b != Some(b'{') {
                return shape("a tree entry is an object");
            }
            let (path, object) = judge(&entry(r)?)?;
            if prev.as_ref().is_some_and(|p| *p >= path) {
                return shape("tree entries are not sorted by raw path bytes, or repeat one");
            }
            if let Some(o) = object {
                if allowed.binary_search(&o).is_err() {
                    return Err(Stop::Outside(o));
                }
                out.insert(o);
            }
            prev = Some(path);
            match byte(r)? {
                Some(b',') => b = byte(r)?,
                Some(b']') => break,
                _ => return shape("tree entries are separated by commas"),
            }
        }
    }
    expect(r, format!(",\"schema\":\"{TREE_SCHEMA}\"}}\n").as_bytes())?;
    match byte(r)? {
        None => Ok(out),
        Some(_) => shape("bytes follow the tree"),
    }
}

/// A reader that counts and hashes what passes through it.
struct Tally<R> {
    inner: R,
    n: u64,
    hash: Sha256,
}

impl<R: Read> Read for Tally<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let k = self.inner.read(buf)?;
        self.hash.update(&buf[..k]);
        self.n += k as u64;
        Ok(k)
    }
}

/// Scans a tree from `src`, at most `cap` bytes; `buffer` when it must
/// hash to `id`, as a peer's buffer must, read to its end first so a
/// changed buffer is `object_mismatch` before its shape is judged.
fn read_tree(
    src: impl Read,
    (id, cap, buffer): (&ObjectId, u64, bool),
    e: &Encoded,
) -> Result<BTreeSet<ObjectId>, Error> {
    let tally = Tally {
        inner: src.take(cap.saturating_add(1)),
        n: 0,
        hash: Sha256::new(),
    };
    let mut r = BufReader::new(tally);
    let got = scan(&mut r, &e.record.objects);
    let rest = match (&got, buffer) {
        (_, true) | (Ok(_), _) => io::copy(&mut r, &mut io::sink()).map(drop),
        _ => Ok(()),
    };
    let t = r.into_inner();
    if t.n > cap {
        return Err(Error::new("unit_too_large", "object"));
    }
    let mismatch = |d: String| Error::new("object_mismatch", format!("{id}: {d}"));
    if buffer && hex(&t.hash.finalize()) != id.hex() {
        return Err(mismatch("its buffer is other bytes".into()));
    }
    rest.map_err(|err| mismatch(err.to_string()))?;
    let invalid = |d: String| Error::new("record_invalid", format!("{}: {d}", e.id));
    match got {
        Ok(objects) => Ok(objects),
        Err(Stop::Shape(d)) => Err(invalid(format!("its tree: {d}"))),
        Err(Stop::Outside(o)) => Err(invalid(format!(
            "its tree names {o}, which its objects lack"
        ))),
        Err(Stop::Io(err)) => Err(mismatch(err.to_string())),
    }
}

/// Tree closure over the unit's records: a tree's entries are a fact of
/// its id, so each is read once per unit, and not again while the view
/// keeps it; returns the trees this unit read. §FS-replica.6 item 6 step 5
pub(super) fn close_trees(
    vault: &Vault,
    check: &UnitCheck<'_>,
    unit: &Unit,
) -> Result<HashMap<ObjectId, BTreeSet<ObjectId>>, Error> {
    let cap = check.view().pins().max_object_bytes;
    let mut read: HashMap<ObjectId, BTreeSet<ObjectId>> = HashMap::new();
    for e in check.records() {
        let Some(tree) = e.record.tree.as_ref().filter(|t| !check.withheld(t)) else {
            continue;
        };
        if let Some(entries) = check.view().tree(tree).or_else(|| read.get(tree)) {
            if let Some(o) = entries
                .iter()
                .find(|o| e.record.objects.binary_search(o).is_err())
            {
                let d = format!("{}: its tree names {o}, which its objects lack", e.id);
                return Err(Error::new("record_invalid", d));
            }
            continue;
        }
        let objects = match unit.buffers.iter().find(|(id, _)| id == tree) {
            Some((_, path)) => from_buffer(path, tree, cap, e)?,
            None => {
                let r = checked::open(vault, tree).map_err(|(c, d)| Error::new(c, d))?;
                read_tree(r, (tree, cap, false), e)?
            }
        };
        read.insert(tree.clone(), objects);
    }
    Ok(read)
}

fn from_buffer(
    path: &Path,
    id: &ObjectId,
    cap: u64,
    e: &Encoded,
) -> Result<BTreeSet<ObjectId>, Error> {
    read_tree(open_buffer(path, id, cap)?, (id, cap, true), e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::trees::{Entry, Mode};

    fn oid(c: char) -> ObjectId {
        ObjectId::parse(&format!("object:{}", c.to_string().repeat(64))).unwrap()
    }

    fn entry(path: &[u8], object: Option<ObjectId>) -> Entry {
        let mode = match object {
            Some(_) => Mode::File,
            None => Mode::Directory,
        };
        let kind = match object {
            Some(_) => "file",
            None => "directory",
        };
        Entry {
            path: path.to_vec(),
            kind: kind.into(),
            mode,
            object,
            bytes: 0,
        }
    }

    fn bytes(t: &Tree) -> Vec<u8> {
        canonical::to_bytes(&t.to_value()).unwrap()
    }

    /// A reader that fails the test once more than `limit` bytes are read.
    struct Fuse<'a>(&'a [u8], usize);

    impl Read for Fuse<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let k = buf.len().min(self.0.len()).min(64);
            assert!(self.1 >= k, "the scan read past its refusal");
            self.1 -= k;
            buf[..k].copy_from_slice(&self.0[..k]);
            self.0 = &self.0[k..];
            Ok(k)
        }
    }

    /// §FS-replica.6 item 6 step 5: a canonical tree scans to the objects
    /// `Tree` reads, an entry at a time; an empty tree to none.
    #[test]
    fn a_tree_scans_to_the_objects_it_lists() {
        let t = Tree::new(vec![
            entry(b"a", Some(oid('b'))),
            entry(b"d", None),
            entry(b"d/x \"q\"", Some(oid('a'))),
            entry(b"z", Some(oid('a'))),
        ])
        .unwrap();
        let allowed = [oid('a'), oid('b'), oid('c')];
        let got = scan(&mut &bytes(&t)[..], &allowed).unwrap();
        assert_eq!(got, t.objects());
        let empty = bytes(&Tree::new(vec![]).unwrap());
        assert!(scan(&mut &empty[..], &allowed).unwrap().is_empty());
    }

    /// §FS-replica.13 item 4: a tree of bare values, a nested entry, an
    /// unsorted or repeated path, an entry over 64 KiB, whitespace, trailing
    /// bytes, and an object outside the record are each refused from the
    /// bytes up to them, never the whole tree.
    #[test]
    fn a_tree_is_refused_at_its_first_bad_entry() {
        let allowed = [oid('a')];
        let good = |p: &[u8]| {
            let v = Tree::new(vec![entry(p, Some(oid('a')))])
                .unwrap()
                .to_value();
            canonical::to_line(&v["entries"][0]).unwrap()
        };
        let tree =
            |entries: &str| format!("{{\"entries\":[{entries}],\"schema\":\"histor.tree.v1\"}}\n");
        let zeros = format!("{{\"entries\":[{}", "0,".repeat(1 << 20));
        let nested = good(b"a").replace("\"bytes\":\"0\"", "\"bytes\":[\"0\"]");
        let huge = good(&vec![b'p'; ENTRY_CAP]);
        let mut cases = vec![
            (zeros, "an object"),
            (tree(&nested), "nests"),
            (tree(&format!("{},{}", good(b"b"), good(b"a"))), "sorted"),
            (tree(&format!("{},{}", good(b"a"), good(b"a"))), "sorted"),
            (tree(&huge), "64 KiB"),
            (tree(&good(b"a")).replace(":[", ": ["), "{entries"),
            (format!("{}x", tree(&good(b"a"))), "follow"),
        ];
        cases.push((
            tree(&good(b"a").replace("\"path\"", "\"path\" ")),
            "canonical",
        ));
        for (text, why) in cases {
            let limit = ENTRY_CAP + (16 << 10);
            match scan(&mut BufReader::new(Fuse(text.as_bytes(), limit)), &allowed) {
                Err(Stop::Shape(d)) => assert!(d.contains(why), "{why}: {d}"),
                other => panic!("{why}: {other:?}"),
            }
        }
        let outside = tree(&good(b"a")).replace(&oid('a').to_string(), &oid('f').to_string());
        let got = scan(&mut outside.as_bytes(), &allowed);
        assert!(matches!(got, Err(Stop::Outside(o)) if o == oid('f')));
    }
}
