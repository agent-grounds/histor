//! Scope images: a vault whose chain is the prefix through the later of the
//! cut and the last erasure record, without tombstoned bytes. §FS-restore.6

use std::fs;
use std::path::Path;

use crate::model::ids::RecordId;
use crate::store::records::{self, Record};
use crate::store::vault::Vault;
use crate::store::{index, objects, publish_file, publish_from, Error, Store};

/// Writes the image into `staged`, a path that does not exist yet, and
/// returns its head and the number of objects it holds.
pub fn write(store: &Store, cut: &RecordId, staged: &Path) -> Result<(RecordId, usize), Error> {
    let full = store.chain(&store.head()?)?;
    let seq = |id: &RecordId| full.iter().find(|(i, _)| i == id).map(|(_, r)| r.seq);
    let last_erasure = crate::trace::erasure_head(&full);
    let head = match last_erasure {
        Some(e) if seq(e) > seq(cut) => e.clone(),
        _ => cut.clone(),
    };
    let chain: Vec<(RecordId, Record)> = store.chain(&head)?;
    let erased = &store.erasures()?.targets;
    let dst = Vault::create(staged)?;
    for (id, _) in &chain {
        let bytes =
            fs::read(records::path(&store.vault, id)).map_err(|e| Error::io("read record", e))?;
        publish_file(&dst, &records::path(&dst, id), &bytes)?;
    }
    let mut n = 0;
    for o in Store::referenced(&chain)
        .iter()
        .filter(|o| !erased.contains(o))
    {
        // Checked, then copied frame and all through one fixed buffer.
        // §FS-append.1 step 4
        let mut frame = objects::open_frame(&store.vault, o).map_err(|(code, d)| {
            // A corrupt object refuses as the corruption it is. §FS-restore.5
            let code = if code == "object_mismatch" {
                code
            } else {
                "bytes_missing"
            };
            Error::new(code, d)
        })?;
        publish_from(&dst, &objects::path(&dst, o), &mut frame)?;
        n += 1;
    }
    publish_file(&dst, &dst.head_file(), format!("{head}\n").as_bytes())?;
    index::rebuild(&dst, &head, &chain)?;
    Ok((head, n))
}
