//! The sender's in-band acceptance of a recovery epoch. A state frame that
//! refuses a scope `epoch_unaccepted` relays the live epoch's control: the
//! sender writes it privately, runs `control_verifier` on it, holds it to
//! every binding against its own state and its chain at the cut, and then
//! accepts it in one durable transition whose commit point is the new state
//! file. A record that fails is an organization fault and changes nothing;
//! a verifier that never ran checks nothing. §FS-replica.11 items 3-4

use std::collections::BTreeSet;
use std::io;
use std::time::Instant;

use super::ack_verify;
use super::config::Config;
use super::cut::Chain;
use super::epoch::Control;
use super::hello::ControlDigest;
use super::hold::Observations;
use super::output::Ended;
use super::resume::Cause;
use super::send::Scope;
use super::state::{ScopeState, StateDir};
use super::state_frame::{Relayed, State};
use crate::model::ids::{ObjectId, RecordId, ScopeId};
use crate::store::canonical;
use crate::store::records::Kind;
use crate::witness::verifier::{self, Auth, Env};

/// What came of a relayed control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Judged {
    /// Accepted: the scope is on the new epoch.
    Accepted,
    /// Nothing checked it, or nothing could be stored: nothing changed.
    Unchanged,
    /// Its signature or a binding failed: an organization fault.
    Fault,
}

/// Judges the control each offered scope's state frame relays, within
/// `until`, and returns the scopes whose control was a fault, each with
/// its cause. §FS-replica.11 item 3 §FS-replica.13 item 6
pub fn accept(
    scopes: &mut [Scope],
    offered: &[(usize, &State)],
    config: &Config,
    dir: &StateDir,
    until: Instant,
) -> Vec<(usize, Cause)> {
    let mut faulted = Vec::new();
    for &(i, st) in offered {
        let relayed = st.control.as_ref();
        let unaccepted = st.code.is_some_and(|c| c.as_str() == "epoch_unaccepted");
        let Some(r) = relayed.filter(|_| unaccepted) else {
            continue;
        };
        match judge(&mut scopes[i], r, config, dir, until) {
            Judged::Fault => faulted.push((i, Cause::Control)),
            Judged::Accepted | Judged::Unchanged => {}
        }
    }
    faulted
}

/// Verifies and binds one relayed control, then accepts it.
fn judge(s: &mut Scope, r: &Relayed, config: &Config, dir: &StateDir, until: Instant) -> Judged {
    let (Some(state), Some(_)) = (s.state.clone(), s.chain.as_ref()) else {
        return Judged::Unchanged;
    };
    if Instant::now() >= until {
        return Judged::Unchanged;
    }
    let Ok(path) = ack_verify::private(r, dir) else {
        return Judged::Unchanged;
    };
    match verifier::run_until(&config.control_verifier, &path, Env::Inherited, until) {
        Auth::NotRun => return Judged::Unchanged,
        Auth::Rejected => return Judged::Fault,
        Auth::Accepted => {}
    }
    let Ok(c) = Control::from_bytes(&r.statement) else {
        return Judged::Fault;
    };
    let Ok(previous) = carried(dir, &s.row.id, state.epoch) else {
        return Judged::Unchanged;
    };
    if !binds(&c, s, &state, &previous) {
        return Judged::Fault;
    }
    match transition(s, dir, &c, r, state) {
        Ok(()) => Judged::Accepted,
        Err(_) => {
            s.ended = Some(Ended::code("io_failed", None));
            Judged::Unchanged
        }
    }
}

/// Every binding of §FS-replica.11 item 3: the scope its own, the old epoch
/// its accepted one, `receipted` its stored receipt, `corrected` on its
/// chain at the cut, the next epoch, no rejected id on that chain at or
/// below `corrected`, and a carried set holding its previous one and every
/// erasure target of its chain that home received.
fn binds(c: &Control, s: &Scope, state: &ScopeState, previous: &BTreeSet<ObjectId>) -> bool {
    let chain = s.chain.as_ref().expect("judged with its chain");
    let Some(corrected) = c.corrected.as_ref().filter(|h| chain.holds(h)) else {
        return false;
    };
    let below: BTreeSet<&RecordId> = (0..=corrected.seq).filter_map(|q| chain.at(q)).collect();
    c.scope == s.row.id
        && c.old_epoch == Some(state.epoch)
        && c.receipted == state.receipt
        && c.epoch == state.epoch + 1
        && c.rejected.iter().all(|r| !below.contains(r))
        && previous.is_subset(&c.carried)
        && received(chain, state).is_subset(&c.carried)
}

/// The targets of the erase-intents of `chain` home received: those of the
/// receipted range while the chain holds the receipt; on a chain rewritten
/// under it, whose `seq` says nothing of what home holds, those of each
/// erase-intent a receipt of the accepted epoch covered, wherever the chain
/// still holds it and whatever `corrected` is. §FS-replica.11 item 3
fn received(chain: &Chain, state: &ScopeState) -> BTreeSet<ObjectId> {
    let Some(r) = &state.receipt else {
        return BTreeSet::new();
    };
    if chain.holds(r) {
        return chain.erased_through(r.seq).cloned().collect();
    }
    let covered = ack_verify::covered(state);
    (1..=chain.head().seq)
        .filter(|&q| chain.at(q).is_some_and(|id| covered.contains(id)))
        .map(|q| chain.record(q))
        .filter(|r| r.kind == Kind::EraseIntent)
        .filter_map(|r| r.erasure.as_ref())
        .flat_map(|h| h.targets.iter().cloned())
        .collect()
}

/// The one durable transition: the old epoch's state, its off-chain
/// observations and the record it was accepted with kept as evidence, the
/// new record stored, the observations kept those on the chain, and last
/// the new state: the new epoch, no receipt, no sticky code, and the
/// intents, echo and capacity kept. The scope then ends `epoch_unaccepted`
/// on the new epoch. §FS-replica.11 item 3 §FS-replica.9 item 6
fn transition(
    s: &mut Scope,
    dir: &StateDir,
    c: &Control,
    r: &Relayed,
    state: ScopeState,
) -> io::Result<()> {
    let chain = s.chain.as_ref().expect("judged with its chain");
    keep(dir, &s.row.id, &state, chain, r)?;
    failpoint!("send.before_epoch_state");
    let next = ScopeState {
        epoch: c.epoch,
        receipt: None,
        sticky: None,
        ..state
    };
    dir.store(&s.row.id, &next)?;
    s.state = Some(next);
    s.forked = false;
    s.carried = c.carried.clone();
    s.control = Some(ControlDigest::of(&r.statement));
    s.ended = Some(Ended::code("epoch_unaccepted", None));
    Ok(())
}

/// The carried set of the scope's accepted epoch `epoch`, empty while it
/// was accepted with no record. §FS-replica.9 item 6
pub fn carried(dir: &StateDir, id: &ScopeId, epoch: u64) -> Result<BTreeSet<ObjectId>, ()> {
    Ok(kept(dir, id, epoch)?
        .map(|(c, _)| c.carried)
        .unwrap_or_default())
}

/// The record the scope's accepted epoch `epoch` was accepted with, and its
/// bytes: the one `scopes/<id>/epoch.json` keeps, or, after a crash that
/// stored the next epoch's record before its state, the one kept as
/// evidence; none on epoch 1. One that cannot be read or decoded is an
/// error. §FS-replica.9 item 6 §FS-replica.4 item 2
pub fn kept(dir: &StateDir, id: &ScopeId, epoch: u64) -> Result<Option<(Control, Vec<u8>)>, ()> {
    let read = |name: String| -> Result<Option<(Control, Vec<u8>)>, ()> {
        match dir.read_root(&name).map_err(drop)? {
            None => Ok(None),
            Some(b) => Control::from_bytes(&b).map(|c| Some((c, b))).map_err(drop),
        }
    };
    let scope = format!("scopes/{}", id.hex());
    match read(format!("{scope}/epoch.json"))? {
        Some((c, b)) if c.epoch == epoch => Ok(Some((c, b))),
        _ => read(format!("{scope}/evidence/e{epoch}.epoch.json")),
    }
}

/// Keeps epoch N's evidence, each file written once: its state, its
/// observations off the chain at the cut and the record it was accepted
/// with; then stores the new record and keeps the observations on the
/// chain. §FS-replica.9 item 6 §FS-replica.11 item 3
fn keep(
    dir: &StateDir,
    id: &ScopeId,
    state: &ScopeState,
    chain: &Chain,
    r: &Relayed,
) -> io::Result<()> {
    let (n, hex) = (state.epoch, id.hex());
    let once = |name: String, bytes: &[u8]| -> io::Result<()> {
        if dir
            .read_root(&format!("scopes/{hex}/evidence/{name}"))?
            .is_none()
        {
            dir.write_root(&["scopes", hex, "evidence"], &name, bytes)?;
        }
        Ok(())
    };
    let bytes = canonical::to_bytes(&state.to_value()).map_err(io::Error::other)?;
    once(format!("e{n}.state.json"), &bytes)?;
    let seen = dir
        .observations(id)
        .map_err(|()| io::Error::other("observations"))?;
    let (on, off) = seen.0.into_iter().partition(|o| chain.holds(&o.head()));
    once(
        format!("e{n}.observations.json"),
        &Observations(off).to_bytes(),
    )?;
    let scope = format!("scopes/{hex}");
    let record = dir.read_root(&format!("{scope}/epoch.json"))?;
    let sig = dir.read_root(&format!("{scope}/epoch.json.sig"))?;
    if let (Some(record), Some(sig)) = (record, sig) {
        if Control::from_bytes(&record).is_ok_and(|c| c.epoch == n) {
            once(format!("e{n}.epoch.json.sig"), &sig)?;
            once(format!("e{n}.epoch.json"), &record)?;
        }
    }
    dir.write_root(&["scopes", hex], "epoch.json.sig", &r.sig)?;
    dir.write_root(&["scopes", hex], "epoch.json", &r.statement)?;
    dir.store_observations(id, &Observations(on))
}
