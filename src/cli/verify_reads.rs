//! How verify reads on an object whose presence and hash check passed:
//! through `checked::open`, one buffer and one pass that checks the bytes
//! again as it yields them, so what verify parses or stages is what it
//! checked. A read that fails after the check passed refuses verify rather
//! than leave a check unrun. §FS-verify.2 item 3 §FS-append.1 step 4

use std::collections::BTreeSet;
use std::io::{self, Read};

use serde_json::Value;

use crate::git::bundle_header::{self, Header};
use crate::model::ids::ObjectId;
use crate::model::trees::Tree;
use crate::store::vault::Vault;
use crate::store::{canonical, checked, Error};

/// The objects whose presence and hash check passed: the only ones verify
/// reads on. §FS-verify.2 item 3
pub type Sound = BTreeSet<ObjectId>;

/// Why verify gives no answer: an object whose check passed could not then
/// be read, for memory, I/O, or bytes changed meanwhile. §FS-verify.2 item 3
pub fn unread(id: &ObjectId, detail: impl std::fmt::Display) -> Error {
    Error::new(
        "io_failed",
        format!("{id}: could not be read after its check passed: {detail}"),
    )
}

/// A sound object's bytes, decoded through one fixed buffer and checked
/// again in the same pass; `None` for any other object, whose failed check
/// is already a finding. §FS-append.1 step 4
pub fn decoded(vault: &Vault, sound: &Sound, id: &ObjectId) -> Result<Option<Vec<u8>>, Error> {
    if !sound.contains(id) {
        return Ok(None);
    }
    let mut r = checked::open(vault, id).map_err(|(_, d)| unread(id, d))?;
    let mut out = Vec::new();
    r.read_to_end(&mut out).map_err(|e| unread(id, e))?;
    Ok(Some(out))
}

/// A sound object's bytes as canonical JSON.
pub fn json(vault: &Vault, sound: &Sound, id: Option<&ObjectId>) -> Result<Option<Value>, Error> {
    let Some(id) = id else {
        return Ok(None);
    };
    Ok(decoded(vault, sound, id)?.and_then(|b| canonical::parse(&b).ok()))
}

/// A sound object read as a tree.
pub fn tree(vault: &Vault, sound: &Sound, id: Option<&ObjectId>) -> Result<Option<Tree>, Error> {
    Ok(json(vault, sound, id)?.and_then(|v| Tree::from_value(&v).ok()))
}

/// A sound bundle's header, read without its pack, which is then read
/// through to its end only to check it, so the header is of the bytes
/// checked. `None` when no header reads within its bound. §FS-append.1 step 4
pub fn header(vault: &Vault, id: &ObjectId) -> Result<Option<Header>, Error> {
    let mut r = checked::open(vault, id).map_err(|(_, d)| unread(id, d))?;
    let h = bundle_header::read(&mut r);
    io::copy(&mut r, &mut io::sink()).map_err(|e| unread(id, e))?;
    Ok(h)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::store::objects::{path, put};
    use crate::store::testing::TempDir;

    /// §FS-verify.2 item 3: a bundle's header is of the bytes its check
    /// passed, its pack read through only to check them, and so is a tree's
    /// or a body's JSON: bytes that change after the check, to another
    /// bundle whose header reads, refuse verify `io_failed`, naming the
    /// object, rather than be judged unchecked.
    #[test]
    fn bytes_changed_after_their_check_refuse() {
        let t = TempDir::new("verify-reads");
        let v = Vault::create(&t.0.join("v")).unwrap();
        let bundle = |tip: &str| format!("# v2 git bundle\n{} HEAD\n\nPACK", tip.repeat(40));
        let id = put(&v, bundle("a").as_bytes()).unwrap();
        let sound = Sound::from([id.clone()]);
        let h = header(&v, &id).unwrap().unwrap();
        assert_eq!(h.refs, vec![("a".repeat(40), "HEAD".to_string())]);
        assert_eq!(decoded(&v, &sound, &id).unwrap(), Some(bundle("a").into()));
        assert_eq!(decoded(&v, &Sound::new(), &id).unwrap(), None);

        let other = zstd::stream::encode_all(bundle("b").as_bytes(), 3).unwrap();
        fs::write(path(&v, &id), other).unwrap();
        let want = format!("{id}: could not be read after its check passed: ");
        for e in [
            header(&v, &id).unwrap_err(),
            decoded(&v, &sound, &id).unwrap_err(),
        ] {
            assert_eq!(e.code, "io_failed");
            assert!(e.detail.starts_with(&want), "{}", e.detail);
            assert!(
                e.detail.ends_with("bytes do not hash to the id"),
                "{}",
                e.detail
            );
        }
    }
}
