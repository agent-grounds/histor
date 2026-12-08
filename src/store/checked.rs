//! An object read by a caller that keeps what it reads, its bytes checked
//! in the one pass that yields them, so what the caller copied is what was
//! checked. Verify reads every object it parses or stages this way.
//! §FS-append.1 step 4 §FS-verify.2 item 3

use std::io::{self, BufRead, Read};

use sha2::{Digest, Sha256};

use super::objects::{decoder, open_file, Reader, BUFFER};
use super::vault::Vault;
use crate::model::ids::{hex, ObjectId};

/// An object's bytes for a caller that keeps what it reads, checked in the
/// one pass that yields them. They are decoded through one fixed buffer and
/// hashed as they go, and the read that reaches their end fails unless they
/// were one frame alone in its file and hash to the id. So what the caller
/// copied is what was checked, even were the file rewritten in place
/// meanwhile, and only a caller that reads to the end has checked anything.
/// §FS-append.1 step 4
pub struct CheckedReader {
    id: ObjectId,
    dec: Option<Reader>,
    hasher: Sha256,
    failure: Option<String>,
}

/// Opens an object as a [`CheckedReader`]: the frame's own checks now, its
/// bytes' as they are read. §FS-append.1 step 4
pub fn open(vault: &Vault, id: &ObjectId) -> Result<CheckedReader, (&'static str, String)> {
    let file = open_file(vault, id)?;
    Ok(CheckedReader {
        id: id.clone(),
        dec: Some(decoder(io::BufReader::with_capacity(BUFFER, file), id)?),
        hasher: Sha256::new(),
        failure: None,
    })
}

impl CheckedReader {
    /// Why the bytes read so far cannot be trusted, once a read has failed;
    /// every later read fails the same way.
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    fn fail(&mut self, detail: String) -> io::Error {
        self.failure = Some(detail.clone());
        io::Error::new(io::ErrorKind::InvalidData, detail)
    }
}

impl Read for CheckedReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(d) = &self.failure {
            return Err(io::Error::new(io::ErrorKind::InvalidData, d.clone()));
        }
        let Some(dec) = self.dec.as_mut().filter(|_| !buf.is_empty()) else {
            return Ok(0);
        };
        let n = match dec.read(buf) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
            Err(e) => return Err(self.fail(format!("{}: {e}", self.id))),
        };
        if n > 0 {
            self.hasher.update(&buf[..n]);
            return Ok(n);
        }
        // The end of the frame: nothing may follow it in the file, and what
        // it yielded must hash to the id.
        let mut rest = self.dec.take().expect("open until its end").finish();
        let alone = match rest.fill_buf() {
            Ok(b) => b.is_empty(),
            Err(e) => return Err(self.fail(format!("{}: {e}", self.id))),
        };
        let digest = hex(&std::mem::take(&mut self.hasher).finalize());
        if !alone {
            return Err(self.fail(format!("{}: not exactly one zstd frame", self.id)));
        }
        if digest != self.id.hex() {
            return Err(self.fail(format!("{}: bytes do not hash to the id", self.id)));
        }
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Seek, Write};

    use super::*;
    use crate::store::objects::{path, put};
    use crate::store::testing::TempDir;

    /// §FS-append.1 step 4: a checked reader yields an object's bytes and
    /// judges them at their end, in the same pass: bytes that are not the
    /// id's, a frame not alone in its file, and bytes rewritten in place
    /// after it opened each fail that read and every read after it.
    #[test]
    fn a_checked_read_judges_the_bytes_it_yields() {
        let t = TempDir::new("objects-checked");
        let v = Vault::create(&t.0.join("v")).unwrap();
        let read_all = |id: &ObjectId| {
            let mut r = open(&v, id).unwrap();
            let mut out = Vec::new();
            let got = r
                .read_to_end(&mut out)
                .map(|_| out)
                .map_err(|e| e.to_string());
            let again = r.read(&mut [0u8; 1]).is_err();
            (got, r.failure().map(str::to_string), again)
        };
        let id = put(&v, b"checked\n").unwrap();
        assert_eq!(read_all(&id), (Ok(b"checked\n".to_vec()), None, false));

        let p = path(&v, &id);
        fs::write(&p, zstd::stream::encode_all(&b"other\n"[..], 3).unwrap()).unwrap();
        let (got, failure, again) = read_all(&id);
        assert!(got.unwrap_err().ends_with("bytes do not hash to the id"));
        assert!(failure.is_some() && again);
        let mut two = zstd::stream::encode_all(&b"checked\n"[..], 3).unwrap();
        two.extend(zstd::stream::encode_all(&b"more"[..], 3).unwrap());
        fs::write(&p, &two).unwrap();
        assert!(read_all(&id)
            .0
            .unwrap_err()
            .ends_with("not exactly one zstd frame"));

        // Incompressible, so its frame is longer than the one buffer, and the
        // bytes rewritten lie past what opening it read.
        let mut x = 7u64;
        let big: Vec<u8> = (0..1 << 20)
            .map(|_| {
                x = x
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (x >> 56) as u8
            })
            .collect();
        let id = put(&v, &big).unwrap();
        let mut r = open(&v, &id).unwrap();
        let mut f = fs::OpenOptions::new()
            .write(true)
            .open(path(&v, &id))
            .unwrap();
        f.seek(io::SeekFrom::Start(512 * 1024)).unwrap();
        f.write_all(&[0u8; 4096]).unwrap();
        drop(f);
        assert!(r.read_to_end(&mut Vec::new()).is_err());
        assert!(r.failure().is_some());
    }
}
