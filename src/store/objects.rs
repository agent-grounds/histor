//! Objects: the SHA-256 of the uncompressed bytes names them, and each is
//! stored as one dictionary-free zstd frame at `objects/sha256/<2>/<62>.zst`.
//! §FS-objects.1 §AR-store

use std::fs;
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use super::vault::Vault;
use super::{publish_file, Error};
use crate::model::ids::{hex, ObjectId};

/// The zstd level histor writes; compression parameters are not hashed.
const LEVEL: i32 = 3;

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
    if read(vault, &id).is_ok() {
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
        let mut two = zstd::stream::encode_all(&b"hel"[..], 3).unwrap();
        two.extend(zstd::stream::encode_all(&b"lo\x7f"[..], 3).unwrap());
        fs::write(&p, &two).unwrap();
        assert_eq!(
            read(&v, &id).unwrap_err().0,
            "object_mismatch",
            "two frames refuse"
        );
        put(&v, b"hello\x7f").unwrap();
        assert!(read(&v, &id).is_ok(), "put heals a corrupt copy");
        fs::remove_file(&p).unwrap();
        assert_eq!(read(&v, &id).unwrap_err().0, "object_missing");
    }
}
