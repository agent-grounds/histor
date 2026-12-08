//! The file guard for what the site writes and home only reads, the
//! enrollment, the control directory's files and the session lock, and the
//! process's ids, capabilities and umask, read from `/proc/self/status` with
//! no `libc` call. §FS-replica.2 items 2 and 5 §FS-replica.3 item 6
//! §FS-replica.13 item 1 §AR-replica.2 item 2

use std::fs::{File, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::store::safe::{self, Rule};

/// The process as `/proc/self/status` describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Process {
    /// The real and effective uids, from the `Uid:` line.
    pub uids: Option<(u32, u32)>,
    /// The effective capabilities, from the `CapEff:` line, hex.
    pub caps: Option<u64>,
    /// The `Umask:` line, octal.
    pub umask: Option<u32>,
}

impl Process {
    /// Reads `/proc/self/status`; what it cannot read stays unknown, which
    /// every check refuses.
    pub fn current() -> Process {
        std::fs::read_to_string("/proc/self/status")
            .map(|s| Process::parse(&s))
            .unwrap_or_default()
    }

    /// Parses the `Uid:`, `CapEff:` and `Umask:` lines.
    pub fn parse(status: &str) -> Process {
        let line = |name: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
                .map(str::split_whitespace)
        };
        let uids = line("Uid").and_then(|mut w| {
            let mut id = || w.next()?.parse::<u32>().ok();
            Some((id()?, id()?))
        });
        let caps = line("CapEff").and_then(|mut w| u64::from_str_radix(w.next()?, 16).ok());
        let umask = line("Umask").and_then(|mut w| u32::from_str_radix(w.next()?, 8).ok());
        Process { uids, caps, umask }
    }

    /// The uid the connection belongs to: the real one, when it equals the
    /// effective one. §FS-replica.2 item 5
    pub fn uid(&self) -> Option<u32> {
        self.uids.filter(|(r, e)| r == e).map(|(r, _)| r)
    }

    /// Whether the umask keeps the replica's modes, 0750 and 0640, which no
    /// `chmod` sets: it masks no bit of 0750, the group's read or search for
    /// readers nor the owner's for the receiving uid (`umask & 0o750`). An
    /// unknown umask does not. §FS-replica.1 item 2 §FS-replica.3 item 5
    pub fn umask_keeps_modes(&self) -> bool {
        self.umask.is_some_and(|m| m & 0o750 == 0)
    }

    /// Whether the process can write a file whatever its mode: it is root,
    /// or holds any effective capability. Unknown is so. §FS-replica.2 item 2
    pub fn privileged(&self) -> bool {
        self.uids.is_none_or(|(_, e)| e == 0) || self.caps.is_none_or(|c| c != 0)
    }

    fn owns(&self, uid: u32) -> bool {
        self.uids.is_none_or(|(r, e)| r == uid || e == uid)
    }
}

/// Which file the guard opens, and so by which rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// The enrollment: refused when the running uid owns it or may be able
    /// to write it. §FS-replica.2 item 2
    Enrollment,
    /// A control file: one link, not the running uid's, and writable by its
    /// owner alone. §FS-replica.3 item 6
    Control,
    /// The session lock: one link, root's, and writable by root alone.
    /// §FS-replica.13 item 1
    Lock,
}

/// Why the guard refused a file: a fixed reason, never its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused(pub &'static str);

/// A file the running uid owns passes only in a `failpoints` test build,
/// and only with mode 0444, for the isolated proof. §FS-replica.2 item 2
fn own_file_allowed(mode: u32) -> bool {
    cfg!(feature = "failpoints") && mode & 0o7777 == 0o444
}

/// Judges an opened file's `fstat` under the rule of `of`.
fn judge(meta: &Metadata, of: Of, p: &Process) -> Result<(), Refused> {
    let mode = meta.mode();
    if p.owns(meta.uid()) {
        return match own_file_allowed(mode) {
            true => Ok(()),
            false => Err(Refused("the running uid owns it")),
        };
    }
    // A POSIX ACL's write grant sets the mask the group bits show.
    if mode & 0o022 != 0 {
        return Err(Refused("another uid than its owner can write it"));
    }
    match of {
        Of::Enrollment if p.privileged() => Err(Refused("the process can write any file")),
        Of::Lock if meta.uid() != 0 => Err(Refused("root does not own it")),
        _ => Ok(()),
    }
}

/// Opens `path` `O_NOFOLLOW|O_NONBLOCK` and judges it by `fstat` under the
/// rule of `of`; nothing is read. §FS-replica.2 item 2 §FS-replica.3 item 6
/// §FS-replica.13 item 1
pub fn open(path: &Path, of: Of, p: &Process) -> Result<File, Refused> {
    let rule = Rule {
        owner: None,
        one_link: of != Of::Enrollment,
    };
    let (file, meta) = safe::open(path, rule).map_err(|r| match r {
        safe::Refusal::Case(safe::Case::Hardlink) => Refused("it has more than one link"),
        safe::Refusal::Case(_) => Refused("it is not a regular file"),
        safe::Refusal::Io(_) => Refused("it cannot be opened"),
    })?;
    judge(&meta, of, p)?;
    Ok(file)
}

/// Opens `path` through [`open`] and reads it, at most `cap` bytes.
pub fn read(path: &Path, cap: u64, of: Of, p: &Process) -> Result<Vec<u8>, Refused> {
    let file = open(path, of, p)?;
    safe::read_capped(file, cap).map_err(|_| Refused("it is over its cap or cannot be read"))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::store::testing::TempDir;

    const STATUS: &str = "Name:\thistor\nUmask:\t0027\nUid:\t1000\t1000\t1000\t1000\n\
                          Gid:\t100\t101\t100\t100\nGroups:\t10 1000 \n\
                          CapEff:\t0000000000000000\n";

    /// §FS-replica.2 items 2 and 5 §FS-replica.1 item 2: the lines and
    /// nothing else.
    #[test]
    fn status_lines_give_the_uid_capabilities_and_umask() {
        let p = Process::parse(STATUS);
        assert_eq!(
            (p.uid(), p.caps, p.umask),
            (Some(1000), Some(0), Some(0o027))
        );
        assert!(p.umask_keeps_modes() && !p.privileged());
        let setuid = Process::parse(&STATUS.replace("Uid:\t1000\t1000", "Uid:\t1000\t0"));
        assert_eq!(
            (setuid.uid(), setuid.privileged()),
            (None, true),
            "a real uid other than the effective one, which is root"
        );
        let capable = Process::parse(&STATUS.replace("0000000000000000", "0000000000000002"));
        assert!(capable.privileged(), "CAP_DAC_OVERRIDE");
        for (mask, ok) in [
            ("0077", false),
            ("0022", true),
            ("0027", true),
            ("0007", true),
            ("0057", false),
            ("0100", false),
            ("0200", false),
            ("0400", false),
        ] {
            let p = Process::parse(&STATUS.replace("0027", mask));
            assert_eq!(p.umask_keeps_modes(), ok, "umask {mask}");
        }
        let blank = Process::parse("");
        assert_eq!(
            (blank.uid(), blank.umask_keeps_modes(), blank.privileged()),
            (None, false, true)
        );
        assert!(Process::current().uid().is_some() && Process::current().caps.is_some());
    }

    fn file(t: &TempDir, name: &str, mode: u32) -> std::path::PathBuf {
        let p = t.0.join(name);
        fs::write(&p, b"bytes").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
        p
    }

    /// §FS-replica.2 item 2 §FS-replica.3 item 6 §FS-replica.13 item 1: a
    /// file the running uid owns is refused, but a `failpoints` build takes
    /// one of mode 0444.
    #[test]
    fn a_self_owned_file_passes_only_a_failpoints_build_at_0444() {
        let t = TempDir::new("guard-own");
        let me = Process::current();
        for of in [Of::Enrollment, Of::Control, Of::Lock] {
            let ro = file(&t, "ro", 0o444);
            let got = read(&ro, 64, of, &me);
            match cfg!(feature = "failpoints") {
                true => assert_eq!(got, Ok(b"bytes".to_vec())),
                false => assert_eq!(got, Err(Refused("the running uid owns it"))),
            }
            let rw = file(&t, "rw", 0o644);
            assert_eq!(
                read(&rw, 64, of, &me),
                Err(Refused("the running uid owns it"))
            );
            let _ = fs::remove_file(ro);
            let _ = fs::remove_file(rw);
        }
    }

    /// §FS-replica.2 item 2 §FS-replica.3 item 6 §FS-replica.13 item 1: a
    /// file another uid owns passes only while its owner alone may write it,
    /// whatever groups the process is in; an enrollment not even then for a
    /// privileged process, a lock only when root owns it, and a control file
    /// or a lock only with one link.
    #[test]
    fn a_foreign_file_passes_by_who_can_write_it() {
        let t = TempDir::new("guard-foreign");
        let p = file(&t, "f", 0o644);
        let mine = fs::metadata(&p).unwrap();
        let other = Process {
            uids: Some((mine.uid() + 1, mine.uid() + 1)),
            caps: Some(0),
            umask: Some(0o027),
        };
        assert_eq!(read(&p, 64, Of::Control, &other), Ok(b"bytes".to_vec()));
        assert_eq!(read(&p, 64, Of::Enrollment, &other), Ok(b"bytes".to_vec()));
        let rooted = match mine.uid() {
            0 => Ok(b"bytes".to_vec()),
            _ => Err(Refused("root does not own it")),
        };
        assert_eq!(read(&p, 64, Of::Lock, &other), rooted);
        assert_eq!(
            read(&p, 4, Of::Control, &other),
            Err(Refused("it is over its cap or cannot be read"))
        );
        // A group the process is not in, or an ACL mask: either may write.
        for mode in [0o664, 0o646, 0o624] {
            fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
            for of in [Of::Enrollment, Of::Control, Of::Lock] {
                assert_eq!(
                    read(&p, 64, of, &other),
                    Err(Refused("another uid than its owner can write it")),
                    "{of:?} {mode:o}"
                );
            }
        }
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        let root = Process {
            uids: Some((0, 0)),
            ..other.clone()
        };
        let capable = Process {
            caps: Some(1 << 1),
            ..other.clone()
        };
        let unknown = Process {
            caps: None,
            ..other.clone()
        };
        for who in [root, capable, unknown]
            .into_iter()
            .filter(|w| !w.owns(mine.uid()))
        {
            assert_eq!(
                read(&p, 64, Of::Enrollment, &who),
                Err(Refused("the process can write any file")),
                "{who:?}"
            );
            assert!(read(&p, 64, Of::Control, &who).is_ok(), "{who:?}");
        }
        fs::hard_link(&p, t.0.join("g")).unwrap();
        for of in [Of::Control, Of::Lock] {
            assert_eq!(
                read(&p, 64, of, &other),
                Err(Refused("it has more than one link"))
            );
        }
        assert!(read(&p, 64, Of::Enrollment, &other).is_ok());
        assert_eq!(
            read(&t.0, 64, Of::Enrollment, &other),
            Err(Refused("it is not a regular file"))
        );
    }

    /// §FS-replica.13 item 1 §FS-replica.2 item 2 §FS-replica.3 item 6: the
    /// file a site gives a release build, a root-owned regular file with one
    /// link that only root may write, passes for an unprivileged uid under
    /// every rule, and is refused to root, which owns it. A test runner need
    /// not be root: the system's own files are such files.
    #[test]
    fn a_root_owned_file_only_root_may_write_passes_for_another_uid() {
        let other = Process {
            uids: Some((65534, 65534)),
            caps: Some(0),
            umask: Some(0o027),
        };
        let root = Process {
            uids: Some((0, 0)),
            ..other.clone()
        };
        let candidates = [
            "/etc/passwd",
            "/etc/group",
            "/etc/hostname",
            "/usr/bin/true",
        ];
        let qualifying: Vec<_> = candidates
            .iter()
            .map(Path::new)
            .filter_map(|f| Some((f, fs::symlink_metadata(f).ok()?)))
            .filter(|(_, m)| m.is_file() && m.uid() == 0 && m.nlink() == 1 && m.mode() & 0o022 == 0)
            .collect();
        assert!(
            !qualifying.is_empty(),
            "none of {candidates:?} is such a file"
        );
        for (f, meta) in qualifying {
            let own = match own_file_allowed(meta.mode()) {
                true => Ok(()),
                false => Err(Refused("the running uid owns it")),
            };
            for of in [Of::Lock, Of::Control, Of::Enrollment] {
                assert!(open(f, of, &other).is_ok(), "{f:?} {of:?}");
                assert_eq!(open(f, of, &root).map(drop), own, "{f:?} {of:?}");
            }
        }
    }
}
