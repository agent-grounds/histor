//! Whether a held symlink is safe to write: it must resolve inside the root
//! it was captured under, followed through the capture's own links.
//! §FS-restore.2 item 4 §DF-restore-unsafe-symlinks

use std::collections::BTreeMap;

use crate::model::trees::{Entry, Mode};
use crate::sources::capture::top;
use crate::store::Error;
use crate::trace::{top_level, Walk};

/// The most links one resolution follows, as Linux's `ELOOP` limit.
const MAX_HOPS: usize = 40;

/// One capture's symlinks by laid-out path, each root a disposal contains
/// placed at its path under the disposal's top directory, so a link is
/// judged against every link that sits around it in `workspace/latest/`.
/// §FS-restore.2 items 2 and 4
pub struct Links {
    texts: BTreeMap<Vec<u8>, Vec<u8>>,
    fold: BTreeMap<String, Vec<u8>>,
}

impl Links {
    /// The links among `entries`, read from the store; `fold` maps a
    /// contained root's target to its disposal's target and its path there.
    pub fn new(
        w: &Walk<'_>,
        entries: &[&Entry],
        fold: BTreeMap<String, (String, Vec<u8>)>,
    ) -> Result<Self, Error> {
        let fold = fold
            .into_iter()
            .map(|(root, (ws, under))| {
                let mut at = top(&ws).into_bytes();
                at.push(b'/');
                at.extend(under);
                (root, at)
            })
            .collect();
        let mut links = Links {
            texts: BTreeMap::new(),
            fold,
        };
        for e in entries.iter().filter(|e| e.mode == Mode::Symlink) {
            if let (Some(s), Some(o)) = (w.store, &e.object) {
                let text = s.object(o)?;
                links.texts.insert(links.laid(&e.path).0, text);
            }
        }
        Ok(links)
    }

    /// A tree path laid out: its path and how many leading components name
    /// the root it was captured under.
    fn laid(&self, path: &[u8]) -> (Vec<u8>, usize) {
        let Some(at) = top_level(path).and_then(|t| self.fold.get(&t)) else {
            return (path.to_vec(), 1);
        };
        let mut out = at.clone();
        if let Some(i) = path.iter().position(|b| *b == b'/') {
            out.extend(&path[i..]);
        }
        let depth = at.split(|b| *b == b'/').count();
        (out, depth)
    }

    /// An absolute or escaping symlink target is unsafe: escaping means
    /// resolving outside the root the entry was captured under, so a link
    /// means the same under `workspace/latest/`. Resolution follows the
    /// capture's own links, the last component's too, and is unsafe when
    /// any step leaves the root, meets an empty or absolute link, or takes
    /// more than [`MAX_HOPS`] links. §FS-restore.2 item 4
    /// §DF-restore-unsafe-symlinks
    pub fn safe(&self, entry: &[u8], target: &[u8]) -> bool {
        let (laid, floor) = self.laid(entry);
        let mut at: Vec<&[u8]> = laid.split(|b| *b == b'/').collect();
        at.pop();
        let mut todo: Vec<&[u8]> = Vec::new();
        let mut hops = 0;
        let mut text = target;
        loop {
            if text.is_empty() || text.starts_with(b"/") {
                return false;
            }
            todo.extend(text.split(|b| *b == b'/').rev());
            let mut next = None;
            while let Some(part) = todo.pop() {
                match part {
                    b"" | b"." => {}
                    b".." if at.len() <= floor => return false,
                    b".." => {
                        at.pop();
                    }
                    name => {
                        at.push(name);
                        if let Some(t) = self.texts.get(&at.join(&b'/')) {
                            at.pop();
                            next = Some(t.as_slice());
                            break;
                        }
                    }
                }
            }
            match next {
                None => return true,
                Some(_) if hops == MAX_HOPS => return false,
                Some(t) => {
                    hops += 1;
                    text = t;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(pairs: &[(&str, &str)], fold: &[(&str, &str)]) -> Links {
        Links {
            texts: pairs
                .iter()
                .map(|(p, t)| (p.as_bytes().to_vec(), t.as_bytes().to_vec()))
                .collect(),
            fold: fold
                .iter()
                .map(|(r, at)| (r.to_string(), at.as_bytes().to_vec()))
                .collect(),
        }
    }

    /// §FS-restore.2 item 4: lexical cases, with no other link in the tree.
    #[test]
    fn symlinks_stay_inside_their_observation() {
        let none = links(&[], &[]);
        assert!(none.safe(b"t/a/link", b"../b"));
        assert!(none.safe(b"t/link", b"x/y"));
        assert!(!none.safe(b"t/link", b"../../etc"));
        assert!(!none.safe(b"t/link", b"/etc/passwd"));
        assert!(!none.safe(b"t/link", b""));
    }

    /// §FS-restore.2 item 4 §DF-restore-unsafe-symlinks: resolution follows
    /// the tree's own links, the last component's too; a loop is unsafe.
    #[test]
    fn escaping_is_judged_through_the_trees_own_links() {
        let l = links(&[("t/sub/up", ".."), ("t/up", "sub/up"), ("t/a", "a")], &[]);
        assert!(l.safe(b"t/sub/up", b".."));
        assert!(l.safe(b"t/up", b"sub/up"));
        assert!(l.safe(b"t/ok", b"up/up/sub/up/f"));
        assert!(!l.safe(b"t/x", b"up/up/../../etc"));
        assert!(!l.safe(b"t/y", b"up/.."));
        assert!(!l.safe(b"t/a", b"a"));
        let abs = links(&[("t/abs", "/etc")], &[]);
        assert!(!abs.safe(b"t/x", b"abs/hostname"));
    }

    /// §FS-restore.2 items 2 and 4: a contained root is judged where it is
    /// laid out, so its links count for the disposal's own links and its
    /// own links may not leave it.
    #[test]
    fn a_contained_root_is_judged_where_it_is_laid_out() {
        let l = links(&[("w/plans/r/sub/up", "..")], &[("rhei:r", "w/plans/r")]);
        assert!(!l.safe(b"w/x", b"plans/r/sub/up/../../.."));
        assert!(l.safe(b"w/x", b"plans/r/sub/up/../.."));
        assert!(!l.safe(b"rhei:r/x", b"../y"));
        assert!(l.safe(b"rhei:r/x", b"sub/up/y"));
    }
}
