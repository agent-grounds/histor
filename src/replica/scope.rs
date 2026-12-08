//! One scope as a send carries it: read before the transport starts, its
//! cut observed and checked against what was observed before, offered in
//! the hello with its sticky code, and reported at the end; and the codes
//! that stick to it. §FS-replica.9 items 3-4 §FS-replica.4 item 2
//! §FS-replica.13 item 6

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

use super::config::{Config, Row};
use super::cut::Chain;
use super::hello::{ControlDigest, FaultId, KindName, Offered, Sticky};
use super::hold::{self, Seen};
use super::origin::{Fault, Origin};
use super::output::{Ended, Report};
use super::proto::{Code, Head};
use super::state::{ScopeState, StateDir, STICKY};
use crate::model::ids::ObjectId;

/// One scope as the run carries it.
pub struct Scope<'c> {
    pub row: &'c Row,
    pub origin: Origin,
    /// Its durable state; `None` when it cannot be read, and the scope is
    /// then not offered.
    pub state: Option<ScopeState>,
    /// The chain at the cut, when the vault could be read and its genesis
    /// is the configured id.
    pub chain: Option<Chain>,
    /// Whether this run found the chain left what was observed or the
    /// receipt, whichever code the scope ends with. §FS-replica.9 items 4-5
    pub forked: bool,
    pub eligible: Option<Head>,
    pub offer: Option<Head>,
    pub ended: Option<Ended>,
    pub units: u64,
    pub erased_in_flight: u64,
    /// The acknowledgements its state frame relayed that did not pass.
    /// §FS-replica.10 item 6
    pub acks_rejected: u64,
    /// The accepted epoch's carried set, which home never asks for.
    /// §FS-replica.9 item 5
    pub carried: BTreeSet<ObjectId>,
    /// The record the accepted epoch was accepted with, which the hello
    /// names; none on epoch 1. §FS-replica.4 item 2
    pub control: Option<ControlDigest>,
}

impl Scope<'_> {
    /// Whether the scope ended other than `sent`, `noop` or `held`: it then
    /// serves no repair id. §FS-replica.8 item 2
    pub fn refused(&self) -> bool {
        self.ended.as_ref().is_some_and(|e| !e.status.ok())
    }

    /// Whether the scope ended with its own sticky code, which nothing
    /// later in the run replaces. §FS-replica.13 item 6
    pub fn own(&self) -> bool {
        let code = self.ended.as_ref().and_then(|e| e.code);
        code.is_some_and(|c| STICKY.contains(&c))
    }

    /// Whether the sender holds the scope's origin rewritten, found so by
    /// this run or stored: its chain then says nothing of what home holds.
    /// §FS-replica.9 items 4-5
    pub fn rewritten(&self) -> bool {
        let rewritten = Some("origin_rewritten");
        self.forked
            || self.ended.as_ref().and_then(|e| e.code) == rewritten
            || self.state.as_ref().and_then(|s| s.sticky) == rewritten
    }

    /// The receipt's `seq`: the receipted range is the records at or below it.
    pub fn receipted(&self) -> Option<u64> {
        self.state.as_ref()?.receipt.as_ref().map(|h| h.seq)
    }

    pub fn state(&mut self) -> &mut ScopeState {
        self.state.as_mut().expect("an offered scope has its state")
    }

    pub fn epoch(&self) -> u64 {
        self.state.as_ref().map_or(1, |s| s.epoch)
    }

    pub fn report(&self) -> Report {
        let failed = Ended::code("transport_failed", None);
        Report {
            scope: self.row.id.clone(),
            epoch: self.epoch(),
            ended: self.ended.clone().unwrap_or(failed),
            receipt: self.state.as_ref().and_then(|s| s.receipt.clone()),
            eligible: self.eligible.clone(),
            units: self.units,
            erased_in_flight: self.erased_in_flight,
            acks_rejected: self.acks_rejected,
        }
    }
}

/// The organization's sticky code and fault id, if it is sticky.
pub type Org = Option<(&'static str, FaultId)>;

/// Reads one scope before the transport starts: its state, then the cut,
/// observed under `hold` and checked against every retained observation
/// and the receipt. A sticky code ends the scope: its own, then the
/// organization's. The offer is the later of the eligible head and the
/// receipt. §FS-replica.4 item 2 §FS-replica.5 item 2 §FS-replica.9 items 3-4
/// §FS-replica.13 item 6
pub fn prepare<'c>(
    row: &'c Row,
    config: &Config,
    dir: &StateDir,
    hold: Duration,
    org: &Org,
) -> Scope<'c> {
    let mut s = Scope {
        row,
        origin: Origin::new(&row.vault, config.origin_uid, config.max_record_bytes),
        state: dir.scope(&row.id).ok(),
        chain: None,
        forked: false,
        eligible: None,
        offer: None,
        ended: None,
        units: 0,
        erased_in_flight: 0,
        acks_rejected: 0,
        carried: BTreeSet::new(),
        control: None,
    };
    let kept = (s.state.as_ref()).map(|st| super::accept::kept(dir, &row.id, st.epoch));
    let (Some(state), Some(Ok(kept))) = (&s.state, kept) else {
        s.ended = Some(Ended::code("io_failed", None));
        return s;
    };
    if let Some((c, bytes)) = kept {
        (s.carried, s.control) = (c.carried, Some(ControlDigest::of(&bytes)));
    }
    let (receipt, own) = (state.receipt.clone(), state.sticky);
    failpoint!("send.before_cut");
    match Chain::read(&s.origin, &row.id) {
        Err(f) => s.ended = Some(f.ended()),
        Ok(chain) => {
            match hold::observe(dir, &row.id, &chain, receipt.as_ref(), (hold, seen())) {
                Err(()) => s.ended = Some(Ended::code("io_failed", None)),
                Ok(Seen {
                    rewritten,
                    eligible,
                }) => {
                    s.eligible = eligible;
                    if let Some(truncated) = rewritten {
                        s.forked = true;
                        s.ended = Some(Fault::Rewritten { truncated }.ended());
                        stick(&mut s, dir);
                    }
                }
            }
            s.chain = Some(chain);
        }
    }
    match (own, org) {
        (Some(code), _) if !s.own() => s.ended = Some(Ended::code(code, None)),
        (None, Some((code, _))) if s.ended.is_none() => s.ended = Some(Ended::code(code, None)),
        _ => {}
    }
    s.offer = match (s.eligible.clone(), receipt) {
        (Some(e), Some(r)) if r.seq > e.seq => Some(r),
        (e, r) => e.or(r),
    };
    s
}

/// The time the sender saw a cut it has just read: never the run's start,
/// which earlier scopes' reads would make earlier. §FS-replica.9 item 3
fn seen() -> SystemTime {
    SystemTime::now()
}

/// Observes a configured scope the run does not offer, as it observes one
/// it does: its cut recorded, and a chain that left what was observed
/// stored as its own `origin_rewritten`. Nothing is reported for it, so a
/// scope it cannot read is passed over. §FS-replica.9 items 3-4
pub fn observe(row: &Row, config: &Config, dir: &StateDir, hold: Duration) {
    let Ok(mut state) = dir.scope(&row.id) else {
        return;
    };
    let origin = Origin::new(&row.vault, config.origin_uid, config.max_record_bytes);
    let Ok(chain) = Chain::read(&origin, &row.id) else {
        return;
    };
    let receipt = state.receipt.clone();
    let found = hold::observe(dir, &row.id, &chain, receipt.as_ref(), (hold, seen()));
    if found.is_ok_and(|s| s.rewritten.is_some()) && takes("origin_rewritten", state.sticky) {
        state.sticky = Some("origin_rewritten");
        let _ = dir.store(&row.id, &state);
    }
}

/// Whether `code` takes a scope's sticky slot from `held`: an empty slot
/// takes any, and `origin_rewritten` takes `replica_home_regressed`'s, so a
/// rewrite found on a regressed scope is said. §FS-replica.13 item 6
fn takes(code: &str, held: Option<&str>) -> bool {
    match held {
        None => true,
        Some(h) => h != code && code == "origin_rewritten",
    }
}

/// Stores the code that ended `s` as its own sticky code, when it is one
/// that sticks and [`takes`] the scope's slot; one that cannot be stored
/// leaves the slot as it was and ends the scope `io_failed`.
/// §FS-replica.13 item 6
pub fn stick(s: &mut Scope, dir: &StateDir) {
    let code = s.ended.as_ref().and_then(|e| e.code);
    let code = code.filter(|c| STICKY.contains(c));
    if let (Some(state), Some(c)) = (s.state.as_mut(), code) {
        if takes(c, state.sticky) {
            let held = state.sticky.replace(c);
            if dir.store(&s.row.id, state).is_err() {
                state.sticky = held;
                s.ended = Some(Ended::code("io_failed", None));
            }
        }
    }
}

/// The hello entry of a scope whose state was read: its own sticky code or
/// the organization's, with the organization's fault id.
/// §FS-replica.4 item 2 §FS-replica.13 item 6
pub fn offered(s: &Scope, org: &Org) -> Offered {
    let state = s.state.as_ref().expect("an offered scope has its state");
    let past = s.receipted().map_or(1, |r| r + 1);
    let kinds = match (&s.chain, &s.offer, &s.ended) {
        (Some(c), Some(o), None) if o.seq >= past => c.kinds(past, o.seq),
        _ => Vec::new(),
    };
    Offered {
        scope: s.row.id.clone(),
        epoch: state.epoch,
        control: s.control.clone(),
        origin: s.chain.as_ref().map(Chain::head),
        offer: s.offer.clone(),
        sticky: match (state.sticky, org) {
            (Some(c), _) => Some(Sticky {
                code: Code::of(c),
                fault: org.as_ref().map(|(_, f)| f.clone()),
            }),
            (None, Some((c, f))) => Some(Sticky {
                code: Code::of(c),
                fault: Some(f.clone()),
            }),
            (None, None) => None,
        },
        kinds: kinds.into_iter().map(KindName::of).collect(),
    }
}
