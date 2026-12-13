//! The name of an observation's directory in a recovery tree: its target's
//! encoded top-level directory while that fits a file name, else the start of
//! it and a hash of the target. A function of the target alone, so a disposal
//! restores under the same name every time. §FS-restore.2 item 7
//! §DF-restore-long-names

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use crate::model::ids::hex;
use crate::sources::capture::top;
use crate::trace::top_level;

/// The longest file name in bytes, `NAME_MAX` on Linux and macOS: a constant,
/// never the destination's, so no name depends on where it is written.
/// §FS-restore.2 item 7.1
pub const NAME_MAX: usize = 255;

/// Between a fallback name's kept start and its hash. No encoded name holds
/// it, since every `%` there begins `%25` or `%2F`. §FS-restore.2 item 7.2
const SEP: &str = "%~";

/// The bytes of the target's SHA-256 a fallback name ends with, as hex: 128
/// bits. §FS-restore.2 item 7.2
const HASH_BYTES: usize = 16;

/// The directory an observation of `target` is laid out under: its encoded
/// top-level directory (§FS-keep.4) when that is at most [`NAME_MAX`] bytes,
/// else the first 221 bytes of it, cut back to a whole character outside any
/// escape, then `%~` and 32 hex digits of the SHA-256 of `target`.
/// §FS-restore.2 item 7
pub fn dir(target: &str) -> String {
    let name = top(target);
    if name.len() <= NAME_MAX {
        return name;
    }
    let mut cut = NAME_MAX - SEP.len() - 2 * HASH_BYTES;
    while !name.is_char_boundary(cut) {
        cut -= 1;
    }
    // Every `%` of an encoded name begins a three-byte escape.
    let b = name.as_bytes();
    if b[cut - 1] == b'%' {
        cut -= 1;
    } else if b[cut - 2] == b'%' {
        cut -= 2;
    }
    let digest = Sha256::digest(target.as_bytes());
    format!("{}{SEP}{}", &name[..cut], hex(&digest[..HASH_BYTES]))
}

/// A tree path laid out under the observation directory `prefix`: its
/// top-level directory named by [`dir`], the rest as recorded. A first
/// component that names no target stays as it is. §FS-restore.2 item 7.3
pub fn observed(prefix: &str, path: &[u8]) -> PathBuf {
    let first = path.split(|b| *b == b'/').next().unwrap_or_default();
    let mut laid = path.to_vec();
    if let Some(d) = top_level(path).map(|t| dir(&t)) {
        laid.splice(..first.len(), d.into_bytes());
    }
    PathBuf::from(prefix).join(OsStr::from_bytes(&laid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::capture::untop;

    /// A `workspace:` target whose encoded name is `len` bytes long: each `/`
    /// of the path is 5 bytes there, `workspace:` 10 and an `a` one.
    fn sized(len: usize, tail: &str) -> String {
        let fill = len - 10 - 5 - tail.len();
        format!("workspace:%2F{}{tail}", "a".repeat(fill))
    }

    #[test]
    /// §FS-restore.2 item 7: a name of up to 255 bytes is the encoded name.
    fn a_name_that_fits_is_the_encoded_name() {
        for len in [20, 254, 255] {
            let t = sized(len, "");
            assert_eq!(top(&t).len(), len);
            assert_eq!(dir(&t), top(&t));
        }
        assert_eq!(dir("rhei:local/abc"), "rhei:local%2Fabc");
    }

    #[test]
    /// §FS-restore.2 item 7: past 255 bytes, the start of the encoded name, `%~`
    /// and the first 32 hex digits of the target's SHA-256, decoding as no
    /// target.
    fn a_long_name_is_its_start_and_a_hash() {
        let t = sized(256, "");
        let d = dir(&t);
        let digest = hex(&Sha256::digest(t.as_bytes()));
        assert_eq!(d, format!("{}%~{}", &top(&t)[..221], &digest[..32]));
        assert_eq!(d.len(), 255);
        assert_eq!(untop(&d), None);
    }

    #[test]
    /// §FS-restore.2 item 7: the cut never splits an escape or a character.
    fn the_cut_keeps_whole_escapes_and_characters() {
        // `%252F` at byte `at`: an escape `%25` there, then the text `2F`.
        for at in 217..=221 {
            let tail = "%2F".to_string() + &"b".repeat(60);
            let t = format!("workspace:{}{tail}", "a".repeat(at - 10));
            let d = dir(&t);
            let kept = d.split("%~").next().unwrap();
            assert!(kept.len() <= 221, "{at}");
            assert!(top(&t).starts_with(kept), "{at}");
            assert!(
                !kept.ends_with('%') && !kept.ends_with("%2"),
                "{at}: {kept}"
            );
            // A cut inside `%25` falls back to its start; after it, or
            // inside the text `2F`, it stays at 221.
            let want = if (219..=220).contains(&at) { at } else { 221 };
            assert_eq!(kept.len(), want, "{at}: {kept}");
        }
        // A four-byte character across the cut is dropped whole.
        let t = format!("workspace:{}\u{1F600}{}", "a".repeat(209), "b".repeat(60));
        let d = dir(&t);
        assert_eq!(d.split("%~").next().unwrap(), &top(&t)[..219]);
        assert!(d.len() <= 255);
    }

    #[test]
    /// §FS-restore.2 item 7.1 and 7.2: the name is the target's alone, and
    /// two long targets with the same start differ by their hash.
    fn a_long_name_is_deterministic_and_unique() {
        let (a, b) = (sized(300, "%2Fone"), sized(300, "%2Ftwo"));
        assert_eq!(dir(&a), dir(&a));
        assert_ne!(dir(&a), dir(&b));
        assert_eq!(dir(&a)[..221], dir(&b)[..221]);
    }

    #[test]
    /// §FS-restore.2 item 7.3: a tree path keeps everything but its top-level
    /// directory, which a short name keeps too.
    fn a_tree_path_is_laid_out_under_its_name() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(
            observed("o", b"rhei:local%2Fabc/x/y"),
            p("o/rhei:local%2Fabc/x/y")
        );
        let t = sized(300, "");
        let path = format!("{}/x/y", top(&t));
        assert_eq!(
            observed("o", path.as_bytes()),
            p(&format!("o/{}/x/y", dir(&t)))
        );
        assert_eq!(observed("o", b"a%3Ab/x"), p("o/a%3Ab/x"));
    }
}
