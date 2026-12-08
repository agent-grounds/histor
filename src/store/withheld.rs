//! `Withheld`, a replica epoch's verified carried set: the targets its
//! authenticated control record carries from every earlier epoch, which no
//! reader of the epoch's vault ever gets the bytes of. `cli` verifies the
//! control and hands the set in before any read; `store` never learns how,
//! so neither it nor `sources` or `restore` depends on `replica`. The set is
//! folded into the erasures every reader consults, beside the targets the
//! chain's own intents name. §FS-replica.11 items 5-6 §AR-crate.3

use std::collections::BTreeSet;

use super::chain::Erasures;
use super::{Error, Store};
use crate::model::ids::ObjectId;

/// An epoch's carried set, as its verified control names it; empty for a
/// vault that is no replica epoch, and for `--store` alone, which reads the
/// chain alone. §FS-replica.11 items 5-6
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Withheld(BTreeSet<ObjectId>);

impl Withheld {
    /// The carried set of a control the caller has verified.
    pub fn verified(carried: BTreeSet<ObjectId>) -> Withheld {
        Withheld(carried)
    }
}

impl Store {
    /// The store whose every read and append withholds the verified carried
    /// set `w`, given before any read. §FS-replica.11 item 5 §AR-crate.3
    pub fn with_withheld(self, w: Withheld) -> Store {
        Store {
            withheld: w,
            ..self
        }
    }
}

impl Erasures {
    /// Folds a carried set in: each id is withheld from every reader as a
    /// target is, and kept apart, so a read can say why. §FS-replica.11 item 5
    pub fn with(mut self, w: &Withheld) -> Erasures {
        self.targets.extend(w.0.iter().cloned());
        self.withheld = w.0.clone();
        self
    }

    /// Whether the chain's own intents erase `id`: `erase` decides "already
    /// erased" from these alone, so a carried target the chain references
    /// stays natively erasable. §FS-replica.11 item 5 §FS-erase.3 item 2
    pub fn own(&self, id: &ObjectId) -> bool {
        self.intents.iter().any(|(_, t)| t.contains(id))
    }

    /// Refuses a read of a withheld object `erased`, saying when it is the
    /// epoch's control record that withholds it. §FS-erase.3
    /// §FS-replica.11 item 5
    pub fn refuse(&self, id: &ObjectId) -> Result<(), Error> {
        match (self.targets.contains(id), self.withheld.contains(id)) {
            (_, true) if !self.own(id) => Err(Error::new(
                "erased",
                format!("{id} is erased, per the epoch's control record"),
            )),
            (true, _) => Err(Error::new("erased", format!("{id} is erased"))),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ids::RecordId;

    fn id(c: char) -> ObjectId {
        ObjectId::from_hex(&c.to_string().repeat(64)).unwrap()
    }

    /// §FS-replica.11 item 5: a carried id is withheld as a target is, and a
    /// read of it says the control withholds it; only the chain's own
    /// intents make one "already erased".
    #[test]
    fn a_carried_id_is_withheld_and_says_why() {
        let intent = RecordId::from_hex(&"1".repeat(64)).unwrap();
        let mut e = Erasures::default();
        e.targets.insert(id('a'));
        e.intents.push((intent, vec![id('a')]));
        let e = e.with(&Withheld::verified([id('b'), id('a')].into()));
        assert!(e.targets.contains(&id('b')) && e.withheld.contains(&id('b')));
        let carried = e.refuse(&id('b')).unwrap_err();
        assert_eq!(carried.code, "erased");
        assert!(
            carried.detail.contains("control record"),
            "{}",
            carried.detail
        );
        let own = e.refuse(&id('a')).unwrap_err();
        assert!(!own.detail.contains("control record"));
        assert!(e.refuse(&id('c')).is_ok());
        assert!(e.own(&id('a')) && !e.own(&id('b')));
        let none = Erasures::default().with(&Withheld::default());
        assert!(none.targets.is_empty() && none.withheld.is_empty());
    }
}
