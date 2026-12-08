//! The file guard for what the site writes and home only reads, the
//! enrollment and the control directory's files, and the process's ids and
//! umask, read from `/proc/self/status` with no `libc` call.
//! §FS-replica.2 items 2 and 5 §FS-replica.3 item 6 §AR-replica.2 item 2

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::store::safe::{self, Rule};

/// The process as `/proc/self/status` describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Process {
    /// The real and effective uids, from the `Uid:` line.
    pub uids: Option<(u32, u32)>,
    /// The real and effective gids and the supplementary groups, from the
    /// `Gid:` and `Groups:` lines.
    pub groups: Vec<u32>,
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

    /// Parses the `Uid:`, `Gid:`, `Groups:` and `Umask:` lines.
    pub fn parse(status: &str) -> Process {
        let line = |name: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
                .map(str::split_whitespace)
        };
        let ids =
            |name: &str| -> Option<Vec<u32>> { line(name)?.map(|n| n.parse().ok()).collect() };
        let uids = ids("Uid").and_then(|u| Some((*u.first()?, *u.get(1)?)));
        let gid = ids("Gid")
            .map(|g| g.into_iter().take(2))
            .into_iter()
            .flatten();
        let mut groups: Vec<u32> = gid.chain(ids("Groups").unwrap_or_default()).collect();
        groups.sort_unstable();
        groups.dedup();
        let umask = line("Umask").and_then(|mut w| u32::from_str_radix(w.next()?, 8).ok());
        Process {
            uids,
            groups,
            umask,
        }
    }

    /// The uid the connection belongs to: the real one, when it equals the
    /// effective one. §FS-replica.2 item 5
    pub fn uid(&self) -> Option<u32> {
        self.uids.filter(|(r, e)| r == e).map(|(r, _)| r)
    }

    /// Whether the umask lets admitted files be group-readable: it must not
    /// mask group read or search (`umask & 0o050`). An unknown umask does
    /// not. §FS-replica.1 item 2
    pub fn umask_allows_group_read(&self) -> bool {
        self.umask.is_some_and(|m| m & 0o050 == 0)
    }

    fn owns(&self, uid: u32) -> bool {
        self.uids.is_none_or(|(r, e)| r == uid || e == uid)
    }
}

/// Which file the guard reads, and so by which rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// The enrollment: refused when the running uid owns it or can write
    /// it. §FS-replica.2 item 2
    Enrollment,
    /// A control file: one link, not the running uid's, and writable by its
    /// owner alone. §FS-replica.3 item 6
    Control,
}

/// Why the guard refused a file: a fixed reason, never its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused(pub &'static str);

/// A file the running uid owns passes only in a `failpoints` test build,
/// and only with mode 0444, for the isolated proof. §FS-replica.2 item 2
fn own_file_allowed(mode: u32) -> bool {
    cfg!(feature = "failpoints") && mode & 0o7777 == 0o444
}

/// Opens `path` `O_NOFOLLOW|O_NONBLOCK`, judges it by `fstat` under the rule
/// of `of`, and reads it, at most `cap` bytes. §FS-replica.2 item 2
/// §FS-replica.3 item 6
pub fn read(path: &Path, cap: u64, of: Of, p: &Process) -> Result<Vec<u8>, Refused> {
    let rule = Rule {
        owner: None,
        one_link: of == Of::Control,
    };
    let (file, meta) = safe::open(path, rule).map_err(|r| match r {
        safe::Refusal::Case(safe::Case::Hardlink) => Refused("it has more than one link"),
        safe::Refusal::Case(_) => Refused("it is not a regular file"),
        safe::Refusal::Io(_) => Refused("it cannot be opened"),
    })?;
    let mode = meta.mode();
    if p.owns(meta.uid()) {
        if !own_file_allowed(mode) {
            return Err(Refused("the running uid owns it"));
        }
    } else {
        let writable = match of {
            Of::Control => mode & 0o022 != 0,
            Of::Enrollment => {
                p.uids.is_some_and(|(_, e)| e == 0)
                    || mode & 0o002 != 0
                    || (mode & 0o020 != 0 && p.groups.contains(&meta.gid()))
            }
        };
        if writable {
            return Err(Refused(match of {
                Of::Control => "another uid than its owner can write it",
                Of::Enrollment => "the running uid can write it",
            }));
        }
    }
    safe::read_capped(file, cap).map_err(|_| Refused("it is over its cap or cannot be read"))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::store::testing::TempDir;

    const STATUS: &str = "Name:\thistor\nUmask:\t0027\nUid:\t1000\t1000\t1000\t1000\n\
                          Gid:\t100\t101\t100\t100\nGroups:\t10 1000 \n";

    /// §FS-replica.2 item 5 §FS-replica.1 item 2: the lines and nothing else.
    #[test]
    fn status_lines_give_the_uid_groups_and_umask() {
        let p = Process::parse(STATUS);
        assert_eq!(p.uid(), Some(1000));
        assert_eq!(p.groups, vec![10, 100, 101, 1000]);
        assert_eq!(p.umask, Some(0o027));
        assert!(p.umask_allows_group_read());
        let setuid = Process::parse(&STATUS.replace("Uid:\t1000\t1000", "Uid:\t1000\t0"));
        assert_eq!(
            setuid.uid(),
            None,
            "a real uid other than the effective one"
        );
        for (mask, ok) in [
            ("0077", false),
            ("0022", true),
            ("0027", true),
            ("0057", false),
        ] {
            let p = Process::parse(&STATUS.replace("0027", mask));
            assert_eq!(p.umask_allows_group_read(), ok, "umask {mask}");
        }
        let blank = Process::parse("");
        assert_eq!(
            (blank.uid(), blank.umask_allows_group_read()),
            (None, false)
        );
        assert!(Process::current().uid().is_some());
    }

    fn file(t: &TempDir, name: &str, mode: u32) -> std::path::PathBuf {
        let p = t.0.join(name);
        fs::write(&p, b"bytes").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
        p
    }

    /// §FS-replica.2 item 2 §FS-replica.3 item 6: a file the running uid
    /// owns is refused, but a `failpoints` build takes one of mode 0444.
    #[test]
    fn a_self_owned_file_passes_only_a_failpoints_build_at_0444() {
        let t = TempDir::new("guard-own");
        let me = Process::current();
        for of in [Of::Enrollment, Of::Control] {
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

    /// §FS-replica.2 item 2 §FS-replica.3 item 6: a file another uid owns
    /// passes unless the rule's writers include another than its owner;
    /// a control file must have one link.
    #[test]
    fn a_foreign_file_passes_by_who_can_write_it() {
        let t = TempDir::new("guard-foreign");
        let p = file(&t, "f", 0o644);
        let mine = fs::metadata(&p).unwrap();
        let other = Process {
            uids: Some((mine.uid() + 1, mine.uid() + 1)),
            groups: vec![mine.gid() + 1],
            umask: Some(0o027),
        };
        assert_eq!(read(&p, 64, Of::Control, &other), Ok(b"bytes".to_vec()));
        assert_eq!(read(&p, 64, Of::Enrollment, &other), Ok(b"bytes".to_vec()));
        assert_eq!(
            read(&p, 4, Of::Control, &other),
            Err(Refused("it is over its cap or cannot be read"))
        );
        fs::set_permissions(&p, fs::Permissions::from_mode(0o664)).unwrap();
        assert!(
            read(&p, 64, Of::Control, &other).is_err(),
            "group-writable control"
        );
        assert!(
            read(&p, 64, Of::Enrollment, &other).is_ok(),
            "a group it is not in"
        );
        let member = Process {
            groups: vec![mine.gid()],
            ..other.clone()
        };
        assert_eq!(
            read(&p, 64, Of::Enrollment, &member),
            Err(Refused("the running uid can write it"))
        );
        let root = Process {
            uids: Some((0, 0)),
            ..other.clone()
        };
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(
            read(&p, 64, Of::Enrollment, &root).is_err(),
            "root can write anything"
        );
        fs::hard_link(&p, t.0.join("g")).unwrap();
        assert_eq!(
            read(&p, 64, Of::Control, &other),
            Err(Refused("it has more than one link"))
        );
        assert!(read(&p, 64, Of::Enrollment, &other).is_ok());
        assert_eq!(
            read(&t.0, 64, Of::Enrollment, &other),
            Err(Refused("it is not a regular file"))
        );
    }
}
