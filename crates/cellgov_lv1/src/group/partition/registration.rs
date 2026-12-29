//! The partition group's registration, its state and the changes an
//! answer carries to it.

use cellgov_mem::scheme::{HashedSurface, Stamp};

use super::dabr::{self, DabrSetting, DabrState};
use super::rtc::{self, ClockRead};
use super::{console, partition_id, ppe, repository, shutdown};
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
    hashed_surfaces: &[
        HashedSurface {
            name: "the DABR and DABRX values that set_dabr set for each PPE hardware thread",
            source: Some(DABR_SOURCE),
            stamp: Stamp::Version(49),
        },
        HashedSurface {
            name: "the clock word and the time base of the last system controller clock read",
            source: Some(CLOCK_READ_SOURCE),
            stamp: Stamp::Version(54),
        },
    ],
};

/// The lane source of the DABR and DABRX values, one object per PPE
/// hardware thread, keyed by its thread number.
pub(crate) const DABR_SOURCE: u8 = 160;

/// The lane source of the last clock read, one object with the key 0.
pub(crate) const CLOCK_READ_SOURCE: u8 = 161;

/// The partition group's state: the DABR and DABRX values of each
/// thread, and the last read of the real-time clock. The repository and
/// the logical console keep no guest state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartitionState {
    dabrs: DabrState,
    clock_read: Option<ClockRead>,
}

impl PartitionState {
    /// The DABR and DABRX values that `set_dabr` set.
    pub fn dabrs(&self) -> &DabrState {
        &self.dabrs
    }

    /// The last read of the system controller's clock, or `None` before
    /// the first one.
    pub fn clock_read(&self) -> Option<ClockRead> {
        self.clock_read
    }

    /// Applies `change` to the state.
    pub(crate) fn apply(&mut self, change: PartitionChange) {
        match change {
            PartitionChange::DabrSet(setting) => self.dabrs.set(setting),
            PartitionChange::ClockRead(read) => self.clock_read = Some(read),
        }
    }

    /// The sync-state terms of the state.
    pub fn sync_term(&self) -> u128 {
        let clock_read = self.clock_read.map_or(0, |read| read.sync_term());
        self.dabrs.sync_term().wrapping_add(clock_read)
    }
}

/// A change to the partition group's state that an answer carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartitionChange {
    /// The call set the DABR and DABRX of a thread.
    DabrSet(DabrSetting),
    /// The call read the system controller's clock.
    ClockRead(ClockRead),
}

impl From<PartitionChange> for StateChange {
    fn from(change: PartitionChange) -> Self {
        StateChange::Partition(Box::new(change))
    }
}

#[cfg(test)]
#[path = "tests/dabr_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/rtc_hash_tests.rs"]
mod rtc_hash_tests;
