//! The frame codec of `histor.replica.v1`: a big-endian u32 payload length,
//! a u8 type and the payload. The header is read alone, so the session can
//! judge a frame's sequence from its type and its length against the type's
//! cap before any payload byte is read. §FS-replica.4 items 1 and 5

use std::io::{self, Read, Write};

use serde_json::Value;

use crate::store::canonical;

/// The cap of every control payload, and of one data frame. §FS-replica.4 item 1
pub const CAP: u64 = 1 << 20;

/// The thirteen frame types, in wire order from `01`. §FS-replica.4 item 1
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Hello,
    State,
    Record,
    Need,
    Object,
    Gone,
    Commit,
    Receipt,
    Refused,
    Next,
    Bye,
    Abort,
    Data,
}

impl Type {
    pub const ALL: [Type; 13] = [
        Type::Hello,
        Type::State,
        Type::Record,
        Type::Need,
        Type::Object,
        Type::Gone,
        Type::Commit,
        Type::Receipt,
        Type::Refused,
        Type::Next,
        Type::Bye,
        Type::Abort,
        Type::Data,
    ];

    pub fn byte(self) -> u8 {
        Type::ALL
            .iter()
            .position(|t| *t == self)
            .expect("every type is listed") as u8
            + 1
    }

    pub fn from_byte(b: u8) -> Option<Type> {
        Type::ALL.get(usize::from(b).checked_sub(1)?).copied()
    }

    /// The largest payload of this type: a record's is the session's
    /// `max_record_bytes`, every other type's 1 MiB. §FS-replica.4 item 1
    pub fn cap(self, record: u64) -> u64 {
        match self {
            Type::Record => record,
            _ => CAP,
        }
    }
}

/// Why a frame could not be read. None carries a byte of the input.
#[derive(Debug)]
pub enum Error {
    /// End of input at a frame boundary.
    End,
    /// End of input inside a frame's header or payload.
    Truncated,
    /// A type byte the protocol does not define.
    UnknownType,
    /// A length over its type's cap, found before any payload byte.
    TooLong(Type),
    Io(io::Error),
}

/// A frame's header: its type and its payload's length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub kind: Type,
    pub len: u64,
}

impl Header {
    /// Checks the length against the type's cap, before any payload byte is
    /// read. §FS-replica.4 item 1
    pub fn check(&self, record: u64) -> Result<(), Error> {
        match self.len > self.kind.cap(record) {
            true => Err(Error::TooLong(self.kind)),
            false => Ok(()),
        }
    }
}

/// Reads into `buf` until it is full or input ends, and says how much came.
fn fill(r: &mut impl Read, buf: &mut [u8]) -> Result<usize, Error> {
    let mut got = 0;
    while got < buf.len() {
        match r.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(Error::Io(e)),
        }
    }
    Ok(got)
}

/// Reads the next frame's five header bytes, and nothing more.
pub fn read_header(r: &mut impl Read) -> Result<Header, Error> {
    let mut buf = [0u8; 5];
    match fill(r, &mut buf)? {
        0 => return Err(Error::End),
        5 => {}
        _ => return Err(Error::Truncated),
    }
    let len = u64::from(u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]));
    let kind = Type::from_byte(buf[4]).ok_or(Error::UnknownType)?;
    Ok(Header { kind, len })
}

/// Reads a checked header's payload. It allocates the header's length,
/// which [`Header::check`] bounded, and never more.
pub fn read_payload(r: &mut impl Read, h: &Header) -> Result<Vec<u8>, Error> {
    let len = usize::try_from(h.len).map_err(|_| Error::TooLong(h.kind))?;
    let mut buf = vec![0u8; len];
    match fill(r, &mut buf)? {
        n if n == len => Ok(buf),
        _ => Err(Error::Truncated),
    }
}

/// Writes one frame. A payload over its type's cap, a record's over what a
/// u32 holds, is refused before any byte is written.
pub fn write(w: &mut impl Write, kind: Type, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .ok()
        .filter(|n| u64::from(*n) <= kind.cap(u64::from(u32::MAX)));
    let Some(len) = len else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a frame payload over its cap",
        ));
    };
    let mut header = [0u8; 5];
    header[..4].copy_from_slice(&len.to_be_bytes());
    header[4] = kind.byte();
    w.write_all(&header)?;
    w.write_all(payload)
}

/// Writes a control frame whose payload is `v`'s canonical bytes.
/// §FS-canonical-json
pub fn write_json(w: &mut impl Write, kind: Type, v: &Value) -> io::Result<()> {
    let bytes =
        canonical::to_bytes(v).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    write(w, kind, &bytes)
}
