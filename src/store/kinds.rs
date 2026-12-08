//! The rules each record kind obeys that need no pin: where a policy is
//! named, and the link from each `erase-complete` to its intent. Verify
//! enforces them as `record_invalid`; a home's admission adds the pin.
//! §FS-verify.2 item 1 §FS-replica.6 §DF-replica-policy-kinds

use std::collections::HashMap;

use super::records::{ErasureHeader, Kind, Record};
use super::Finding;
use crate::model::ids::RecordId;

/// Whether a record's policy follows its kind: a `bind`, `capture` or `loss`
/// names one, a genesis, `declare`, `erase-intent` or `erase-complete` none.
/// `observe` has no writer yet, so no rule. §FS-verify.2 item 1
pub fn policy_rule(r: &Record) -> Result<(), &'static str> {
    match (r.kind, &r.policy) {
        (Kind::Bind | Kind::Capture | Kind::Loss, None) => {
            Err("a bind, capture or loss names a policy")
        }
        (Kind::Genesis | Kind::Declare | Kind::EraseIntent | Kind::EraseComplete, Some(_)) => {
            Err("a genesis, declare, erase-intent or erase-complete names no policy")
        }
        _ => Ok(()),
    }
}

/// The kind rules over a chain given newest first: each record's policy
/// rule, and each `erase-complete` naming an earlier `erase-intent` that no
/// earlier `erase-complete` names, with identical `targets`, `reason_code`
/// and `authority_ref`. A chain that does not reach its genesis cannot show
/// an intent absent, so only a present one is judged there.
/// §FS-verify.2 item 1
pub fn check(chain: &[(RecordId, Record)]) -> Vec<Finding> {
    let whole = chain.last().is_some_and(|(_, r)| r.kind == Kind::Genesis);
    let mut intents: HashMap<&RecordId, (&ErasureHeader, bool)> = HashMap::new();
    let mut out = Vec::new();
    let mut invalid = |id: &RecordId, detail: &str| {
        out.push(Finding::new("record_invalid", Some(id), None, detail));
    };
    for (id, r) in chain.iter().rev() {
        if let Err(d) = policy_rule(r) {
            invalid(id, d);
        }
        let Some(h) = &r.erasure else {
            continue;
        };
        match (r.kind, &h.intent) {
            (Kind::EraseIntent, _) => {
                intents.insert(id, (h, false));
            }
            (Kind::EraseComplete, Some(i)) => match intents.get_mut(i) {
                None if whole => invalid(id, "its intent is no earlier erase-intent of the chain"),
                None => {}
                Some((_, true)) => invalid(id, "an earlier erase-complete completes its intent"),
                Some((intent, done)) => {
                    *done = true;
                    let same = (&intent.targets, &intent.reason_code, &intent.authority_ref)
                        == (&h.targets, &h.reason_code, &h.authority_ref);
                    if !same {
                        invalid(
                            id,
                            "its targets, reason_code or authority_ref differ from its intent's",
                        );
                    }
                }
            },
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ids::{ObjectId, ScopeId};

    fn oid(c: char) -> ObjectId {
        ObjectId::from_hex(&c.to_string().repeat(64)).unwrap()
    }

    fn rid(n: u64) -> RecordId {
        RecordId::from_hex(&format!("{n:064x}")).unwrap()
    }

    /// A chain of `kinds`, oldest first after its genesis, returned newest
    /// first; erasure records name `targets` and complete the newest intent.
    fn chain(kinds: &[(Kind, Option<char>)]) -> Vec<(RecordId, Record)> {
        let genesis = Record::genesis(ScopeId::from_hex(&"5".repeat(32)).unwrap());
        let mut out = vec![(rid(0), genesis.clone())];
        let mut intent = None;
        for (n, (kind, policy)) in kinds.iter().enumerate() {
            let id = rid(n as u64 + 1);
            let header = |intent: Option<RecordId>| ErasureHeader {
                targets: vec![oid('a')],
                reason_code: "owner_request".into(),
                authority_ref: None,
                intent,
            };
            let erasure = match kind {
                Kind::EraseIntent => {
                    intent = Some(id.clone());
                    Some(header(None))
                }
                Kind::EraseComplete => Some(header(intent.clone())),
                _ => None,
            };
            let policy = policy.map(oid);
            let r = Record {
                seq: n as u64 + 1,
                parent: Some(out.last().unwrap().0.clone()),
                kind: *kind,
                objects: policy.iter().cloned().collect(),
                policy,
                erasure,
                ..genesis.clone()
            };
            out.push((id, r));
        }
        out.reverse();
        out
    }

    fn invalid(chain: &[(RecordId, Record)]) -> Vec<RecordId> {
        check(chain)
            .into_iter()
            .map(|f| {
                assert_eq!(f.code, "record_invalid");
                f.record.unwrap()
            })
            .collect()
    }

    #[test]
    fn a_policy_follows_the_kind() {
        let ok = chain(&[
            (Kind::Bind, Some('c')),
            (Kind::Capture, Some('c')),
            (Kind::Loss, Some('c')),
            (Kind::Declare, None),
            (Kind::Observe, None),
            (Kind::Observe, Some('c')),
        ]);
        assert!(invalid(&ok).is_empty());
        let bad = chain(&[(Kind::Capture, None), (Kind::Declare, Some('c'))]);
        assert_eq!(invalid(&bad), vec![rid(1), rid(2)]);
        for k in [Kind::Bind, Kind::Loss] {
            assert_eq!(invalid(&chain(&[(k, None)])), vec![rid(1)]);
        }
        for k in [Kind::EraseIntent, Kind::EraseComplete] {
            let c = chain(&[(Kind::EraseIntent, None), (k, Some('c'))]);
            assert_eq!(invalid(&c), vec![rid(2)], "{k:?}");
        }
    }

    #[test]
    fn an_erase_complete_names_its_one_earlier_intent_unchanged() {
        let ok = chain(&[(Kind::EraseIntent, None), (Kind::EraseComplete, None)]);
        assert!(invalid(&ok).is_empty());
        let twice = chain(&[
            (Kind::EraseIntent, None),
            (Kind::EraseComplete, None),
            (Kind::EraseComplete, None),
        ]);
        assert_eq!(invalid(&twice), vec![rid(3)], "a second completion");

        let mut changed = ok.clone();
        changed[0].1.erasure.as_mut().unwrap().targets = vec![oid('b')];
        assert_eq!(invalid(&changed), vec![rid(2)], "other targets");
        let mut changed = ok.clone();
        changed[0].1.erasure.as_mut().unwrap().reason_code = "secret_exposure".into();
        assert_eq!(invalid(&changed), vec![rid(2)], "another reason_code");
        let mut changed = ok.clone();
        changed[0].1.erasure.as_mut().unwrap().authority_ref = Some("x".into());
        assert_eq!(invalid(&changed), vec![rid(2)], "another authority_ref");

        let mut stray = ok.clone();
        stray[0].1.erasure.as_mut().unwrap().intent = Some(rid(9));
        assert_eq!(invalid(&stray), vec![rid(2)], "no such intent");
        let mut later = chain(&[(Kind::Capture, Some('c')), (Kind::EraseComplete, None)]);
        later[0].1.erasure.as_mut().unwrap().intent = Some(rid(1));
        assert_eq!(invalid(&later), vec![rid(2)], "not an erase-intent");
        // Without its genesis the chain cannot show an intent absent.
        stray.pop();
        assert!(invalid(&stray).is_empty());
    }
}
