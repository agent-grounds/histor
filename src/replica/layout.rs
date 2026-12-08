//! Every path the replica's home side uses, derived only from the
//! enrollment's roots, the full 32-hex scope id and the epoch's decimal
//! number, so two scope ids that share a prefix never share a path.
//! §FS-replica.3 items 1-3 and 6 §FS-replica.7 item 1

use std::path::{Path, PathBuf};

use crate::model::ids::{is_lower_hex, RecordId, ScopeId};
use crate::store::vault;

/// `<scope_id>.e<N>`, an epoch's name in the tree, in `incoming` and in the
/// control directory. §FS-replica.3 item 1
pub fn epoch_name(scope: &ScopeId, epoch: u64) -> String {
    format!("{}.e{epoch}", scope.hex())
}

/// The scope id and epoch an epoch's name gives, when it is one.
pub fn parse_epoch_name(name: &str) -> Option<(ScopeId, u64)> {
    let (id, n) = name.split_once(".e")?;
    let canonical = !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit());
    Some((
        ScopeId::from_hex(id)?,
        n.parse().ok().filter(|_| canonical)?,
    ))
}

/// An epoch's vault, `<tree>/<scope_id>.e<N>/`. §FS-replica.3 item 1
pub fn vault(tree: &Path, scope: &ScopeId, epoch: u64) -> PathBuf {
    vault::replica_root(tree, scope, epoch)
}

/// An epoch's ledger for a UTC month `YYYY-MM`, beside its vault.
/// §FS-replica.7 item 1
pub fn ledger(tree: &Path, scope: &ScopeId, epoch: u64, month: &str) -> PathBuf {
    tree.join(format!("{}.ledger.{month}.jsonl", epoch_name(scope, epoch)))
}

/// The tree's sessions ledger for a UTC month. §FS-replica.7 item 1
pub fn sessions_ledger(tree: &Path, month: &str) -> PathBuf {
    tree.join(format!("sessions.ledger.{month}.jsonl"))
}

/// An epoch's echoed acknowledgements, beside its vault. §FS-replica.10 item 5
pub fn acked(tree: &Path, scope: &ScopeId, epoch: u64) -> PathBuf {
    tree.join(format!("{}.acked", epoch_name(scope, epoch)))
}

/// An epoch's buffers, `<incoming>/<scope_id>.e<N>/`. §FS-replica.3 item 3
pub fn incoming(incoming: &Path, scope: &ScopeId, epoch: u64) -> PathBuf {
    incoming.join(epoch_name(scope, epoch))
}

/// Whether `name` is a session directory's: 32 lowercase hex digits.
/// §FS-replica.3 item 3
pub fn is_session_name(name: &str) -> bool {
    name.len() == 32 && is_lower_hex(name)
}

/// An epoch's control record, `<control>/epochs/<scope_id>.e<N>.json`.
/// §FS-replica.11 item 1
pub fn control_epoch(control: &Path, scope: &ScopeId, epoch: u64) -> PathBuf {
    control
        .join("epochs")
        .join(format!("{}.json", epoch_name(scope, epoch)))
}

/// The acknowledgements' directory, `<control>/acks/`. §FS-replica.10 item 4
pub fn control_acks(control: &Path) -> PathBuf {
    control.join("acks")
}

/// An acknowledgement, `<control>/acks/<scope_id>.e<N>.<intent hex>.json`.
/// §FS-replica.10 item 4
pub fn control_ack(control: &Path, scope: &ScopeId, epoch: u64, intent: &RecordId) -> PathBuf {
    let name = format!("{}.{}.json", epoch_name(scope, epoch), intent.hex());
    control_acks(control).join(name)
}

/// The scope id, epoch and intent an acknowledgement's name gives, when it
/// is one in exactly the form [`control_ack`] makes. §FS-replica.10 item 5
pub fn parse_ack_name(name: &str) -> Option<(ScopeId, u64, RecordId)> {
    let (epoch, intent) = name.strip_suffix(".json")?.rsplit_once('.')?;
    let (scope, n) = parse_epoch_name(epoch)?;
    Some((scope, n, RecordId::from_hex(intent)?))
}

/// The organization's resume record, `<control>/resume/<organization>.json`.
/// §FS-replica.13 item 6
pub fn control_resume(control: &Path, organization: &str) -> PathBuf {
    control.join("resume").join(format!("{organization}.json"))
}

/// An epoch's repair list, `<control>/repair/<scope_id>.e<N>`.
/// §FS-replica.8 item 1
pub fn control_repair(control: &Path, scope: &ScopeId, epoch: u64) -> PathBuf {
    control.join("repair").join(epoch_name(scope, epoch))
}

/// The suspension entries' directory, `<control>/suspend/`.
/// §FS-replica.13 item 5
pub fn control_suspend(control: &Path) -> PathBuf {
    control.join("suspend")
}

/// A signed statement's signature: its path plus `.sig`. §FS-replica.2 item 4
pub fn sig(statement: &Path) -> PathBuf {
    let mut s = statement.as_os_str().to_owned();
    s.push(".sig");
    PathBuf::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(h: &str) -> ScopeId {
        ScopeId::from_hex(h).unwrap()
    }

    /// §FS-replica.3 item 1: two ids sharing their first 8 hex digits, and
    /// two epochs of one id, get distinct paths everywhere.
    #[test]
    fn ids_sharing_an_eight_hex_prefix_get_distinct_paths() {
        let a = id("0123456789abcdef0123456789abcdef");
        let b = id("01234567ffffffffffffffffffffffff");
        let (t, i, c) = (Path::new("/t"), Path::new("/i"), Path::new("/c"));
        let r = RecordId::from_hex(&"9".repeat(64)).unwrap();
        let all = |s: &ScopeId, e: u64| {
            vec![
                vault(t, s, e),
                ledger(t, s, e, "2026-12"),
                acked(t, s, e),
                incoming(i, s, e),
                control_epoch(c, s, e),
                control_ack(c, s, e, &r),
                control_repair(c, s, e),
            ]
        };
        let (pa, pb, pa2) = (all(&a, 1), all(&b, 1), all(&a, 2));
        for k in 0..pa.len() {
            assert_ne!(pa[k], pb[k]);
            assert_ne!(pa[k], pa2[k]);
        }
        assert_eq!(pa[0], Path::new("/t/0123456789abcdef0123456789abcdef.e1"));
        assert_eq!(
            pa[1],
            Path::new("/t/0123456789abcdef0123456789abcdef.e1.ledger.2026-12.jsonl")
        );
        assert_eq!(
            pa[2],
            Path::new("/t/0123456789abcdef0123456789abcdef.e1.acked")
        );
        assert_eq!(pa[3], Path::new("/i/0123456789abcdef0123456789abcdef.e1"));
        assert_eq!(
            pa[4],
            Path::new("/c/epochs/0123456789abcdef0123456789abcdef.e1.json")
        );
        let ack = format!(
            "/c/acks/0123456789abcdef0123456789abcdef.e1.{}.json",
            "9".repeat(64)
        );
        assert_eq!(pa[5], Path::new(&ack));
        assert_eq!(
            pa[6],
            Path::new("/c/repair/0123456789abcdef0123456789abcdef.e1")
        );
        assert_eq!(
            sessions_ledger(t, "2026-12"),
            Path::new("/t/sessions.ledger.2026-12.jsonl")
        );
        assert_eq!(control_resume(c, "demo"), Path::new("/c/resume/demo.json"));
        assert_eq!(control_suspend(c), Path::new("/c/suspend"));
        assert_eq!(
            sig(&pa[4]),
            Path::new("/c/epochs/0123456789abcdef0123456789abcdef.e1.json.sig")
        );
    }

    /// §FS-replica.3 item 3: names are parsed back only in their exact form.
    #[test]
    fn an_epoch_and_a_session_name_parse_only_in_their_form() {
        let a = id("0123456789abcdef0123456789abcdef");
        assert_eq!(parse_epoch_name(&epoch_name(&a, 12)), Some((a.clone(), 12)));
        for bad in [
            "0123456789abcdef0123456789abcdef.e0",
            "0123456789abcdef0123456789abcdef.e01",
            "0123456789abcdef0123456789abcdef.e",
            "0123456789abcdef.e1",
            "x.e1",
        ] {
            assert_eq!(parse_epoch_name(bad), None, "{bad}");
        }
        let r = RecordId::from_hex(&"9".repeat(64)).unwrap();
        let ack = control_ack(Path::new("/c"), &a, 3, &r);
        let name = ack.file_name().unwrap().to_str().unwrap();
        assert_eq!(parse_ack_name(name), Some((a.clone(), 3, r.clone())));
        for bad in [
            format!("{name}.sig"),
            name.replace(".e3.", ".e03."),
            name.replace(".json", ".JSON"),
            format!("{}.e3.{}.json", a.hex(), "9".repeat(63)),
            format!("{}.{}.json", a.hex(), "9".repeat(64)),
        ] {
            assert_eq!(parse_ack_name(&bad), None, "{bad}");
        }
        assert!(is_session_name(&"a".repeat(32)));
        assert!(!is_session_name(&"A".repeat(32)));
        assert!(!is_session_name(&"a".repeat(31)));
    }
}
