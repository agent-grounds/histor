//! A git bundle's header, read without git: its object format, the
//! prerequisite commits a thin bundle needs, and the refs it carries.
//! §FS-trace.9 item 5 §FS-restore.5

/// The parsed header of a v2 or v3 bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub format: &'static str,
    pub prerequisites: Vec<String>,
    pub refs: Vec<(String, String)>,
}

impl Header {
    /// Each prerequisite as a typed git id, `git:<format>:<oid>`.
    pub fn dependencies(&self) -> Vec<String> {
        self.prerequisites
            .iter()
            .map(|p| format!("git:{}:{p}", self.format))
            .collect()
    }
}

/// Reads the header, or `None` when the bytes are not a git bundle.
pub fn parse(bytes: &[u8]) -> Option<Header> {
    let end = bytes.windows(2).position(|w| w == b"\n\n")?;
    let text = std::str::from_utf8(&bytes[..end]).ok()?;
    let mut lines = text.lines();
    let v3 = match lines.next()? {
        "# v2 git bundle" => false,
        "# v3 git bundle" => true,
        _ => return None,
    };
    let mut h = Header {
        format: "sha1",
        prerequisites: Vec::new(),
        refs: Vec::new(),
    };
    let oid = |s: &str| matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit());
    for line in lines {
        if let Some(cap) = line.strip_prefix('@') {
            if !v3 {
                return None;
            }
            if cap == "object-format=sha256" {
                h.format = "sha256";
            }
        } else if let Some(rest) = line.strip_prefix('-') {
            let o = rest.split(' ').next()?;
            if !oid(o) {
                return None;
            }
            h.prerequisites.push(o.to_string());
        } else {
            let (o, name) = line.split_once(' ')?;
            if !oid(o) {
                return None;
            }
            h.refs.push((o.to_string(), name.to_string()));
        }
    }
    h.prerequisites.sort();
    h.prerequisites.dedup();
    Some(h)
}

/// The most bytes [`read`] takes before it gives a header up: far more than
/// the refs and prerequisites of any bundle histor writes, and the bound on
/// what an object that never ends its header can make a reader hold.
pub const MAX_HEADER: u64 = 4 << 20;

/// [`parse`] from a stream: reads the header line by line up to the blank
/// line that ends it, never the pack after it, and never more than
/// [`MAX_HEADER`] bytes, so a bundle of any size, or an object that only
/// opens like one, is read in bounded memory. §FS-append.1 step 4
pub fn read(r: impl std::io::Read) -> Option<Header> {
    use std::io::{BufRead, Read};
    let mut r = std::io::BufReader::new(r.take(MAX_HEADER));
    let mut head = Vec::new();
    // The signature line, at most 16 bytes, before trusting any newline.
    (&mut r).take(16).read_until(b'\n', &mut head).ok()?;
    if head != b"# v2 git bundle\n" && head != b"# v3 git bundle\n" {
        return None;
    }
    loop {
        let start = head.len();
        if r.read_until(b'\n', &mut head).ok()? == 0 {
            return None;
        }
        if head[start..] == *b"\n" {
            return parse(&head);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_prerequisites_and_refs() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let bytes = format!("# v2 git bundle\n-{b} base\n{a} refs/heads/x\n\nPACK");
        let h = parse(bytes.as_bytes()).unwrap();
        assert_eq!(h.dependencies(), vec![format!("git:sha1:{b}")]);
        assert_eq!(h.refs, vec![(a, "refs/heads/x".to_string())]);
        let v3 = format!(
            "# v3 git bundle\n@object-format=sha256\n{} HEAD\n\n",
            "c".repeat(64)
        );
        assert_eq!(parse(v3.as_bytes()).unwrap().format, "sha256");
        assert!(parse(b"not a bundle\n\n").is_none());
    }

    /// The streamed header is the parsed one; the pack is never read.
    #[test]
    fn read_stops_at_the_blank_line() {
        let a = "a".repeat(40);
        let bytes = format!("# v2 git bundle\n{a} HEAD\n\nPACK\n\x00\n");
        assert_eq!(read(bytes.as_bytes()), parse(bytes.as_bytes()));
        assert!(read(bytes.as_bytes()).is_some());
        assert!(read(&b"not a bundle\n\n"[..]).is_none());
        assert!(read(&b"# v2 git bundle\nno end"[..]).is_none());
    }

    /// A header that has not ended within the bound is given up, whether
    /// its lines never end or only never stop.
    #[test]
    fn read_gives_up_past_the_bound() {
        let cap = MAX_HEADER as usize;
        let endless = |line: &[u8]| {
            let mut b = b"# v2 git bundle\n".to_vec();
            while b.len() <= cap {
                b.extend_from_slice(line);
            }
            b.extend_from_slice(b"\n\nPACK");
            b
        };
        assert!(read(&endless(b"x")[..]).is_none());
        let line = format!("{} refs/heads/x\n", "a".repeat(40));
        assert!(read(&endless(line.as_bytes())[..]).is_none());
        let fits = format!("# v2 git bundle\n{line}\nPACK");
        assert!(read(fits.as_bytes()).is_some());
    }
}
