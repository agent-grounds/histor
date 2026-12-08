//! Home's relay of the host's signed statements, which it never parses,
//! verifies, makes or acts on: each acknowledgement of an offered scope's
//! live or frozen epoch, verbatim with its signature, in that scope's state
//! frame until a hello echoes it, and the organization's resume record in
//! the session's first state frame. Each echoed intent id is appended to
//! its epoch's `.acked`, whose acknowledgements are relayed no more. Every
//! count and size is bounded where it is read. §FS-replica.10 item 5
//! §FS-replica.4 item 3 §FS-replica.13 item 6 §AR-replica.2 item 3

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use super::admit_session;
use super::enroll::{Receiver, Row};
use super::frame::CAP;
use super::guard::{self, Of, Process};
use super::hello::{Acked, Offered};
use super::layout;
use super::ledger::{self, next_line};
use super::state_frame::{Relayed, State, MAX_RELAYED, SIG_CAP};
use crate::model::ids::{RecordId, ScopeId};
use crate::store::canonical;
use crate::store::safe::{self, Rule};

/// The caps of an acknowledgement and of a resume record. §FS-replica.3 item 6
pub const ACK_CAP: u64 = 64 << 10;
pub const RESUME_CAP: u64 = 64 << 10;

/// The most acknowledgements a session reads. §FS-replica.13 item 4
pub const MAX_ACKS: usize = 1024;

/// The most names of `<control>/acks/` a session looks at. §FS-replica.10 item 5
pub const MAX_NAMES: usize = 1 << 16;

/// One epoch of one scope.
type Epoch = (ScopeId, u64);

/// Whether `n` is the row's live epoch or one of its frozen ones.
fn enrolled(row: &Row, n: u64) -> bool {
    n == row.epoch || row.frozen.contains(&n)
}

/// The cap of an `.acked`: a ledger file's. §FS-replica.10 item 5
fn cap(entry: &Receiver) -> u64 {
    admit_session::ledger(entry).cap
}

/// The ids of `wanted` that the `.acked` at `path` lists, read a line at a
/// time to at most `cap` bytes; a line other than 64 lowercase hex names
/// nothing, and a missing or unreadable file lists none.
/// §FS-replica.10 item 5
pub fn listed(path: &Path, cap: u64, wanted: &BTreeSet<RecordId>) -> BTreeSet<RecordId> {
    let mut found = BTreeSet::new();
    if wanted.is_empty() {
        return found;
    }
    let Ok((file, _)) = safe::open(path, Rule::default()) else {
        return found;
    };
    let (mut r, mut buf) = (BufReader::new(file.take(cap)), Vec::new());
    while next_line(&mut r, &mut buf) {
        let id = std::str::from_utf8(&buf)
            .ok()
            .and_then(|l| RecordId::from_hex(l.strip_suffix('\n')?));
        found.extend(id.filter(|id| wanted.contains(id)));
    }
    found
}

/// Appends each echoed id of an enrolled row's live or frozen epoch that its
/// `.acked` does not list yet, with the replica's file mode, and fsyncs the
/// file and, when it made it, the tree. A line that would take the file
/// past its cap is not written: that acknowledgement is relayed again.
/// Run once the hello is read, before the first state frame.
/// §FS-replica.10 item 5 §FS-replica.3 item 5 §FS-replica.14 item 5
pub fn echoed(entry: &Receiver, acked: &[Acked]) {
    let mut by: BTreeMap<Epoch, BTreeSet<RecordId>> = BTreeMap::new();
    for a in acked {
        if entry
            .row(&a.scope)
            .is_some_and(|row| enrolled(row, a.epoch))
        {
            let ids = by.entry((a.scope.clone(), a.epoch)).or_default();
            ids.insert(a.intent.clone());
        }
    }
    let cap = cap(entry);
    for ((scope, n), ids) in by {
        let path = layout::acked(&entry.tree, &scope, n);
        let seen = listed(&path, cap, &ids);
        let new: Vec<&RecordId> = ids.difference(&seen).collect();
        if new.is_empty() {
            continue;
        }
        let made = fs::symlink_metadata(&path).is_err();
        let line = |ids: &[&RecordId]| -> Vec<u8> {
            ids.iter()
                .flat_map(|i| format!("{}\n", i.hex()).into_bytes())
                .collect()
        };
        let wrote = match ledger::append(&path, &line(&new), cap) {
            Ok(true) => true,
            // The batch passes the cap: as many as fit, one at a time.
            Ok(false) => {
                new.iter()
                    .map_while(|i| ledger::append(&path, &line(&[i]), cap).ok().filter(|w| *w))
                    .count()
                    > 0
            }
            Err(_) => false,
        };
        if wrote {
            let _ = sync(&path, made.then_some(&entry.tree));
        }
    }
}

/// Fsyncs the file at `path`, and `dir` when the append made the file.
fn sync(path: &Path, dir: Option<&PathBuf>) -> std::io::Result<()> {
    let (f, _) = safe::open(path, Rule::default())
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
    f.sync_all()?;
    match dir {
        Some(d) => File::open(d)?.sync_all(),
        None => Ok(()),
    }
}

/// A relayed statement and its signature, each read through the file guard
/// within its cap; `None` passes it over. §FS-replica.3 item 6
fn relayed(path: &Path, cap: u64, p: &Process) -> Option<Relayed> {
    Some(Relayed {
        statement: guard::read(path, cap, Of::Control, p).ok()?,
        sig: guard::read(&layout::sig(path), SIG_CAP as u64, Of::Control, p).ok()?,
    })
}

/// What one session relays: each offered scope's acknowledgements not yet
/// echoed, in the order of their names, read only as its state frame is
/// filled, and the resume record for the first state frame.
pub struct Relay {
    queued: BTreeMap<ScopeId, VecDeque<PathBuf>>,
    resume: Option<Relayed>,
    read: usize,
    process: Process,
}

impl Relay {
    /// Lists `<control>/acks/` once, looking at no more than
    /// [`MAX_NAMES`] names: one of a scope the hello offers, of its row's
    /// live or a frozen epoch, whose intent the epoch's `.acked` does not
    /// list, is queued; any other name is passed over. The resume record is
    /// read now. §FS-replica.10 item 5 §FS-replica.13 item 6
    pub fn read(entry: &Receiver, offered: &[Offered], p: &Process) -> Relay {
        let rows: BTreeMap<&ScopeId, &Row> = offered
            .iter()
            .filter_map(|o| Some((&o.scope, entry.row(&o.scope)?)))
            .collect();
        let mut named: BTreeMap<String, (ScopeId, u64, RecordId)> = BTreeMap::new();
        let dir = layout::control_acks(&entry.control);
        let names = fs::read_dir(&dir).into_iter().flatten().take(MAX_NAMES);
        for e in names.flatten() {
            let Some(name) = e.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Some((scope, n, intent)) = layout::parse_ack_name(&name) else {
                continue;
            };
            if rows.get(&scope).is_some_and(|row| enrolled(row, n)) {
                named.insert(name, (scope, n, intent));
            }
        }
        let mut by: BTreeMap<Epoch, BTreeSet<RecordId>> = BTreeMap::new();
        for (scope, n, intent) in named.values() {
            by.entry((scope.clone(), *n))
                .or_default()
                .insert(intent.clone());
        }
        let cap = cap(entry);
        let echoed: BTreeMap<Epoch, BTreeSet<RecordId>> = by
            .into_iter()
            .map(|((s, n), ids)| {
                let seen = listed(&layout::acked(&entry.tree, &s, n), cap, &ids);
                ((s, n), seen)
            })
            .collect();
        let mut queued: BTreeMap<ScopeId, VecDeque<PathBuf>> = BTreeMap::new();
        for (name, (scope, n, intent)) in named {
            if !echoed[&(scope.clone(), n)].contains(&intent) {
                queued.entry(scope).or_default().push_back(dir.join(name));
            }
        }
        let resume = layout::control_resume(&entry.control, &entry.organization);
        Relay {
            queued,
            resume: relayed(&resume, RESUME_CAP, p),
            read: 0,
            process: p.clone(),
        }
    }

    /// Fills the state frame `s` about to be sent: the resume record if it
    /// is the session's first, then the scope's queued acknowledgements in
    /// order, at most 256 to a frame and [`MAX_ACKS`] read in the session,
    /// while the frame stays within its cap; none beside a control. One that
    /// fails the guard is passed over, and one that does not fit waits for a
    /// later session. §FS-replica.4 item 3 §FS-replica.10 item 5
    pub fn fill(&mut self, mut s: State) -> State {
        if let Some(r) = self.resume.take() {
            s.resume = Some(r);
        }
        if s.control.is_some() {
            return s;
        }
        let Some(queue) = self.queued.get_mut(&s.scope) else {
            return s;
        };
        let len = |v| canonical::to_bytes(&v).map_or(usize::MAX, |b| b.len());
        let mut size = len(s.to_value());
        while s.acks.len() < MAX_RELAYED && self.read < MAX_ACKS {
            let Some(path) = queue.pop_front() else {
                break;
            };
            self.read += 1;
            let Some(a) = relayed(&path, ACK_CAP, &self.process) else {
                continue;
            };
            // Its bytes in the list: itself and, after the first, a comma.
            let more = len(a.to_value()) - 1 + usize::from(!s.acks.is_empty());
            if size.saturating_add(more) > CAP as usize {
                break;
            }
            size += more;
            s.acks.push(a);
        }
        s
    }
}
