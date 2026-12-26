//! The form of a MAC address list that lv1 keeps for the network device:
//! a fixed number of slots and a mark that makes the list match every
//! address.

use cellgov_mem::lanes;

/// The addresses of one list, by slot. A slot of 0 is free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AddressList<const N: usize> {
    matches_all: bool,
    slots: [u64; N],
}

impl<const N: usize> Default for AddressList<N> {
    /// A list with every slot free that matches no address.
    fn default() -> Self {
        Self {
            matches_all: false,
            slots: [0; N],
        }
    }
}

impl<const N: usize> AddressList<N> {
    /// The number of objects that [`Self::sync_term`] uses from its base:
    /// one for each slot, and one for the mark.
    pub(super) const SYNC_OBJECTS: u64 = N as u64 + 1;

    /// The slots, in lv1's order. A slot of 0 is free.
    pub(super) fn slots(&self) -> &[u64] {
        &self.slots
    }

    /// Whether the list matches every address of its kind.
    pub(super) fn matches_all(&self) -> bool {
        self.matches_all
    }

    /// Applies `change` to the list.
    pub(super) fn apply(&mut self, change: AddressListChange) {
        match change {
            AddressListChange::Emptied { matches_all } => {
                self.matches_all = matches_all;
                self.slots.fill(0);
            }
            AddressListChange::SlotSet { slot, address } => {
                let held = self.slots.get_mut(slot);
                debug_assert!(held.is_some(), "no slot {slot} in a list of {N}");
                if let Some(held) = held {
                    *held = address;
                }
            }
        }
    }

    /// The sync-state terms of the list in the lane source `source`. The
    /// slots are the objects from `base`, and the mark is the object after
    /// them. An empty list adds no term.
    pub(super) fn sync_term(&self, source: u8, base: u64) -> u128 {
        let mark = if self.matches_all {
            lanes::value_term(source, base + N as u64, &1u64)
        } else {
            0
        };
        (base..)
            .zip(&self.slots)
            .filter(|(_, address)| **address != 0)
            .map(|(object, address)| lanes::value_term(source, object, address))
            .fold(mark, u128::wrapping_add)
    }
}

/// A change to one address list of the network device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressListChange {
    /// The call freed every slot, and the list then matches every address
    /// or none.
    Emptied {
        /// Whether the list matches every address.
        matches_all: bool,
    },
    /// The call stored `address` in the slot `slot`. An address of 0 frees
    /// the slot.
    SlotSet {
        /// The slot's index.
        slot: usize,
        /// The address.
        address: u64,
    },
}
