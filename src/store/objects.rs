//! Objects: the SHA-256 of the uncompressed bytes names them, and each is
//! stored as one dictionary-free zstd frame at `objects/sha256/<2>/<62>.zst`.
//! §FS-objects.1 §AR-store

use std::fs;
use std::io::{self, BufRead, Read, Seek, Write};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use super::vault::Vault;
use super::{ensure_dir, fsync_renamed, publish_file, staging_name, Error};
use crate::model::ids::{hex, ObjectId};

/// The zstd level histor writes; compression parameters are not hashed.
const LEVEL: i32 = 3;

/// The one buffer staging and checking stream through, whatever an object's
/// size. §FS-append.1 step 4
pub(super) const BUFFER: usize = 64 * 1024;

/// The magic number every zstd frame opens with, little-endian.
const MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

/// The id of `bytes`. §FS-objects.1 item 1
pub fn hash(bytes: &[u8]) -> ObjectId {
    ObjectId::from_hex(&hex(&Sha256::digest(bytes))).expect("a digest is 64 hex digits")
}

/// `objects/sha256/<2>/<62>.zst`, the 2/62 fanout of git's object store.
pub fn path(vault: &Vault, id: &ObjectId) -> PathBuf {
    let h = id.hex();
    vault
        .objects()
        .join(&h[..2])
        .join(format!("{}.zst", &h[2..]))
}

/// Stores `bytes` durably and returns its id. Bytes already present and
/// sound are left alone; missing or corrupt ones are written again.
/// Callers holding the lock use this through `chain::Txn::put_object`.
/// §FS-append.1 steps 4-5
pub fn put(vault: &Vault, bytes: &[u8]) -> Result<ObjectId, Error> {
    let id = hash(bytes);
    if check(vault, &id).is_ok() {
        return Ok(id);
    }
    let frame = zstd::stream::encode_all(bytes, LEVEL).map_err(|e| Error::io("compress", e))?;
    publish_file(vault, &path(vault, &id), &frame)?;
    Ok(id)
}

/// Reads and checks one object: exactly one zstd frame, no dictionary, and
/// bytes that hash to the id. Errors carry a verify finding code.
pub fn read(vault: &Vault, id: &ObjectId) -> Result<Vec<u8>, (&'static str, String)> {
    let p = path(vault, id);
    let frame = fs::read(&p).map_err(|e| ("object_missing", format!("{}: {e}", p.display())))?;
    let mismatch = |d: &str| ("object_mismatch", format!("{id}: {d}"));
    match zstd::zstd_safe::find_frame_compressed_size(&frame) {
        Ok(n) if n == frame.len() => {}
        _ => return Err(mismatch("not exactly one zstd frame")),
    }
    if zstd::zstd_safe::get_dict_id_from_frame(&frame).is_some() {
        return Err(mismatch("the frame names a dictionary"));
    }
    let bytes = zstd::stream::decode_all(&frame[..]).map_err(|e| mismatch(&e.to_string()))?;
    if &hash(&bytes) != id {
        return Err(mismatch("bytes do not hash to the id"));
    }
    Ok(bytes)
}

/// One object's frame staged in `tmp/` while its bytes were hashed, not yet
/// published. Dropping it unpublished removes the staged file.
#[derive(Debug)]
pub struct Staged {
    pub id: ObjectId,
    pub len: u64,
    tmp: PathBuf,
    published: bool,
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_file(&self.tmp);
        }
    }
}

/// Reads `src` once through one fixed buffer, hashing the bytes as it
/// compresses them into a frame in `tmp/`, so the id names exactly the bytes
/// staged and no object is ever held whole in memory. §FS-append.1 step 4
pub fn stage(vault: &Vault, mut src: impl Read) -> Result<Staged, Error> {
    let tmp = staging_name(vault);
    let mut staged = Staged {
        id: hash(b""),
        len: 0,
        tmp,
        published: false,
    };
    let mut enc = vault
        .create_file(&staged.tmp)
        .and_then(|f| zstd::stream::write::Encoder::new(f, LEVEL))
        .map_err(|e| Error::io("stage", e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUFFER];
    loop {
        let n = match src.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::io("read", e)),
        };
        hasher.update(&buf[..n]);
        enc.write_all(&buf[..n])
            .map_err(|e| Error::io("stage", e))?;
        staged.len += n as u64;
    }
    enc.finish().map_err(|e| Error::io("stage", e))?;
    staged.id = ObjectId::from_hex(&hex(&hasher.finalize())).expect("a digest is 64 hex digits");
    Ok(staged)
}

/// [`stage`] for bytes that may not pass `cap`: it reads one byte past the
/// cap, and bytes over it are `unit_too_large` with limit `object`, their
/// staging removed. §FS-replica.6 item 6 step 6 §FS-replica.13 item 2
pub fn stage_capped(vault: &Vault, src: impl Read, cap: u64) -> Result<Staged, Error> {
    let s = stage(vault, src.take(cap.saturating_add(1)))?;
    if s.len > cap {
        return Err(Error::new("unit_too_large", "object"));
    }
    Ok(s)
}

/// Publishes a staged object durably and returns its id. An object already
/// present and sound is left alone and the staged copy discarded; a missing
/// or corrupt one is replaced. §FS-append.1 steps 4-5
pub fn publish(vault: &Vault, s: Staged) -> Result<ObjectId, Error> {
    if check(vault, &s.id).is_ok() {
        return Ok(s.id.clone());
    }
    place(vault, s)
}

/// Puts a staged object in place, over any copy held, without reading that
/// copy, and makes it durable. §FS-append.1 step 5 §FS-replica.8 item 3
pub fn place(vault: &Vault, mut s: Staged) -> Result<ObjectId, Error> {
    let id = s.id.clone();
    let target = path(vault, &id);
    let dir = target.parent().unwrap_or(vault.root());
    fs::File::open(&s.tmp)
        .and_then(|f| f.sync_all())
        .map_err(|e| Error::io("fsync", e))?;
    ensure_dir(vault, dir)?;
    fs::rename(&s.tmp, &target).map_err(|e| Error::io("publish", e))?;
    s.published = true;
    fsync_renamed(vault, &target)?;
    Ok(id)
}

/// Whether the vault holds an object by presence, as `lstat` finds a
/// regular file at its path; nothing is read. §FS-replica.6 item 3
pub fn held(vault: &Vault, id: &ObjectId) -> bool {
    fs::symlink_metadata(path(vault, id)).is_ok_and(|m| m.file_type().is_file())
}

/// [`read`]'s checks, streamed through one fixed buffer so an object of any
/// size is checked without holding it: exactly one zstd frame, no
/// dictionary, and bytes that hash to the id. §FS-append.1 step 4
pub fn check(vault: &Vault, id: &ObjectId) -> Result<(), (&'static str, String)> {
    open_frame(vault, id).map(drop)
}

/// An object's checked bytes, decoded as they are read through one fixed
/// buffer. §FS-append.1 step 4
pub type Reader = zstd::stream::read::Decoder<'static, io::BufReader<fs::File>>;

/// Opens an object's frame and checks it through that same handle, then
/// rewinds it, so a copy of the frame is of the bytes just checked.
/// §FS-append.1 step 4
pub fn open_frame(vault: &Vault, id: &ObjectId) -> Result<fs::File, (&'static str, String)> {
    check_frame(open_file(vault, id)?, id)
}

/// [`open_frame`]'s checks on a file already opened, such as one the safe
/// opener judged, so the one descriptor is checked and then read.
/// §FS-append.1 step 4 §FS-replica.9 item 2
pub fn check_frame(file: fs::File, id: &ObjectId) -> Result<fs::File, (&'static str, String)> {
    let mismatch = |d: &str| ("object_mismatch", format!("{id}: {d}"));
    let mut dec = decoder(io::BufReader::with_capacity(BUFFER, &file), id)?;
    let mut hasher = Sha256::new();
    io::copy(&mut dec, &mut hasher).map_err(|e| mismatch(&e.to_string()))?;
    let mut rest = dec.finish();
    if !rest
        .fill_buf()
        .map_err(|e| mismatch(&e.to_string()))?
        .is_empty()
    {
        return Err(mismatch("not exactly one zstd frame"));
    }
    if hex(&hasher.finalize()) != id.hex() {
        return Err(mismatch("bytes do not hash to the id"));
    }
    drop(rest);
    (&file)
        .seek(io::SeekFrom::Start(0))
        .map_err(|e| mismatch(&e.to_string()))?;
    Ok(file)
}

/// An object's file, opened; a missing one is `object_missing`.
pub(super) fn open_file(vault: &Vault, id: &ObjectId) -> Result<fs::File, (&'static str, String)> {
    let p = path(vault, id);
    fs::File::open(&p).map_err(|e| ("object_missing", format!("{}: {e}", p.display())))
}

/// The checks a frame passes before any byte of it is decoded: it opens
/// with the zstd magic and names no dictionary. Returns its decoder, which
/// stops at the end of that one frame.
pub(super) fn decoder<R: BufRead>(
    mut r: R,
    id: &ObjectId,
) -> Result<zstd::stream::read::Decoder<'static, R>, (&'static str, String)> {
    let mismatch = |d: &str| ("object_mismatch", format!("{id}: {d}"));
    let head = r.fill_buf().map_err(|e| mismatch(&e.to_string()))?;
    if !head.starts_with(&MAGIC) {
        return Err(mismatch("not exactly one zstd frame"));
    }
    if zstd::zstd_safe::get_dict_id_from_frame(head).is_some() {
        return Err(mismatch("the frame names a dictionary"));
    }
    zstd::stream::read::Decoder::with_buffer(r)
        .map(|d| d.single_frame())
        .map_err(|e| mismatch(&e.to_string()))
}

/// Opens an object for reading: [`open_frame`]'s checks, then its bytes
/// decoded through one fixed buffer as the caller copies them, so reading or
/// exporting an object never holds it whole. §FS-append.1 step 4
pub fn open(vault: &Vault, id: &ObjectId) -> Result<Reader, (&'static str, String)> {
    let file = open_frame(vault, id)?;
    zstd::stream::read::Decoder::with_buffer(io::BufReader::with_capacity(BUFFER, file))
        .map(|d| d.single_frame())
        .map_err(|e| ("object_mismatch", format!("{id}: {e}")))
}

/// Every object file name in the store, as ids, sorted.
pub fn list(vault: &Vault) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = fanout(&vault.objects(), ".zst")
        .iter()
        .filter_map(|h| ObjectId::from_hex(h))
        .collect();
    out.sort();
    out
}

/// The hex names under a 2/62 fanout directory with the given suffix.
pub fn fanout(dir: &std::path::Path, suffix: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(top) = fs::read_dir(dir) else {
        return out;
    };
    for d in top.flatten() {
        let first = d.file_name().to_string_lossy().into_owned();
        let Ok(files) = fs::read_dir(d.path()) else {
            continue;
        };
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if let Some(rest) = name.strip_suffix(suffix) {
                out.push(format!("{first}{rest}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::testing::TempDir;

    #[test]
    fn put_read_round_trip_and_tamper() {
        let t = TempDir::new("objects");
        let v = Vault::create(&t.0.join("v")).unwrap();
        let id = put(&v, b"hello\x7f").unwrap();
        assert_eq!(id, hash(b"hello\x7f"));
        assert_eq!(read(&v, &id).unwrap(), b"hello\x7f");
        assert!(check(&v, &id).is_ok());
        assert_eq!(list(&v), vec![id.clone()]);
        assert_eq!(
            put(&v, b"hello\x7f").unwrap(),
            id,
            "a repeat is the same object"
        );

        let p = path(&v, &id);
        let other = zstd::stream::encode_all(&b"other"[..], 3).unwrap();
        fs::write(&p, &other).unwrap();
        assert_eq!(read(&v, &id).unwrap_err().0, "object_mismatch");
        assert_eq!(check(&v, &id).unwrap_err().0, "object_mismatch");
        let mut two = zstd::stream::encode_all(&b"hel"[..], 3).unwrap();
        two.extend(zstd::stream::encode_all(&b"lo\x7f"[..], 3).unwrap());
        fs::write(&p, &two).unwrap();
        assert_eq!(
            read(&v, &id).unwrap_err().0,
            "object_mismatch",
            "two frames refuse"
        );
        assert_eq!(check(&v, &id).unwrap_err().0, "object_mismatch");
        fs::write(&p, b"").unwrap();
        assert_eq!(check(&v, &id).unwrap_err().0, "object_mismatch");
        put(&v, b"hello\x7f").unwrap();
        assert!(read(&v, &id).is_ok(), "put heals a corrupt copy");
        fs::remove_file(&p).unwrap();
        assert_eq!(read(&v, &id).unwrap_err().0, "object_missing");
        assert_eq!(check(&v, &id).unwrap_err().0, "object_missing");
    }

    /// §FS-append.1 step 4: staging hashes the bytes it compresses; publish
    /// lands them once, a second staging of the same bytes is discarded, and
    /// an unpublished stage leaves nothing in `tmp/`.
    #[test]
    fn stage_publish_and_discard() {
        let t = TempDir::new("objects-stage");
        let v = Vault::create(&t.0.join("v")).unwrap();
        let s = stage(&v, &b"streamed\n"[..]).unwrap();
        assert_eq!((s.id.clone(), s.len), (hash(b"streamed\n"), 9));
        let id = publish(&v, s).unwrap();
        assert_eq!(read(&v, &id).unwrap(), b"streamed\n");
        assert_eq!(
            publish(&v, stage(&v, &b"streamed\n"[..]).unwrap()).unwrap(),
            id
        );
        drop(stage(&v, &b"dropped"[..]).unwrap());
        assert_eq!(fs::read_dir(v.tmp()).unwrap().count(), 0);
        assert_eq!(list(&v), vec![id]);
    }
}
