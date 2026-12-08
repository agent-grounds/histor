//! Observations and the hold: a head observed once keeps its first sight,
//! the receipt prunes what it covers, the oldest pair merges past the cap
//! into the later head and the later time, the eligible head is the newest
//! past the hold and never one seen in the future, and the file decodes
//! strictly. §FS-replica.9 items 3-4 and 6

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::hold::{hours, Observation, Observations, MAX};
use super::proto::Head;
use crate::model::ids::RecordId;

fn id(n: u64) -> RecordId {
    RecordId::parse(&format!("record:{n:064x}")).unwrap()
}

fn at(h: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(h * 3600)
}

fn head(seq: u64) -> Head {
    Head { seq, head: id(seq) }
}

fn seen(seq: u64, h: u64) -> Observation {
    Observation {
        seq,
        head: id(seq),
        first_seen: at(h),
    }
}

#[test]
fn a_head_already_observed_keeps_its_first_sight() {
    let mut o = Observations(vec![seen(1, 10)]);
    assert!(!o.record(&head(1), at(50)), "seen again");
    assert_eq!(o.0, [seen(1, 10)]);
    assert!(o.record(&head(2), at(50)));
    assert_eq!(o.0, [seen(1, 10), seen(2, 50)]);
}

#[test]
fn the_receipt_prunes_what_it_covers() {
    let mut o = Observations((1..=4).map(|s| seen(s, s)).collect());
    assert!(!o.prune(None));
    assert!(o.prune(Some(&head(2))));
    assert_eq!(o.0, [seen(3, 3), seen(4, 4)]);
    assert!(!o.prune(Some(&head(2))), "nothing more to prune");
}

#[test]
fn past_the_cap_the_oldest_pair_merges_into_the_later_head_and_time() {
    // The first is seen after the second: a clock set back between runs.
    let mut list = vec![seen(1, 9), seen(2, 5)];
    list.extend((3..=MAX as u64 + 2).map(|s| seen(s, 10 + s)));
    let mut o = Observations(list);
    assert!(o.merge());
    assert_eq!(o.0.len(), MAX);
    // Two merges: 1 into 2, then that into 3, the later head and time kept.
    assert_eq!(o.0[0], seen(3, 13));
    let mut early = vec![seen(1, 900), seen(2, 5)];
    early.extend((3..=MAX as u64 + 1).map(|s| seen(s, 10 + s)));
    let mut o = Observations(early);
    assert!(o.merge());
    assert_eq!(
        o.0[0],
        Observation {
            first_seen: at(900),
            ..seen(2, 0)
        },
        "the later first sight is kept"
    );
    assert!(!o.merge(), "at the cap nothing merges");
}

#[test]
fn the_eligible_head_is_the_newest_past_the_hold_and_never_one_seen_later() {
    let now = at(100);
    let hold = hours(24);
    let o = Observations(vec![seen(0, 10), seen(1, 75), seen(2, 77), seen(3, 101)]);
    assert_eq!(o.eligible(hold, now, |_| true), Some(head(1)));
    let (next, when) = o.next(hold, now, &[Some(&head(1)), None]).unwrap();
    assert_eq!((next.seq, when), (2, Some(at(101))));
    let (next, _) = o
        .next(hold, now, &[Some(&head(1)), Some(&head(2))])
        .unwrap();
    assert_eq!(next.seq, 3, "past a receipt an attended run moved ahead");
    assert_eq!(o.next(hold, now, &[None, Some(&head(3))]), None);
    assert_eq!(
        o.eligible(hours(0), now, |_| true),
        Some(head(2)),
        "3 is ahead"
    );
    assert_eq!(o.eligible(hold, now, |h| h.seq != 1), None, "off the chain");
    let genesis = Observations(vec![seen(0, 10)]);
    assert_eq!(genesis.eligible(hold, now, |_| true), None, "never genesis");
    assert_eq!(o.since(Some(&head(1))), Some(at(77)));
    assert_eq!(o.newest(), Some(&seen(3, 101)));
}

#[test]
fn the_observations_file_decodes_strictly() {
    let o = Observations(vec![seen(1, 10), seen(2, 11)]);
    let bytes = o.to_bytes();
    assert_eq!(Observations::from_bytes(&bytes), Some(o));
    let text = String::from_utf8(bytes).unwrap();
    for bad in [
        text.replace("\"seq\"", "\"seq\":\"1\",\"x\""),
        text.replace(".000000Z", "Z"),
        text.replace("\n", ""),
        "{}\n".to_string(),
    ] {
        assert_eq!(Observations::from_bytes(bad.as_bytes()), None, "{bad}");
    }
    let over = Observations((0..=MAX as u64).map(|s| seen(s, s)).collect());
    assert_eq!(
        Observations::from_bytes(&over.to_bytes()),
        None,
        "past the cap"
    );
}

/// §FS-replica.9 item 4: a scope whose chain left its observations still
/// merges past the cap, though nothing is pruned, so it stores no more
/// than it reads back: the oldest off-chain head goes, the cut is kept and
/// the next run reads the file and finds the scope rewritten again.
#[test]
fn a_rewritten_scope_still_merges_past_the_cap() {
    use std::os::unix::fs::MetadataExt;

    use super::cut::Chain;
    use super::guard::Process;
    use super::hold::observe;
    use super::origin::Origin;
    use super::state::StateDir;
    use crate::model::ids::ScopeId;
    use crate::store::{chain, testing::TempDir, vault::Vault};

    let t = TempDir::new("hold-rewritten-cap");
    let v = Vault::create(&t.0.join("v")).unwrap();
    let scope = ScopeId::from_hex(&"7".repeat(32)).unwrap();
    chain::genesis(&v, &scope).unwrap();
    let uid = std::fs::metadata(v.root()).unwrap().uid();
    let c = Chain::read(&Origin::new(v.root(), uid, 1 << 16), &scope).unwrap();
    let dir = StateDir::open(&t.0.join("state"), &Process::current()).unwrap();
    let off = Observations((1..=MAX as u64).map(|s| seen(s, s)).collect());
    dir.store_observations(&scope, &off).unwrap();
    for run in 0..2 {
        let seen = observe(&dir, &scope, &c, None, (hours(24), at(MAX as u64 + 1))).unwrap();
        assert_eq!(seen.rewritten, Some(true), "run {run}");
        let kept = dir.observations(&scope).unwrap().0;
        assert_eq!(kept.len(), MAX, "run {run}");
        assert_eq!((kept[0].seq, kept.last().unwrap().head()), (2, c.head()));
    }
}
