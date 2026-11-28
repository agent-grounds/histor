//! Work, record, object, scope and git ids, percent-encoding of selector
//! components, and abbreviation matching against a supplied candidate set.
//!
//! Realizes §FS-identifiers.1, §FS-identifiers.2 and §FS-identifiers.3; pure,
//! as §AR-model requires.

use std::fmt;

/// The shortest abbreviation a `record`, `object` or `git` id accepts.
/// §FS-identifiers.3
pub const MIN_PREFIX: usize = 12;

/// True when `s` is non-empty lowercase hexadecimal.
pub fn is_lower_hex(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Lowercase hex of raw bytes.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 15) as usize] as char);
    }
    out
}

macro_rules! typed_hex_id {
    ($(#[$doc:meta])* $name:ident, $prefix:expr, $len:expr) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// The typed prefix, such as `record:`.
            pub const PREFIX: &'static str = $prefix;

            /// Accepts exactly the full lowercase hex digits.
            pub fn from_hex(h: &str) -> Option<Self> {
                (h.len() == $len && is_lower_hex(h)).then(|| Self(h.to_string()))
            }

            /// Accepts the typed form, prefix and full digits.
            pub fn parse(s: &str) -> Option<Self> {
                s.strip_prefix(Self::PREFIX).and_then(Self::from_hex)
            }

            /// The bare hex digits.
            pub fn hex(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}{}", Self::PREFIX, self.0)
            }
        }
    };
}

typed_hex_id!(
    /// `record:<64hex>`, the SHA-256 of a record file's bytes. §FS-records
    RecordId,
    "record:",
    64
);
typed_hex_id!(
    /// `object:<64hex>`, the SHA-256 of an object's uncompressed bytes. §FS-objects.1
    ObjectId,
    "object:",
    64
);
typed_hex_id!(
    /// `histor:v1:<32hex>`, a work; it never abbreviates. §FS-identifiers.3
    WorkId,
    "histor:v1:",
    32
);
typed_hex_id!(
    /// A scope id: 32 bare lowercase hex digits, as records carry it. §FS-records.1
    ScopeId,
    "",
    32
);

/// Whether a byte must be percent-encoded inside a selector component:
/// the reserved delimiters `/`, `#`, `:`, `%`, and the control bytes.
/// §FS-identifiers.2
pub fn is_reserved(b: u8) -> bool {
    matches!(b, b'/' | b'#' | b':' | b'%') || b < 0x20 || b == 0x7f
}

/// Encodes a component, with uppercase hex, so that [`decode_component`]
/// returns it unchanged. §FS-identifiers.2
pub fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii() && is_reserved(ch as u8) {
            out.push_str(&format!("%{:02X}", ch as u8));
        } else {
            out.push(ch);
        }
    }
    out
}

/// Decodes one component exactly once. Raw reserved bytes, lowercase or
/// truncated escapes, an empty component and invalid UTF-8 all refuse.
/// §FS-identifiers.2
pub fn decode_component(s: &str) -> Result<String, String> {
    if s.is_empty() {
        return Err("empty component".into());
    }
    let raw = s.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let b = raw[i];
        if b == b'%' {
            let digits = raw.get(i + 1..i + 3).ok_or("truncated percent escape")?;
            let value = digits.iter().try_fold(0u8, |acc, &d| {
                let v = match d {
                    b'0'..=b'9' => d - b'0',
                    b'A'..=b'F' => d - b'A' + 10,
                    _ => return Err(format!("invalid percent escape in {s:?}")),
                };
                Ok(acc * 16 + v)
            })?;
            out.push(value);
            i += 3;
        } else if is_reserved(b) {
            return Err(format!("reserved byte 0x{b:02x} must be percent-encoded"));
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "component is not valid UTF-8".to_string())
}

/// What a prefix matched within a candidate set.
#[derive(Debug, PartialEq, Eq)]
pub enum Match {
    One(String),
    Nothing,
    /// Every matching candidate, sorted.
    Ambiguous(Vec<String>),
}

/// Matches a hex prefix of at least [`MIN_PREFIX`] digits against the
/// candidate hex ids of one authorized namespace. §FS-identifiers.3
pub fn match_prefix<'a, I>(prefix: &str, candidates: I) -> Match
where
    I: IntoIterator<Item = &'a str>,
{
    let mut found: Vec<String> = candidates
        .into_iter()
        .filter(|c| c.starts_with(prefix))
        .map(str::to_string)
        .collect();
    found.sort();
    found.dedup();
    match found.len() {
        0 => Match::Nothing,
        1 => Match::One(found.remove(0)),
        _ => Match::Ambiguous(found),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_ids_parse_only_their_full_lowercase_form() {
        let h = "ab".repeat(32);
        assert_eq!(RecordId::parse(&format!("record:{h}")).unwrap().hex(), h);
        assert!(RecordId::parse(&format!("record:{}", &h[..63])).is_none());
        assert!(RecordId::parse(&format!("record:{}", h.to_uppercase())).is_none());
        assert!(ObjectId::parse(&format!("record:{h}")).is_none());
        let w = "0f".repeat(16);
        assert_eq!(
            WorkId::parse(&format!("histor:v1:{w}"))
                .unwrap()
                .to_string(),
            format!("histor:v1:{w}")
        );
        assert!(WorkId::parse(&format!("histor:v1:{}", &w[..31])).is_none());
        assert_eq!(ScopeId::parse(&w).unwrap().to_string(), w);
    }

    #[test]
    fn percent_decoding_is_uppercase_and_exactly_once() {
        assert_eq!(decode_component("a%2Fb").unwrap(), "a/b");
        assert_eq!(decode_component("a%2525").unwrap(), "a%25");
        assert!(decode_component("a%2fb").is_err(), "lowercase hex refuses");
        assert!(decode_component("a%2").is_err(), "truncated escape refuses");
        assert!(
            decode_component("a:b").is_err(),
            "raw reserved byte refuses"
        );
        assert!(decode_component("a\u{1}b").is_err(), "raw control refuses");
        assert!(decode_component("a\u{7f}b").is_err(), "raw DEL refuses");
        assert!(decode_component("%FF").is_err(), "invalid UTF-8 refuses");
        assert!(decode_component("").is_err());
        assert_eq!(decode_component("caf\u{e9}").unwrap(), "caf\u{e9}");
    }

    #[test]
    fn encoding_round_trips() {
        for s in [
            "plain",
            "a/b#c:d%e",
            "tab\there",
            "del\u{7f}",
            "caf\u{e9}/x",
        ] {
            assert_eq!(decode_component(&encode_component(s)).unwrap(), s);
        }
        assert_eq!(encode_component("a/b"), "a%2Fb");
    }

    #[test]
    fn prefixes_match_one_nothing_or_several() {
        let ids = ["abc123", "abc456", "def000"];
        assert_eq!(match_prefix("abc1", ids), Match::One("abc123".into()));
        assert_eq!(match_prefix("fff", ids), Match::Nothing);
        assert_eq!(
            match_prefix("abc", ids),
            Match::Ambiguous(vec!["abc123".into(), "abc456".into()])
        );
    }
}
