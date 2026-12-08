//! An object read by a caller that keeps what it reads, its bytes checked
//! in the one pass that yields them, so what the caller copied is what was
//! checked. Verify reads every object it parses or stages this way, and the
//! sender reads an origin's frames through the bounded form, which also
//! caps what a frame may cost to decode.
//! §FS-append.1 step 4 §FS-verify.2 item 3 §FS-replica.9 item 2

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};

use sha2::{Digest, Sha256};

use super::objects::{decoder, open_file, BUFFER};
use super::vault::Vault;
use crate::model::ids::{hex, ObjectId};

/// The largest window a bounded decode accepts, as a log: 128 MiB.
/// §FS-replica.9 item 2
pub const WINDOW_LOG_MAX: u32 = 27;

type Decoder = zstd::stream::read::Decoder<'static, BufReader<io::Take<File>>>;

/// An object's bytes for a caller that keeps what it reads, checked in the
/// one pass that yields them. They are decoded through one fixed buffer and
/// hashed as they go, and the read that reaches their end fails unless they
/// were one frame alone in its file and hash to the id. So what the caller
/// copied is what was checked, even were the file rewritten in place
/// meanwhile, and only a caller that reads to the end has checked anything.
/// §FS-append.1 step 4
pub struct CheckedReader {
    id: ObjectId,
    dec: Option<Decoder>,
    hasher: Sha256,
    failure: Option<(&'static str, String)>,
    /// The most bytes a bounded read yields; one more fails it.
    max: Option<u64>,
    yielded: u64,
}

/// Opens an object as a [`CheckedReader`]: the frame's own checks now, its
/// bytes' as they are read. §FS-append.1 step 4
pub fn open(vault: &Vault, id: &ObjectId) -> Result<CheckedReader, (&'static str, String)> {
    reader(open_file(vault, id)?, id, u64::MAX, None)
}

/// The bounded decoder, for a frame histor did not write and must decode
/// before its hash is known: the sender's read of an origin object, from a
/// file the safe opener judged. Beyond [`open`]'s checks, the frame's window
/// may be at most 2^27 bytes, the frame at most the compress bound of
/// `limit`, the object limit, and its bytes at most `max_bytes`: one byte
/// more is `unit_too_large`. The frame's cap stays the limit's when fewer
/// bytes may be decoded, so a decode stopped early meets its cap before a
/// frame cut short. Only the sender uses it; home never decodes what a peer
/// chose. §FS-replica.9 item 2 §FS-replica.5 item 4 §FS-replica.6 item 5
pub fn bounded(
    file: File,
    id: &ObjectId,
    limit: u64,
    max_bytes: u64,
) -> Result<CheckedReader, (&'static str, String)> {
    let frame = usize::try_from(limit.max(max_bytes))
        .ok()
        .map(zstd::zstd_safe::compress_bound)
        .filter(|b| *b > 0)
        .map_or(u64::MAX, |b| b as u64);
    reader(file, id, frame, Some(max_bytes))
}

/// A checked reader of `file`, which reads at most one byte past `frame`.
fn reader(
    file: File,
    id: &ObjectId,
    frame: u64,
    max: Option<u64>,
) -> Result<CheckedReader, (&'static str, String)> {
    let input = BufReader::with_capacity(BUFFER, file.take(frame.saturating_add(1)));
    let mut dec = decoder(input, id)?;
    if max.is_some() {
        dec.window_log_max(WINDOW_LOG_MAX)
            .map_err(|e| ("object_mismatch", format!("{id}: {e}")))?;
    }
    Ok(CheckedReader {
        id: id.clone(),
        dec: Some(dec),
        hasher: Sha256::new(),
        failure: None,
        max,
        yielded: 0,
    })
}

impl CheckedReader {
    /// Why the bytes read so far cannot be trusted, once a read has failed;
    /// every later read fails the same way.
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_ref().map(|(_, d)| d.as_str())
    }

    /// The code of that failure: `unit_too_large` when a bounded read passed
    /// its cap, `object_mismatch` otherwise.
    pub fn failure_code(&self) -> Option<&'static str> {
        self.failure.as_ref().map(|(c, _)| *c)
    }

    fn fail(&mut self, code: &'static str, detail: String) -> io::Error {
        self.failure = Some((code, detail.clone()));
        io::Error::new(io::ErrorKind::InvalidData, detail)
    }
}

impl Read for CheckedReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some((_, d)) = &self.failure {
            return Err(io::Error::new(io::ErrorKind::InvalidData, d.clone()));
        }
        let Some(dec) = self.dec.as_mut().filter(|_| !buf.is_empty()) else {
            return Ok(0);
        };
        // A bounded read asks for at most one byte past its cap.
        let room = self.max.map_or(buf.len(), |m| {
            let left = m.saturating_add(1) - self.yielded;
            buf.len().min(usize::try_from(left).unwrap_or(usize::MAX))
        });
        let n = match dec.read(&mut buf[..room]) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
            Err(e) => return Err(self.fail("object_mismatch", format!("{}: {e}", self.id))),
        };
        if n > 0 {
            self.yielded += n as u64;
            if self.max.is_some_and(|m| self.yielded > m) {
                let d = format!("{}: decodes past {} bytes", self.id, self.yielded - 1);
                return Err(self.fail("unit_too_large", d));
            }
            self.hasher.update(&buf[..n]);
            return Ok(n);
        }
        // The end of the frame: nothing may follow it in the file, a bounded
        // frame must end within its cap, and what it yielded must hash to
        // the id.
        let mut rest = self.dec.take().expect("open until its end").finish();
        let alone = match rest.fill_buf() {
            Ok(b) => b.is_empty() && rest.get_ref().limit() > 0,
            Err(e) => return Err(self.fail("object_mismatch", format!("{}: {e}", self.id))),
        };
        let digest = hex(&std::mem::take(&mut self.hasher).finalize());
        if !alone {
            let d = format!("{}: not exactly one zstd frame", self.id);
            return Err(self.fail("object_mismatch", d));
        }
        if digest != self.id.hex() {
            let d = format!("{}: bytes do not hash to the id", self.id);
            return Err(self.fail("object_mismatch", d));
        }
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Seek, Write};

    use super::*;
    use crate::store::objects::{hash, path, put};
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

    /// A frame of `hi` as one raw block, after the frame header descriptor
    /// `fhd` and the header fields `fields`.
    fn raw_frame(fhd: u8, fields: &[u8]) -> Vec<u8> {
        let mut f = vec![0x28, 0xb5, 0x2f, 0xfd, fhd];
        f.extend(fields);
        // The block header: last, raw, two bytes.
        f.extend([(2 << 3) | 1, 0, 0]);
        f.extend(b"hi");
        f
    }

    /// §FS-replica.9 item 2: the bounded decoder yields bytes within its
    /// bounds and refuses a window past 2^27, a frame naming a dictionary,
    /// two frames, a trailing byte, bytes past its cap, a frame longer than
    /// the compress bound of its limit and bytes that are not the id's; a
    /// cap below the limit is met before the frame's (§FS-replica.5 item 4).
    #[test]
    fn the_bounded_decoder_refuses_what_passes_its_bounds() {
        let t = TempDir::new("objects-bounded");
        let p = t.0.join("frame");
        let within = |frame: &[u8], id: &ObjectId, limit: u64, max: u64| {
            fs::write(&p, frame).unwrap();
            let mut r = bounded(File::open(&p).unwrap(), id, limit, max).map_err(|(c, _)| c)?;
            let mut out = Vec::new();
            match r.read_to_end(&mut out) {
                Ok(_) => Ok(out),
                Err(_) => Err(r.failure_code().expect("a failed read says why")),
            }
        };
        let run = |frame: &[u8], id: &ObjectId, max: u64| within(frame, id, max, max);
        let hi = hash(b"hi");
        // A window descriptor of exponent 17 is 2^27, of 18 is 2^28.
        assert_eq!(run(&raw_frame(0, &[17 << 3]), &hi, 2), Ok(b"hi".to_vec()));
        assert_eq!(
            run(&raw_frame(0, &[18 << 3]), &hi, 2),
            Err("object_mismatch")
        );
        // Single segment with a one-byte content size, and with dictionary 7.
        assert_eq!(run(&raw_frame(0x20, &[2]), &hi, 2), Ok(b"hi".to_vec()));
        assert_eq!(
            run(&raw_frame(0x21, &[7, 2]), &hi, 2),
            Err("object_mismatch")
        );

        let bytes = b"bounded\n".repeat(100);
        let id = hash(&bytes);
        let good = zstd::stream::encode_all(&bytes[..], 3).unwrap();
        assert_eq!(run(&good, &id, 800), Ok(bytes.clone()));
        assert_eq!(run(&good, &id, 799), Err("unit_too_large"));
        assert_eq!(run(&good, &hi, 800), Err("object_mismatch"));
        let mut two = good.clone();
        two.extend(&good);
        assert_eq!(run(&two, &id, 1600), Err("object_mismatch"));
        let mut trailing = good.clone();
        trailing.push(0);
        assert_eq!(run(&trailing, &id, 800), Err("object_mismatch"));

        // Within the output cap but past the compress bound of 2 bytes, 65:
        // 30 empty raw blocks before the last one, 101 bytes in all.
        let mut long = vec![0x28, 0xb5, 0x2f, 0xfd, 0, 17 << 3];
        (0..30).for_each(|_| long.extend([0, 0, 0]));
        long.extend([(2 << 3) | 1, 0, 0]);
        long.extend(b"hi");
        assert_eq!(long.len(), 101);
        assert_eq!(run(&long, &hi, 2), Err("object_mismatch"));
        assert_eq!(run(&long, &hi, 64), Ok(b"hi".to_vec()));

        // A first block that compresses to more than the compress bound of a
        // small cap: under a larger limit it is read on and decoded one byte
        // past the cap; under that cap alone its frame is cut short.
        let mut x = 7u64;
        let text: Vec<u8> = (0..64 << 10)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                b'a' + (x & 15) as u8
            })
            .collect();
        let frame = zstd::stream::encode_all(&text[..], 3).unwrap();
        assert!(frame.len() > 4096, "{}", frame.len());
        let id = hash(&text);
        assert_eq!(within(&frame, &id, 1 << 20, 1000), Err("unit_too_large"));
        assert_eq!(run(&frame, &id, 1000), Err("object_mismatch"));
        assert_eq!(within(&frame, &id, 1 << 20, 64 << 10), Ok(text));
    }
}
