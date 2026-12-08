//! The safe opener, for a file histor reads but did not write, or that
//! someone else may have replaced: it opens the path `O_NOFOLLOW|O_NONBLOCK`,
//! judges the one descriptor it got by `fstat`, and reads it capped. So a
//! FIFO cannot hang the reader, a final symlink cannot redirect it, and a
//! file is refused before any byte of it is read.
//!
//! This gives neither path containment nor provenance. A symlinked parent
//! directory passes, and a file someone else wrote passes as long as it is
//! regular and owned as asked: what is read must still hash to the id a
//! record names. §FS-replica.9 item 2 §FS-replica.3 item 6
//! §DA-replica-transport

use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

/// Why the opener refused a file: the typed `case` of
/// `origin_file_refused`. §FS-replica.9 item 2
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// A FIFO, opened at once and never read.
    Fifo,
    /// A symlink in the final component: the open gave `ELOOP`.
    Symlink,
    /// A regular file with more than one link where one was asked.
    Hardlink,
    /// A regular file another uid owns than the one asked.
    Owner,
    /// Anything else that is not a regular file: a directory, a socket, a
    /// device.
    Type,
}

impl Case {
    pub fn as_str(self) -> &'static str {
        match self {
            Case::Fifo => "fifo",
            Case::Symlink => "symlink",
            Case::Hardlink => "hardlink",
            Case::Owner => "owner",
            Case::Type => "type",
        }
    }
}

/// What the opened file must be beyond a regular file.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rule {
    /// The uid that must own it, when one is asked.
    pub owner: Option<u32>,
    /// Whether it must have exactly one link. §FS-replica.9 item 2
    pub one_link: bool,
}

/// A refused open: one of the cases, or the open itself failed, such as a
/// missing file.
#[derive(Debug)]
pub enum Refusal {
    Case(Case),
    Io(io::Error),
}

/// Opens `path` `O_RDONLY|O_NOFOLLOW|O_NONBLOCK` and requires, by `fstat` on
/// that descriptor, a regular file that follows `rule`; nothing is read.
/// §FS-replica.9 item 2
pub fn open(path: &Path, rule: Rule) -> Result<(File, Metadata), Refusal> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| match e.raw_os_error() {
            Some(libc::ELOOP) => Refusal::Case(Case::Symlink),
            // A socket cannot be opened at all.
            Some(libc::ENXIO) => Refusal::Case(Case::Type),
            _ => Refusal::Io(e),
        })?;
    let meta = file.metadata().map_err(Refusal::Io)?;
    let kind = meta.mode() & libc::S_IFMT;
    if kind == libc::S_IFIFO {
        return Err(Refusal::Case(Case::Fifo));
    }
    if kind != libc::S_IFREG {
        return Err(Refusal::Case(Case::Type));
    }
    if rule.owner.is_some_and(|uid| meta.uid() != uid) {
        return Err(Refusal::Case(Case::Owner));
    }
    if rule.one_link && meta.nlink() != 1 {
        return Err(Refusal::Case(Case::Hardlink));
    }
    Ok((file, meta))
}

/// Reads all of `src`, at most `cap` bytes: it reads one byte past the cap,
/// and a file longer than that is `FileTooLarge`, its bytes dropped.
pub fn read_capped(src: impl Read, cap: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    src.take(cap.saturating_add(1)).read_to_end(&mut out)?;
    if out.len() as u64 > cap {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("longer than {cap} bytes"),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;
    use crate::store::testing::TempDir;

    fn case(r: Result<(File, Metadata), Refusal>) -> Case {
        match r {
            Err(Refusal::Case(c)) => c,
            other => panic!("not refused by case: {other:?}"),
        }
    }

    /// §FS-replica.9 item 2: a FIFO opens at once with no writer and is
    /// refused, judged under a deadline so a blocking open would fail the
    /// test rather than hang it.
    #[test]
    fn a_fifo_returns_at_once_and_is_refused() {
        let t = TempDir::new("safe-fifo");
        let fifo = t.0.join("fifo");
        assert!(Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success());
        let (tx, rx) = mpsc::channel();
        let p = fifo.clone();
        std::thread::spawn(move || tx.send(case(open(&p, Rule::default()))));
        let got = rx.recv_timeout(Duration::from_secs(5));
        assert_eq!(got, Ok(Case::Fifo), "the open blocked or was not refused");
        assert_eq!(Case::Fifo.as_str(), "fifo");
    }

    /// §FS-replica.9 item 2: a final symlink is `ELOOP`, a directory is no
    /// regular file, and a missing file is no refusal case.
    #[test]
    fn a_final_symlink_is_eloop_and_a_directory_no_file() {
        let t = TempDir::new("safe-link");
        let real = t.0.join("real");
        fs::write(&real, b"bytes").unwrap();
        let link = t.0.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let err = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&link)
            .unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::ELOOP));
        assert_eq!(case(open(&link, Rule::default())), Case::Symlink);
        assert_eq!(case(open(&t.0, Rule::default())), Case::Type);
        assert!(matches!(
            open(&t.0.join("absent"), Rule::default()),
            Err(Refusal::Io(e)) if e.kind() == io::ErrorKind::NotFound
        ));
        let (f, meta) = open(&real, Rule::default()).unwrap();
        assert_eq!(meta.len(), 5);
        assert_eq!(read_capped(f, 5).unwrap(), b"bytes");
    }

    /// §FS-replica.9 item 2: a file another uid owns, and
    /// one with a second link where one is asked, are refused by `fstat`
    /// before any byte is read.
    #[test]
    fn a_foreign_owner_and_a_second_link_are_refused() {
        let t = TempDir::new("safe-owner");
        let f = t.0.join("f");
        fs::write(&f, b"bytes").unwrap();
        let me = fs::metadata(&f).unwrap().uid();
        let foreign = Rule {
            owner: Some(me + 1),
            one_link: false,
        };
        assert_eq!(case(open(&f, foreign)), Case::Owner);
        let mine = Rule {
            owner: Some(me),
            one_link: true,
        };
        assert!(open(&f, mine).is_ok());
        fs::hard_link(&f, t.0.join("g")).unwrap();
        assert_eq!(case(open(&f, mine)), Case::Hardlink);
        assert!(open(
            &f,
            Rule {
                one_link: false,
                ..mine
            }
        )
        .is_ok());
    }

    /// Every read is capped: one byte past the cap refuses the file.
    #[test]
    fn a_read_past_its_cap_is_refused() {
        assert_eq!(read_capped(&b"1234"[..], 4).unwrap(), b"1234");
        let e = read_capped(&b"12345"[..], 4).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::FileTooLarge);
    }
}
