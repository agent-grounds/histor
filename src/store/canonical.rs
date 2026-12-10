//! The hand-written canonical JSON serializer and the canonicality check on
//! read. Every byte histor hashes or prints as JSON passes through here.
//! §FS-canonical-json §AR-store
//!
//! `serde_json` parses; it never writes bytes histor hashes or prints.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// The largest bounded integer (line, version, exit). §FS-canonical-json.3
pub const MAX_INT: u64 = (1 << 31) - 1;

/// Serializes `v` canonically, with its one trailing LF. §FS-canonical-json.1
pub fn to_bytes(v: &Value) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    write(&mut out, v)?;
    out.push(b'\n');
    Ok(out)
}

/// Serializes `v` canonically with no trailing LF, for a text row.
pub fn to_line(v: &Value) -> Result<String, String> {
    let mut out = Vec::new();
    write(&mut out, v)?;
    String::from_utf8(out).map_err(|_| "canonical JSON is UTF-8".to_string())
}

/// Appends the canonical form of `v`: sorted ASCII keys, no whitespace,
/// no floats. §FS-canonical-json.1 §FS-canonical-json.3
pub fn write(out: &mut Vec<u8>, v: &Value) -> Result<(), String> {
    match v {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Value::Number(n) => match n.as_u64() {
            Some(u) if u <= MAX_INT => out.extend_from_slice(u.to_string().as_bytes()),
            _ => return Err(format!("number {n} is not an integer in 0..=2^31-1")),
        },
        Value::String(s) => write_string(out, s),
        Value::Array(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write(out, item)?;
            }
            out.push(b']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            if let Some(k) = keys.iter().find(|k| !k.is_ascii()) {
                return Err(format!("object key {k:?} is not ASCII"));
            }
            keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            out.push(b'{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write_string(out, key);
                out.push(b':');
                write(out, &map[key.as_str()])?;
            }
            out.push(b'}');
        }
    }
    Ok(())
}

/// `\"`, `\\`, the five short control escapes, lowercase `\u00xx` for the
/// other C0 controls, and every other scalar (`/` and DEL included) literal.
/// §FS-canonical-json.2
fn write_string(out: &mut Vec<u8>, s: &str) {
    out.push(b'"');
    for &b in s.as_bytes() {
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            0x08 => out.extend_from_slice(b"\\b"),
            b'\t' => out.extend_from_slice(b"\\t"),
            b'\n' => out.extend_from_slice(b"\\n"),
            0x0c => out.extend_from_slice(b"\\f"),
            b'\r' => out.extend_from_slice(b"\\r"),
            0x00..=0x1f => out.extend_from_slice(format!("\\u{b:04x}").as_bytes()),
            _ => out.push(b),
        }
    }
    out.push(b'"');
}

/// Parses bytes histor reads as its own and requires them canonical:
/// re-serializing yields the same bytes. §FS-canonical-json.5
pub fn parse(bytes: &[u8]) -> Result<Value, String> {
    if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        return Err("byte order mark".into());
    }
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("not JSON: {e}"))?;
    let again = to_bytes(&v)?;
    if again != bytes {
        return Err("bytes are not in canonical form".into());
    }
    Ok(v)
}

/// A canonical decimal string for uint64 counts, `seq`, byte counts and
/// micro-USD. §FS-canonical-json.3
pub fn decimal(n: u64) -> String {
    n.to_string()
}

/// `YYYY-MM-DDTHH:MM:SS.ffffffZ` in UTC, formatted by hand.
/// §FS-canonical-json.4
pub fn utc_time(t: SystemTime) -> String {
    let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (y, m, day) = civil_from_days(days as i64);
    format!(
        "{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}.{:06}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        d.subsec_micros()
    )
}

/// [`utc_time`] of a time before the year 10000, `None` past it: a
/// canonical time has four digits of year. §FS-canonical-json.4
pub fn utc_time_written(t: SystemTime) -> Option<String> {
    Some(utc_time(t)).filter(|s| s.len() == 27)
}

/// Reads back a time [`utc_time`] wrote: `None` for anything it would not
/// write itself, an impossible date included. §FS-canonical-json.4
pub fn parse_utc(s: &str) -> Option<SystemTime> {
    let b = s.as_bytes();
    let form = b.len() == 27
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            26 => *c == b'Z',
            _ => c.is_ascii_digit(),
        });
    if !form {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<u64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let days = days_from_civil(y as i64, m as i64, d as i64);
    let secs = days * 86_400 + (n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?) as i64;
    let micros = u64::try_from(secs).ok()? * 1_000_000 + n(20..26)?;
    let t = UNIX_EPOCH.checked_add(std::time::Duration::from_micros(micros))?;
    (utc_time(t) == s).then_some(t)
}

/// Howard Hinnant's civil-to-days conversion, the inverse of the one below.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Howard Hinnant's days-to-civil conversion.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    fn canon(v: Value) -> String {
        String::from_utf8(to_bytes(&v).unwrap()).unwrap()
    }

    #[test]
    fn keys_sort_recursively_with_one_trailing_lf() {
        let v = json!({"b": 1, "a": {"z": null, "B": [true, false]}, "A": "x"});
        assert_eq!(
            canon(v),
            "{\"A\":\"x\",\"a\":{\"B\":[true,false],\"z\":null},\"b\":1}\n"
        );
    }

    #[test]
    fn controls_escape_and_del_stays_literal() {
        let s: String = (0u8..0x20)
            .map(char::from)
            .chain(['\u{7f}', '/', '"', '\\', 'é'])
            .collect();
        let out = canon(json!(s));
        let expected = concat!(
            "\"\\u0000\\u0001\\u0002\\u0003\\u0004\\u0005\\u0006\\u0007",
            "\\b\\t\\n\\u000b\\f\\r\\u000e\\u000f",
            "\\u0010\\u0011\\u0012\\u0013\\u0014\\u0015\\u0016\\u0017",
            "\\u0018\\u0019\\u001a\\u001b\\u001c\\u001d\\u001e\\u001f",
            "\u{7f}/\\\"\\\\é\"\n"
        );
        assert_eq!(out, expected);
        assert!(out.as_bytes().contains(&0x7f), "DEL is a literal byte");
        assert_eq!(parse(out.as_bytes()).unwrap(), json!(s));
    }

    #[test]
    fn numbers_are_bounded_integers() {
        assert_eq!(canon(json!(0)), "0\n");
        assert_eq!(canon(json!(MAX_INT)), "2147483647\n");
        assert!(to_bytes(&json!(MAX_INT + 1)).is_err());
        assert!(to_bytes(&json!(-1)).is_err());
        assert!(to_bytes(&json!(1.5)).is_err());
        assert_eq!(decimal(0), "0");
        assert_eq!(decimal(u64::MAX), "18446744073709551615");
    }

    #[test]
    fn non_ascii_keys_refuse() {
        assert!(to_bytes(&json!({"é": 1})).is_err());
    }

    #[test]
    fn reading_requires_canonical_bytes() {
        assert!(parse(b"{\"a\":1}\n").is_ok());
        for bad in [
            &b"{\"a\":1}"[..],
            b"{\"a\":1}\n\n",
            b"{ \"a\":1}\n",
            b"{\"b\":1,\"a\":2}\n",
            b"{\"a\":1,\"a\":1}\n",
            b"\"\\u007f\"\n",
            b"\"\\/\"\n",
            b"\"\\u000A\"\n",
            b"1.0\n",
            b"\xef\xbb\xbf1\n",
        ] {
            assert!(parse(bad).is_err(), "{:?}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn times_are_utc_microseconds() {
        assert_eq!(utc_time(UNIX_EPOCH), "1970-01-01T00:00:00.000000Z");
        let t = UNIX_EPOCH + Duration::new(951_782_400 + 3661, 123_456_789);
        assert_eq!(utc_time(t), "2000-02-29T01:01:01.123456Z");
    }

    /// §FS-canonical-json.4 §FS-replica.9 item 9: a time reads back only in
    /// the one form written.
    #[test]
    fn a_time_reads_back_only_in_the_form_it_is_written() {
        for t in ["1970-01-01T00:00:00.000000Z", "2000-02-29T01:01:01.123456Z"] {
            assert_eq!(parse_utc(t).map(utc_time).as_deref(), Some(t));
        }
        for secs in [0, 951_782_400 + 3661, 4_102_444_799, 1_798_761_600] {
            let t = UNIX_EPOCH + Duration::new(secs, 654_321_000);
            assert_eq!(parse_utc(&utc_time(t)), Some(t), "{secs}");
        }
        for bad in [
            "2000-02-30T00:00:00.000000Z",
            "2001-02-29T00:00:00.000000Z",
            "2000-13-01T00:00:00.000000Z",
            "2000-01-01T24:00:00.000000Z",
            "2000-01-01T00:00:00.000000",
            "2000-01-01T00:00:00Z",
            "2000-01-01 00:00:00.000000Z",
            "+000-01-01T00:00:00.000000Z",
            "+200-01-01T00:00:00.000000Z",
            "1969-12-31T23:59:59.000000Z",
            "",
        ] {
            assert_eq!(parse_utc(bad), None, "{bad}");
        }
    }
}
