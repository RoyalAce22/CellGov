//! The interrupt packets that the physical SPUs of the type 0 SPEs sent
//! since the last store to each interrupt status register.
//!
//! The pending event of the class's irq outlet does not tell whether the SPU
//! can send another packet. An end of interrupt takes the event, and it
//! stores nothing to the status register.
//!
//! Facts: `lv1.spe.type_0_interrupts.end_of_interrupt`.

use std::collections::BTreeSet;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};

use super::LOGICAL_SPE_SENT_INTERRUPT_SOURCE;

/// One interrupt class of one enabled type 0 SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpeInterruptClass {
    /// The spe id.
    pub spe: u64,
    /// The interrupt class, 0 to 2.
    pub class: u64,
}

/// Fields 1 and 2: the spe id and the class.
impl LaneValue for SpeInterruptClass {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.spe);
        lanes.lane(2, 0, self.class);
    }
}

/// Each class whose physical SPU sent its interrupt packet since the last
/// store to the status register of the class.
///
/// An SPE has no class in the state before `enable_logical_spe` gives it the
/// physical SPU.
///
/// [CBEA p:273 s:21.7] The SPU sends only one packet of a class until software stores to the status register of the class.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SentInterruptState {
    sent: BTreeSet<SpeInterruptClass>,
}

impl SentInterruptState {
    /// Whether the SPU sent the packet of `class` since the last store to the
    /// status register of the class.
    pub fn holds(&self, class: SpeInterruptClass) -> bool {
        self.sent.contains(&class)
    }

    /// Keeps that the SPU sent the packet of `class`.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when the state already holds `class`, because
    /// the SPU sends one packet between two stores to the status register.
    pub(crate) fn send(&mut self, class: SpeInterruptClass) {
        let unsent = self.sent.insert(class);
        debug_assert!(
            unsent,
            "a second interrupt packet of {class:?}: the call that sends it must first test the \
             sent classes, or store to the status register and rearm the class"
        );
    }

    /// Lets the SPU send another packet of `class`, after a store to the
    /// status register of the class.
    pub(crate) fn rearm(&mut self, class: SpeInterruptClass) {
        self.sent.remove(&class);
    }

    /// Removes each class of the SPE with the spe id `spe`, which a destruct
    /// call destroyed.
    pub(crate) fn remove_spe(&mut self, spe: u64) {
        self.sent.retain(|class| class.spe != spe);
    }

    /// The sync-state terms of the classes.
    ///
    /// Each class is one object of the lane source
    /// `LOGICAL_SPE_SENT_INTERRUPT_SOURCE`, keyed by its index in spe id and
    /// class order. A state with no class adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..).zip(&self.sent).fold(0u128, |sum, (index, class)| {
            sum.wrapping_add(lanes::value_term(
                LOGICAL_SPE_SENT_INTERRUPT_SOURCE,
                index,
                class,
            ))
        })
    }
}

#[cfg(test)]
#[path = "tests/sent_interrupt_hash_tests.rs"]
mod hash_tests;
