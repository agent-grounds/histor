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
