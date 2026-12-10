//! Trees: `{schema: "histor.tree.v1", entries}`, their order and refusals,
//! modes, kinds and omissions. §FS-objects.2 §FS-objects.3

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

use super::ids::ObjectId;

pub const TREE_SCHEMA: &str = "histor.tree.v1";

/// An entry mode. §FS-objects.2 item 3
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    File,
    Executable,
    Symlink,
    Directory,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::File => "100644",
            Mode::Executable => "100755",
            Mode::Symlink => "120000",
            Mode::Directory => "040000",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "100644" => Mode::File,
            "100755" => Mode::Executable,
            "120000" => Mode::Symlink,
            "040000" => Mode::Directory,
            _ => return None,
        })
    }
}

/// What an entry's bytes are. §FS-objects.2 item 4
pub const KINDS: [&str; 9] = [
    "file",
    "directory",
    "symlink",
    "prompt",
    "config",
    "transcript",
    "archive",
    "bundle",
    "forge",
];

/// One tree entry. `path` holds the raw path bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: Vec<u8>,
    pub kind: String,
    pub mode: Mode,
    pub object: Option<ObjectId>,
    pub bytes: u64,
}

/// A validated tree: entries sorted by raw path bytes, no refused path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub entries: Vec<Entry>,
}

/// Refuses empty, absolute, traversing, `.`, `..`, empty-component and NUL
/// paths. §FS-objects.2 item 2
pub fn check_path(path: &[u8]) -> Result<(), String> {
    if path.is_empty() {
        return Err("empty path".into());
    }
    if path.contains(&0) {
        return Err("path contains NUL".into());
    }
    if path[0] == b'/' {
        return Err("absolute path".into());
    }
    for part in path.split(|&b| b == b'/') {
        match part {
            b"" => return Err("empty path component".into()),
            b"." | b".." => return Err("dot or traversing path component".into()),
            _ => {}
        }
    }
    Ok(())
}

impl Tree {
    /// Sorts and validates the entries.
    pub fn new(mut entries: Vec<Entry>) -> Result<Tree, String> {
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        for (i, e) in entries.iter().enumerate() {
            check_path(&e.path)?;
            if i > 0 && entries[i - 1].path == e.path {
                return Err("duplicate path".into());
            }
            if !KINDS.contains(&e.kind.as_str()) {
                return Err(format!("unknown entry kind {:?}", e.kind));
            }
            // Restore places an entry by its kind, so the kind and mode agree.
            // §FS-objects.2 item 4
            let agrees = match e.kind.as_str() {
                "directory" => e.mode == Mode::Directory,
                "symlink" => e.mode == Mode::Symlink,
                _ => matches!(e.mode, Mode::File | Mode::Executable),
            };
            if !agrees {
                return Err(format!("a {:?} entry has mode {}", e.kind, e.mode.as_str()));
            }
            match (e.mode, &e.object) {
                (Mode::Directory, None) if e.bytes == 0 => {}
                (Mode::Directory, _) => {
                    return Err("a directory has object null and bytes \"0\"".into())
                }
                (_, None) => return Err("a non-directory entry names its object".into()),
                _ => {}
            }
        }
        Ok(Tree { entries })
    }

    /// The object ids the tree references, sorted and unique.
    pub fn objects(&self) -> BTreeSet<ObjectId> {
        self.entries
            .iter()
            .filter_map(|e| e.object.clone())
            .collect()
    }

    pub fn to_value(&self) -> Value {
        let entries: Vec<Value> = self
            .entries
            .iter()
            .map(|e| {
                let mut m = Map::new();
                m.insert("bytes".into(), json!(e.bytes.to_string()));
                m.insert("kind".into(), json!(e.kind));
                m.insert("mode".into(), json!(e.mode.as_str()));
                m.insert(
                    "object".into(),
                    e.object
                        .as_ref()
                        .map_or(Value::Null, |o| json!(o.to_string())),
                );
                let (key, value) = path_field(&e.path);
                m.insert(key.into(), json!(value));
                Value::Object(m)
            })
            .collect();
        json!({"schema": TREE_SCHEMA, "entries": entries})
    }

    pub fn from_value(v: &Value) -> Result<Tree, String> {
        let m = v.as_object().ok_or("a tree is an object")?;
        if m.len() != 2 || m.get("schema") != Some(&json!(TREE_SCHEMA)) {
            return Err("a tree is {schema: \"histor.tree.v1\", entries}".into());
        }
        let raw = m
            .get("entries")
            .and_then(Value::as_array)
            .ok_or("tree entries are an array")?;
        let mut entries = Vec::with_capacity(raw.len());
        for e in raw {
            let e = e.as_object().ok_or("a tree entry is an object")?;
            if e.len() != 5 {
                return Err("a tree entry has bytes, kind, mode, object and one path".into());
            }
            let path = match (e.get("path"), e.get("path_b64")) {
                (Some(Value::String(p)), None) => p.as_bytes().to_vec(),
                (None, Some(Value::String(b))) => {
                    base64_decode(b).ok_or("path_b64 is unpadded standard base64")?
                }
                _ => return Err("a tree entry has exactly one of path and path_b64".into()),
            };
            let bytes = e
                .get("bytes")
                .and_then(Value::as_str)
                .and_then(parse_decimal)
                .ok_or("bytes is a canonical decimal string")?;
            let object = match e.get("object") {
                Some(Value::Null) => None,
                Some(Value::String(s)) => {
                    Some(ObjectId::parse(s).ok_or("object is object:<64hex>")?)
                }
                _ => return Err("object is object:<64hex> or null".into()),
            };
            entries.push(Entry {
                path,
                kind: e
                    .get("kind")
                    .and_then(Value::as_str)
                    .ok_or("kind is a string")?
                    .into(),
                mode: e
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(Mode::parse)
                    .ok_or("unknown mode")?,
                object,
                bytes,
            });
        }
        let tree = Tree::new(entries.clone())?;
        if tree.entries != entries {
            return Err("tree entries are not sorted by raw path bytes".into());
        }
        Ok(tree)
    }
}

/// `path` for valid UTF-8, otherwise `path_b64`. §FS-objects.2
pub fn path_field(path: &[u8]) -> (&'static str, String) {
    match std::str::from_utf8(path) {
        Ok(s) => ("path", s.to_string()),
        Err(_) => ("path_b64", base64_encode(path)),
    }
}

/// One omission row `{path|path_b64, reason}`. §FS-objects.3
pub fn omission(path: &[u8], reason: &str) -> Value {
    let (key, value) = path_field(path);
    let mut m = Map::new();
    m.insert(key.into(), json!(value));
    m.insert("reason".into(), json!(reason));
    Value::Object(m)
}

/// No path appears both held and omitted. §FS-objects.3
pub fn check_omissions(tree: &Tree, omitted: &[Vec<u8>]) -> Result<(), String> {
    let held: BTreeSet<&[u8]> = tree.entries.iter().map(|e| e.path.as_slice()).collect();
    match omitted.iter().find(|p| held.contains(p.as_slice())) {
        Some(_) => Err("a path is both held and omitted".into()),
        None => Ok(()),
    }
}

/// A canonical decimal string: `"0"`, or digits with no sign or leading zero.
/// §FS-canonical-json.3
pub fn parse_decimal(s: &str) -> Option<u64> {
    let canonical = s == "0" || (!s.starts_with('0') && !s.is_empty());
    if !canonical || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Unpadded standard base64.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, &b)| acc | (b as u32) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// Decodes unpadded standard base64, refusing padding and non-canonical tails.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::new();
    for chunk in s.as_bytes().chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            let v = B64.iter().position(|&b| b == c)? as u32;
            n |= v << (18 - 6 * i);
        }
        let len = chunk.len() - 1;
        let decoded: Vec<u8> = (0..len).map(|i| (n >> (16 - 8 * i)) as u8).collect();
        out.extend_from_slice(&decoded);
    }
    (base64_encode(&out) == s).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &[u8], mode: Mode, object: Option<ObjectId>, bytes: u64) -> Entry {
        Entry {
            path: path.to_vec(),
            kind: match mode {
                Mode::Directory => "directory",
                Mode::Symlink => "symlink",
                _ => "file",
            }
            .into(),
            mode,
            object,
            bytes,
        }
    }

    fn oid(c: char) -> ObjectId {
        ObjectId::from_hex(&c.to_string().repeat(64)).unwrap()
    }

    #[test]
    fn entries_sort_by_raw_bytes_and_round_trip() {
        let t = Tree::new(vec![
            entry(b"b", Mode::File, Some(oid('b')), 3),
            entry(b"a\xff", Mode::Executable, Some(oid('a')), 1),
            entry(b"a", Mode::Directory, None, 0),
        ])
        .unwrap();
        let paths: Vec<&[u8]> = t.entries.iter().map(|e| e.path.as_slice()).collect();
        assert_eq!(paths, vec![&b"a"[..], &b"a\xff"[..], &b"b"[..]]);
        let v = t.to_value();
        assert_eq!(v["entries"][1]["path_b64"], "Yf8");
        assert_eq!(Tree::from_value(&v).unwrap(), t);
    }

    #[test]
    fn refused_paths_and_shapes() {
        for p in [
            &b""[..],
            b"/abs",
            b"a/../b",
            b"..",
            b".",
            b"a//b",
            b"a/",
            b"a\0b",
        ] {
            assert!(Tree::new(vec![entry(p, Mode::File, Some(oid('a')), 1)]).is_err());
        }
        let dup = vec![
            entry(b"x", Mode::File, Some(oid('a')), 1),
            entry(b"x", Mode::File, Some(oid('b')), 1),
        ];
        assert!(Tree::new(dup).is_err());
        assert!(Tree::new(vec![entry(b"d", Mode::Directory, Some(oid('a')), 0)]).is_err());
        assert!(Tree::new(vec![entry(b"f", Mode::File, None, 0)]).is_err());
    }

    /// §FS-objects.2 item 4: a kind agrees with its mode.
    #[test]
    fn a_kind_agrees_with_its_mode() {
        let with = |kind: &str, mode: Mode| {
            let object = (mode != Mode::Directory).then(|| oid('a'));
            let bytes = u64::from(object.is_some());
            let e = Entry {
                kind: kind.into(),
                ..entry(b"x", mode, object, bytes)
            };
            Tree::new(vec![e])
        };
        for kind in KINDS {
            for mode in [Mode::File, Mode::Executable, Mode::Symlink, Mode::Directory] {
                let agrees = match kind {
                    "directory" => mode == Mode::Directory,
                    "symlink" => mode == Mode::Symlink,
                    _ => matches!(mode, Mode::File | Mode::Executable),
                };
                assert_eq!(with(kind, mode).is_ok(), agrees, "{kind} {}", mode.as_str());
            }
        }
    }

    #[test]
    fn held_and_omitted_never_overlap() {
        let t = Tree::new(vec![entry(b"x", Mode::File, Some(oid('a')), 1)]).unwrap();
        assert!(check_omissions(&t, &[b"y".to_vec()]).is_ok());
        assert!(check_omissions(&t, &[b"x".to_vec()]).is_err());
        assert_eq!(
            omission(b"y", "secret"),
            json!({"path": "y", "reason": "secret"})
        );
    }

    #[test]
    fn base64_is_unpadded_and_canonical() {
        for raw in [&b""[..], b"f", b"fo", b"foo", b"foob", b"\xff\x00\x10"] {
            assert_eq!(base64_decode(&base64_encode(raw)).unwrap(), raw);
        }
        assert_eq!(base64_encode(b"fo"), "Zm8");
        assert!(base64_decode("Zm8=").is_none());
        assert!(
            base64_decode("Zm9").is_none(),
            "non-canonical tail bits refuse"
        );
    }

    #[test]
    fn decimals_are_canonical() {
        assert_eq!(parse_decimal("0"), Some(0));
        assert_eq!(parse_decimal("120"), Some(120));
        assert_eq!(parse_decimal("012"), None);
        assert_eq!(parse_decimal("-1"), None);
        assert_eq!(parse_decimal(""), None);
    }
}
