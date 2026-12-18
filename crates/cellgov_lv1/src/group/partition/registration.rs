//! The partition group's registration, its state and the changes an
//! answer carries to it.

use cellgov_mem::scheme::{HashedSurface, Stamp};

use super::dabr::{self, DabrSetting, DabrState};
use super::{console, partition_id, ppe, repository, rtc, shutdown};
use crate::group::state::StateChange;
use crate::group::table::Group;

/// The partition group's registration.
#[allow(
    clippy::single_range_in_vec_init,
    reason = "`lanes` is the list of the group's lane ranges, and this group has one range"
)]
pub(crate) const GROUP: Group = Group {
    name: "partition",
    hypercalls: &[
        ppe::HYPERCALLS,
        partition_id::HYPERCALLS,
        repository::HYPERCALLS,
        dabr::HYPERCALLS,
        console::HYPERCALLS,
        rtc::HYPERCALLS,
        shutdown::HYPERCALLS,
    ],
    lanes: &[160..=175],
    hashed_surfaces: &[HashedSurface {
        name: "the DABR and DABRX values that set_dabr set for each PPE hardware thread",
        source: Some(DABR_SOURCE),
        stamp: Stamp::Version(49),
    }],
};

/// The lane source of the DABR and DABRX values, one object per PPE
/// hardware thread, keyed by its thread number.
pub(crate) const DABR_SOURCE: u8 = 160;

/// The partition group's state: the DABR and DABRX values of each
/// thread. The repository, the logical console and the real-time clock
/// keep no guest state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartitionState {
    dabrs: DabrState,
}

impl PartitionState {
    /// The DABR and DABRX values that `set_dabr` set.
    pub fn dabrs(&self) -> &DabrState {
        &self.dabrs
    }

    /// Applies `change` to the state.
    pub(crate) fn apply(&mut self, change: PartitionChange) {
        match change {
            PartitionChange::DabrSet(setting) => self.dabrs.set(setting),
        }
    }

    /// The sync-state terms of the state.
    pub fn sync_term(&self) -> u128 {
        self.dabrs.sync_term()
    }
}

/// A change to the partition group's state that an answer carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartitionChange {
    /// The call set the DABR and DABRX of a thread.
    DabrSet(DabrSetting),
}

impl From<PartitionChange> for StateChange {
    fn from(change: PartitionChange) -> Self {
        StateChange::Partition(Box::new(change))
    }
}

#[cfg(test)]
#[path = "tests/dabr_hash_tests.rs"]
mod hash_tests;
