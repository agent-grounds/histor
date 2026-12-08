//! The frame codec: a randomized round trip of every frame type through a
//! hand-written PRNG, and caps judged before any payload byte.
//! §FS-replica.4 items 1 and 5

use std::io::{self, Read};

use serde_json::Value;

use super::frame::{self, Header, Type, CAP};
use super::hello::{Acked, ControlDigest, FaultId, Hello, KindName, Offered, Sticky};
use super::proto::{
    abort, abort_scope, empty, is_empty, parse, Code, Detail, Head, Limit, Need, Object, Receipt,
    Refused, REPLICA_CODES,
};
use super::state_frame::{Relayed, State, Verdict};
use crate::model::ids::{hex, ObjectId, RecordId, ScopeId};
use crate::store::canonical;
use crate::store::records::Kind;

/// xorshift64*: enough randomness for a round trip, and no crate.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
    /// At most `max - 1` random bytes.
    fn blob(&mut self, max: u64) -> Vec<u8> {
        let n = self.below(max) as usize;
        self.bytes(n)
    }
    fn hex(&mut self, n: usize) -> String {
        hex(&self.bytes(n / 2))
    }
    fn scope(&mut self) -> ScopeId {
        ScopeId::from_hex(&self.hex(32)).unwrap()
    }
    fn record(&mut self) -> RecordId {
        RecordId::from_hex(&self.hex(64)).unwrap()
    }
    fn object(&mut self) -> ObjectId {
        ObjectId::from_hex(&self.hex(64)).unwrap()
    }
    fn head(&mut self) -> Head {
        Head {
            seq: self.next(),
            head: self.record(),
        }
    }
    fn maybe<T>(&mut self, f: impl FnOnce(&mut Rng) -> T) -> Option<T> {
        (self.below(2) == 0).then(|| f(self))
    }
}

/// A reader that panics on any read past `allowed` bytes: a stall after
/// them would hang a reader that asked for more.
pub(super) struct Stalls<'a> {
    pub bytes: &'a [u8],
    pub allowed: usize,
}

impl Read for Stalls<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        assert!(
            self.allowed > 0,
            "read past the header: the peer stalls here"
        );
        let n = buf.len().min(self.allowed).min(self.bytes.len());
        buf[..n].copy_from_slice(&self.bytes[..n]);
        self.bytes = &self.bytes[n..];
        self.allowed -= n;
        Ok(n)
    }
}

fn random_hello(rng: &mut Rng) -> Hello {
    let kinds = [
        Kind::Bind,
        Kind::Capture,
        Kind::Declare,
        Kind::EraseComplete,
        Kind::EraseIntent,
        Kind::Loss,
    ];
    let scopes = (0..rng.below(4))
        .map(|_| {
            let mut ks: Vec<KindName> = kinds
                .iter()
                .filter(|_| rng.below(2) == 0)
                .map(|k| KindName::of(*k))
                .collect();
            ks.sort();
            Offered {
                scope: rng.scope(),
                epoch: 1 + rng.below(9),
                control: rng.maybe(|r| ControlDigest::from_hex(&r.hex(64)).unwrap()),
                origin: rng.maybe(Rng::head),
                offer: rng.maybe(Rng::head),
                sticky: rng.maybe(|r| Sticky {
                    code: Code::of(REPLICA_CODES[r.below(16) as usize]),
                    fault: r.maybe(|r| FaultId::from_hex(&r.hex(64)).unwrap()),
                }),
                kinds: ks,
            }
        })
        .collect();
    let acked = (0..rng.below(3))
        .map(|_| Acked {
            scope: rng.scope(),
            epoch: 1 + rng.below(3),
            intent: rng.record(),
        })
        .collect();
    Hello {
        histor: "0.1.0+test".into(),
        max_record_bytes: rng.next(),
        scopes,
        acked,
    }
}

fn random_state(rng: &mut Rng) -> State {
    let verdict = [
        Verdict::Send,
        Verdict::Noop,
        Verdict::Behind,
        Verdict::Diverged,
        Verdict::Refused,
    ][rng.below(5) as usize];
    let refused = verdict == Verdict::Refused;
    let code = refused.then(|| {
        Code::of(["scope_forbidden", "epoch_unaccepted", "home_suspended"][rng.below(3) as usize])
    });
    let relayed = |r: &mut Rng| Relayed {
        statement: r.blob(40),
        sig: r.blob(9),
    };
    let control = (code == Some(Code::of("epoch_unaccepted"))).then(|| relayed(rng));
    State {
        scope: rng.scope(),
        epoch: (code != Some(Code::of("scope_forbidden"))).then(|| 1 + rng.below(5)),
        verdict,
        code,
        head: match verdict {
            Verdict::Refused => None,
            Verdict::Behind | Verdict::Diverged => Some(rng.head()),
            Verdict::Send | Verdict::Noop => rng.maybe(Rng::head),
        },
        fork_seq: (verdict == Verdict::Diverged).then(|| rng.next()),
        max_record_bytes: rng.next(),
        max_object_bytes: rng.next(),
        session_bytes: rng.next(),
        repair: rng.below(2) == 0,
        acks: match control {
            Some(_) => vec![],
            None => (0..rng.below(3)).map(|_| relayed(rng)).collect(),
        },
        resume: rng.maybe(relayed),
        control,
    }
}

/// One random frame: its type and its payload, within the type's cap.
fn random_frame(rng: &mut Rng) -> (Type, Vec<u8>) {
    let kind = Type::ALL[rng.below(13) as usize];
    let v: Value = match kind {
        Type::Hello => random_hello(rng).to_value(),
        Type::State => random_state(rng).to_value(),
        Type::Record | Type::Data => return (kind, rng.blob(300)),
        Type::Need => {
            let mut ids: Vec<ObjectId> = (0..rng.below(5)).map(|_| rng.object()).collect();
            ids.sort();
            ids.dedup();
            Need { ids }.to_value()
        }
        Type::Object => Object {
            id: rng.object(),
            size: Some(rng.next()),
        }
        .to_value(),
        Type::Gone => Object {
            id: rng.object(),
            size: None,
        }
        .to_value(),
        Type::Receipt => Receipt {
            scope: rng.scope(),
            epoch: 1 + rng.below(4),
            head: rng.head(),
        }
        .to_value(),
        Type::Refused => Refused {
            scope: rng.maybe(Rng::scope),
            code: Code::of(REPLICA_CODES[rng.below(16) as usize]),
            detail: rng.maybe(|r| match r.below(4) {
                0 => {
                    Detail::Limit([Limit::Record, Limit::Object, Limit::Unit][r.below(3) as usize])
                }
                1 => Detail::Policy(r.object()),
                2 => Detail::Record(r.record()),
                _ => Detail::Object(r.object()),
            }),
        }
        .to_value(),
        Type::Abort => abort(&rng.scope()),
        Type::Commit | Type::Next | Type::Bye => empty(),
    };
    (kind, canonical::to_bytes(&v).unwrap())
}

/// Decodes a control payload of `kind` and encodes it again.
fn again(kind: Type, payload: &[u8]) -> Vec<u8> {
    if matches!(kind, Type::Record | Type::Data) {
        return payload.to_vec();
    }
    let v = parse(payload).unwrap();
    let back = match kind {
        Type::Hello => Hello::decode(payload).unwrap().to_value(),
        Type::State => State::from_value(&v).unwrap().to_value(),
        Type::Record | Type::Data => unreachable!("raw bytes"),
        Type::Need => Need::from_value(&v).unwrap().to_value(),
        Type::Object => Object::header(&v).unwrap().to_value(),
        Type::Gone => Object::gone(&v).unwrap().to_value(),
        Type::Receipt => Receipt::from_value(&v).unwrap().to_value(),
        Type::Refused => Refused::from_value(&v).unwrap().to_value(),
        Type::Abort => abort(&abort_scope(&v).unwrap()),
        Type::Commit | Type::Next | Type::Bye => is_empty(&v).map(|_| empty()).unwrap(),
    };
    canonical::to_bytes(&back).unwrap()
}

/// §FS-replica.4 item 1: random streams of every frame type come back
/// frame for frame, and every payload decodes to itself.
#[test]
fn random_frames_round_trip() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..200 {
        let frames: Vec<(Type, Vec<u8>)> = (0..1 + rng.below(12))
            .map(|_| random_frame(&mut rng))
            .collect();
        let mut wire = Vec::new();
        for (t, p) in &frames {
            frame::write(&mut wire, *t, p).unwrap();
        }
        let mut r = &wire[..];
        for (t, p) in &frames {
            let h = frame::read_header(&mut r).unwrap();
            assert_eq!(
                h,
                Header {
                    kind: *t,
                    len: p.len() as u64
                }
            );
            h.check(u64::from(u32::MAX)).unwrap();
            let got = frame::read_payload(&mut r, &h).unwrap();
            assert_eq!(&got, p);
            assert_eq!(&again(*t, &got), p, "{t:?}");
        }
        assert!(matches!(frame::read_header(&mut r), Err(frame::Error::End)));
    }
}

/// §FS-replica.4 items 1 and 5: a length over its cap is refused from the
/// header alone, so a peer that stalls after it hangs nothing, and a
/// payload allocates its checked length and no more.
#[test]
fn a_cap_is_judged_before_any_payload_byte() {
    for (kind, len, record) in [
        (Type::Hello, CAP + 1, 0),
        (Type::Data, CAP + 1, 0),
        (Type::Record, 101, 100),
    ] {
        let mut wire = (len as u32).to_be_bytes().to_vec();
        wire.push(kind.byte());
        wire.extend_from_slice(&[0; 8]);
        let mut r = Stalls {
            bytes: &wire,
            allowed: 5,
        };
        let h = frame::read_header(&mut r).unwrap();
        assert!(matches!(h.check(record), Err(frame::Error::TooLong(k)) if k == kind));
    }
    let at_cap = Header {
        kind: Type::Data,
        len: CAP,
    };
    at_cap.check(0).unwrap();
    let bytes = vec![7u8; CAP as usize + 10];
    let payload = frame::read_payload(&mut &bytes[..], &at_cap).unwrap();
    assert_eq!(
        (payload.len(), payload.capacity()),
        (CAP as usize, CAP as usize)
    );
    assert!(frame::write(&mut Vec::new(), Type::Need, &vec![0; CAP as usize + 1]).is_err());
    let mut unknown = &[0u8, 0, 0, 0, 0x0e][..];
    assert!(matches!(
        frame::read_header(&mut unknown),
        Err(frame::Error::UnknownType)
    ));
    let mut short = &[0u8, 0, 0, 4, 0x0b, b'{'][..];
    let h = frame::read_header(&mut short).unwrap();
    assert!(matches!(
        frame::read_payload(&mut short, &h),
        Err(frame::Error::Truncated)
    ));
    assert!(matches!(
        frame::read_header(&mut &[0u8, 0][..]),
        Err(frame::Error::Truncated)
    ));
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("broken"))
        }
    }
    assert!(
        matches!(frame::read_header(&mut Broken), Err(frame::Error::Io(e)) if e.to_string() == "broken")
    );
    assert_eq!(Type::from_byte(0), None);
    assert_eq!(Type::from_byte(13), Some(Type::Data));
    let (mut json, mut raw) = (Vec::new(), Vec::new());
    frame::write_json(&mut json, Type::Next, &empty()).unwrap();
    frame::write(&mut raw, Type::Next, b"{}\n").unwrap();
    assert_eq!(json, raw, "a control payload is its canonical bytes");
}
