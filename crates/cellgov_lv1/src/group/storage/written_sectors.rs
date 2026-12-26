//! The sectors that the partition wrote. Each one replaces the sector that
//! its sector source gives.

use std::sync::Arc;

use cellgov_mem::lanes::{LaneMap, LaneValue, ObjectLanes};

/// The lane source of the written sectors: one object for each sector.
pub(crate) const WRITTEN_SECTOR_SOURCE: u8 = 215;

/// The place of a sector on a storage device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SectorPlace {
    /// The storage device id.
    pub device: u64,
    /// The region, as the partition counts the device's regions.
    pub region: u64,
    /// The sector, relative to the region.
    pub sector: u64,
}

impl SectorPlace {
    /// The sector's lane object under [`WRITTEN_SECTOR_SOURCE`].
    ///
    /// Different places give different objects, because lv1's checks of a
    /// write keep the device id and the region below 16 and the sector below
    /// 2^56.
    fn object(self) -> u64 {
        debug_assert!(
            self.device < 16 && self.region < 16 && self.sector >> 56 == 0,
            "a written sector outside the places that a lane object holds: {self:?}"
        );
        self.device << 60 | self.region << 56 | self.sector
    }
}

/// The bytes of one written sector. A snapshot shares them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sector(Arc<[u8]>);

impl LaneValue for Sector {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.bytes(1, &[], &self.0);
    }
}

/// The last bytes that the partition wrote to each sector.
///
/// The map keeps its part of the state hash up to date at each write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct WrittenSectors(LaneMap<SectorPlace, Sector>);

impl Default for WrittenSectors {
    fn default() -> Self {
        Self(LaneMap::new(WRITTEN_SECTOR_SOURCE, SectorPlace::object))
    }
}

impl WrittenSectors {
    /// Puts `bytes` in the sector at `place`.
    pub(super) fn write(&mut self, place: SectorPlace, bytes: Arc<[u8]>) {
        debug_assert!(
            bytes.len() == 512,
            "a written sector of {} bytes: a read copies it over one 512-byte sector of the source",
            bytes.len()
        );
        self.0.insert(place, Sector(bytes));
    }

    /// The bytes of the sector at `place`, or `None` when the partition did
    /// not write it.
    pub(super) fn get(&self, place: SectorPlace) -> Option<&[u8]> {
        self.0.get(place).map(|sector| &*sector.0)
    }

    /// Each written sector and its bytes, ascending by place.
    pub(super) fn iter(&self) -> impl Iterator<Item = (SectorPlace, &[u8])> + '_ {
        self.0.iter().map(|(place, sector)| (place, &*sector.0))
    }

    /// The sum of the sectors' sync-state terms.
    pub(super) fn sync_term(&self) -> u128 {
        self.0.partial()
    }
}

#[cfg(test)]
#[path = "tests/written_sector_hash_tests.rs"]
mod hash_tests;
