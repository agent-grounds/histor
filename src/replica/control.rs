//! What the host's control directory says about admission beyond the
//! epoch's control record: the suspension entries, by name alone, and each
//! epoch's repair list, read through the file guard and capped. A repair
//! list that fails is passed over and the session goes on.
//! §FS-replica.13 item 5 §FS-replica.8 item 1 §FS-replica.3 item 6

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use super::guard::{self, Of, Process};
use super::layout;
use super::proto::{epoch, fields, list, object_id, parse, scope_id, MAX_IDS};
use crate::model::ids::{ObjectId, ScopeId};

/// The most suspension entries receive reads. §FS-replica.13 item 4
pub const MAX_SUSPENDED: usize = 256;

/// The entry name that suspends every scope. §FS-replica.13 item 5
pub const ORGANIZATION: &str = "organization";

/// The repair list's schema and cap. §FS-replica.8 item 1 §FS-replica.3 item 6
pub const REPAIR_SCHEMA: &str = "histor.replica.repair.v1";
pub const REPAIR_CAP: u64 = 1 << 20;

/// The session's suspensions, read once. §FS-replica.13 item 5
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suspension {
    /// Every scope of the entry.
    pub all: bool,
    pub scopes: BTreeSet<ScopeId>,
}

impl Suspension {
    /// Reads the names in `<control>/suspend/`. No directory suspends
    /// nothing; one that cannot be read, or holds more than 256 entries,
    /// suspends every scope; a name that is neither a full scope id nor
    /// `organization` is passed over. §FS-replica.13 item 5
    pub fn read(control: &Path) -> Suspension {
        let all = Suspension {
            all: true,
            scopes: BTreeSet::new(),
        };
        let entries = match fs::read_dir(layout::control_suspend(control)) {
            Ok(e) => e,
            Err(e) if e.kind() == ErrorKind::NotFound => return Suspension::default(),
            Err(_) => return all,
        };
        let mut s = Suspension::default();
        for (n, entry) in entries.enumerate() {
            let Ok(entry) = entry else {
                return all;
            };
            if n >= MAX_SUSPENDED {
                return all;
            }
            let name = entry.file_name();
            match name.to_str() {
                Some(ORGANIZATION) => s.all = true,
                Some(id) => s.scopes.extend(ScopeId::from_hex(id)),
                None => {}
            }
        }
        s
    }

    /// Whether `scope` is suspended. §FS-replica.13 item 5
    pub fn holds(&self, scope: &ScopeId) -> bool {
        self.all || self.scopes.contains(scope)
    }
}

/// The ids epoch `epoch` of `scope`'s repair list names: none when it is
/// missing or fails the guard, its cap or its form, `{schema, scope, epoch,
/// ids}` with at most 4096 strictly sorted object ids, bound to this scope
/// and epoch. §FS-replica.8 item 1 §FS-replica.3 item 6
pub fn repair_list(control: &Path, scope: &ScopeId, n: u64, p: &Process) -> BTreeSet<ObjectId> {
    let path = layout::control_repair(control, scope, n);
    let Ok(bytes) = guard::read(&path, REPAIR_CAP, Of::Control, p) else {
        return BTreeSet::new();
    };
    let decoded = parse(&bytes).and_then(|v| {
        let m = fields(&v, &["schema", "scope", "epoch", "ids"])?;
        let ids = list(&m["ids"], MAX_IDS, object_id)?;
        let bound = m["schema"].as_str() == Some(REPAIR_SCHEMA)
            && scope_id(&m["scope"])? == *scope
            && epoch(&m["epoch"])? == n
            && ids.windows(2).all(|w| w[0] < w[1]);
        Ok(bound.then_some(ids))
    });
    decoded.ok().flatten().into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use serde_json::json;

    use super::*;
    use crate::store::canonical;
    use crate::store::testing::TempDir;

    fn id(c: char) -> ScopeId {
        ScopeId::from_hex(&c.to_string().repeat(32)).unwrap()
    }

    /// §FS-replica.13 items 4-5: a named scope or `organization`, other
    /// names passed over, and more than 256 entries or an unreadable
    /// directory suspending every scope.
    #[test]
    fn suspension_is_read_by_name_and_fails_closed() {
        let t = TempDir::new("suspend");
        assert_eq!(Suspension::read(&t.0), Suspension::default());
        let dir = layout::control_suspend(&t.0);
        fs::create_dir(&dir).unwrap();
        for name in [id('a').hex(), "notes", &"A".repeat(32)] {
            fs::write(dir.join(name), b"").unwrap();
        }
        let s = Suspension::read(&t.0);
        assert!(s.holds(&id('a')) && !s.holds(&id('b')) && !s.all);
        fs::write(dir.join(ORGANIZATION), b"").unwrap();
        assert!(Suspension::read(&t.0).holds(&id('b')));
        fs::remove_file(dir.join(ORGANIZATION)).unwrap();
        for n in 0..MAX_SUSPENDED - 3 {
            fs::write(dir.join(format!("x{n}")), b"").unwrap();
        }
        assert!(!Suspension::read(&t.0).all, "256 entries are read");
        fs::write(dir.join("one-more"), b"").unwrap();
        assert!(
            Suspension::read(&t.0).all,
            "257 entries suspend every scope"
        );
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read_dir(&dir).is_err() {
            assert!(Suspension::read(&t.0).all, "an unreadable directory");
        }
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// §FS-replica.8 item 1: a list is bound to its scope and epoch and
    /// sorted; any other form, or a missing list, names nothing. Only a
    /// `failpoints` build reads a self-owned list.
    #[test]
    fn a_repair_list_names_ids_only_in_its_form() {
        let t = TempDir::new("repair-list");
        let p = Process::current();
        let (a, b) = (
            format!("object:{}", "1".repeat(64)),
            format!("object:{}", "2".repeat(64)),
        );
        let write = |v: serde_json::Value| {
            let path = layout::control_repair(&t.0, &id('a'), 1);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let _ = fs::remove_file(&path);
            fs::write(&path, canonical::to_bytes(&v).unwrap()).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        };
        assert!(repair_list(&t.0, &id('a'), 1, &p).is_empty());
        let good = json!({"schema": REPAIR_SCHEMA, "scope": id('a').hex(), "epoch": "1",
                          "ids": [a, b]});
        write(good.clone());
        let got = repair_list(&t.0, &id('a'), 1, &p);
        match cfg!(feature = "failpoints") {
            true => assert_eq!(got.len(), 2),
            false => assert!(got.is_empty(), "a self-owned list is refused"),
        }
        let mut bad = Vec::new();
        for (k, v) in [
            ("schema", json!("histor.replica.repair.v2")),
            ("scope", json!(id('b').hex())),
            ("epoch", json!("2")),
            ("ids", json!([b, a])),
        ] {
            let mut v2 = good.clone();
            v2[k] = v;
            bad.push(v2);
        }
        for v in bad {
            write(v);
            assert!(repair_list(&t.0, &id('a'), 1, &p).is_empty());
        }
    }
}
