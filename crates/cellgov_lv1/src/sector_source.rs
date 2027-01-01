//! The sources of the sectors that a storage device serves.
//!
//! The hypervisor reads no host file. The code that builds a run gives it a
//! [`SectorSource`] for a storage region before the first step. The
//! completion of a read or a write of a region with no source is a refusal.
//! A source knows nothing of the sectors that the partition writes. The
//! storage group's state holds them, and each replaces the source's sector.
//!
//! The sources are configuration, as the firmware version is, and no state
//! hash covers them. The bytes that a completion lands are in guest memory,
//! and the hash of the memory covers those.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use cellgov_diag::{Gap, System};

use crate::group::storage::StorageRequestKind;

/// The bytes of one storage region.
///
/// A source is a function of its content alone: the same sectors give the
/// same bytes for the whole run, on each host. A source whose content
/// changed since the source first listed it returns
/// [`SectorSourceError::Changed`] and gives no bytes.
pub trait SectorSource: fmt::Debug + Send + Sync {
    /// A digest of each byte that the source can give.
    ///
    /// Two sources with the same identity give the same bytes. The value
    /// holds no host metadata, such as a path or a time stamp.
    fn identity(&self) -> [u8; 32];

    /// Fills `sectors` with the bytes that start at the sector `start` of
    /// the region.
    ///
    /// The length of `sectors` is a multiple of the device's block size.
    ///
    /// # Errors
    ///
    /// Returns a [`SectorSourceError`] when the source cannot give each
    /// byte. The content of `sectors` is then unspecified.
    fn read(&self, start: u64, sectors: &mut [u8]) -> Result<(), SectorSourceError>;
}

/// Why a [`SectorSource`] gave no bytes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SectorSourceError {
    /// The source holds no sector of this number.
    #[error("the source holds no sector {sector}")]
    PastEnd {
        /// The first missing sector, relative to the region.
        sector: u64,
    },
    /// The host file behind the sectors changed after the source listed it.
    #[error("{name} changed after CellGov listed it")]
    Changed {
        /// The name of the file inside the source's tree.
        name: String,
    },
    /// The host did not give the file behind the sectors.
    #[error("{name} cannot be read: {reason}")]
    Unreadable {
        /// The name of the file inside the source's tree.
        name: String,
        /// The host's reason.
        reason: String,
    },
}

/// Why CellGov has no bytes for the sectors of a `storage_read`, or for
/// those around the sectors of a `storage_write`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MissingSectors {
    /// The run has no source for the region.
    #[error("the image of region {region} of storage device {device}")]
    NoSource {
        /// The storage device id.
        device: u64,
        /// The region, as the partition counts the device's regions.
        region: u64,
    },
    /// The call does not set
    /// [`DEVICE_READ_THROUGH_DEVICE_0_FLAG`](cellgov_ps3_abi::lv1::storage_device_read::DEVICE_READ_THROUGH_DEVICE_0_FLAG).
    ///
    /// The kernel reads the regions of this device with the bit, and a source
    /// holds the bytes that it reads. No evidence shows the bytes of a
    /// transfer without the bit.
    #[error("a transfer of region {region} of storage device {device} without flag bit 2")]
    FlagClear {
        /// The storage device id.
        device: u64,
        /// The region, as the partition counts the device's regions.
        region: u64,
    },
    /// The call sets the bit of [`Self::FlagClear`], and the kernel reads the
    /// regions of this device without it.
    #[error("a transfer of region {region} of storage device {device} with flag bit 2")]
    FlagSet {
        /// The storage device id.
        device: u64,
        /// The region, as the partition counts the device's regions.
        region: u64,
    },
    /// The region's source gave no bytes.
    #[error("region {region} of storage device {device}: {source}")]
    Source {
        /// The storage device id.
        device: u64,
        /// The region, as the partition counts the device's regions.
        region: u64,
        /// The source's own reason.
        source: SectorSourceError,
    },
}

impl MissingSectors {
    /// The missing part, or `None` when the region's source gave no bytes.
    pub const fn gap(&self) -> Option<Gap> {
        const TRANSFER: Gap = Gap::not_modelled(System::Storage, "a storage transfer");
        match self {
            Self::NoSource { .. } => Some(Gap::not_provided(
                System::Storage,
                "the image of a storage region",
            )),
            Self::FlagClear { .. } => Some(TRANSFER.when("flag bit 2 is clear")),
            Self::FlagSet { .. } => Some(TRANSFER.when("flag bit 2 is set")),
            Self::Source { .. } => None,
        }
    }

    /// What the refusal of a request of `kind` names.
    pub(crate) const fn what(&self, kind: StorageRequestKind) -> &'static str {
        debug_assert!(
            matches!(
                (self, kind),
                (_, StorageRequestKind::Read)
                    | (
                        Self::NoSource { .. } | Self::FlagClear { .. } | Self::FlagSet { .. },
                        StorageRequestKind::Write
                    )
            ),
            "a write read its source, or a flush looked for one: the text below names a storage_read"
        );
        match self {
            Self::NoSource { .. } if matches!(kind, StorageRequestKind::Write) => {
                "the completion of a storage_write of a storage region that has no sector source"
            }
            Self::FlagClear { .. } if matches!(kind, StorageRequestKind::Write) => {
                "the bytes of a storage_write with flag bit 2 clear"
            }
            Self::FlagSet { .. } if matches!(kind, StorageRequestKind::Write) => {
                "the bytes of a storage_write with flag bit 2 set"
            }
            Self::FlagSet { .. } => "the bytes of a storage_read with flag bit 2 set",
            Self::NoSource { .. } => {
                "the completion of a storage_read of a storage region that has no sector source"
            }
            Self::FlagClear { .. } => "the bytes of a storage_read with flag bit 2 clear",
            Self::Source { source, .. } => match source {
                SectorSourceError::PastEnd { .. } => {
                    "the completion of a storage_read past the end of its sector source"
                }
                SectorSourceError::Changed { .. } => {
                    "the completion of a storage_read whose sector source changed during the run"
                }
                SectorSourceError::Unreadable { .. } => {
                    "the completion of a storage_read whose sector source cannot be read"
                }
            },
        }
    }
}

/// The source of each storage region that the run can read, by the
/// storage device id and the region.
///
/// Two values are equal when they hold the same regions with the same
/// [`SectorSource::identity`].
#[derive(Debug, Clone, Default)]
pub struct SectorSources {
    regions: BTreeMap<(u64, u64), Arc<dyn SectorSource>>,
}

impl SectorSources {
    pub(crate) fn set(&mut self, device: u64, region: u64, source: Arc<dyn SectorSource>) {
        self.regions.insert((device, region), source);
    }

    pub(crate) fn get(&self, device: u64, region: u64) -> Option<&dyn SectorSource> {
        self.regions.get(&(device, region)).map(|source| &**source)
    }

    /// The device, the region and the identity of each source, ascending by
    /// device and region.
    pub fn identities(&self) -> impl Iterator<Item = (u64, u64, [u8; 32])> + '_ {
        self.regions
            .iter()
            .map(|(&(device, region), source)| (device, region, source.identity()))
    }
}

/// A [`SectorSource`] of 512-byte sectors that a test gives in full.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectorBytes(pub Vec<u8>);

#[cfg(any(test, feature = "test-support"))]
impl SectorSource for SectorBytes {
    fn identity(&self) -> [u8; 32] {
        let mut identity = [0; 32];
        identity[..8].copy_from_slice(&cellgov_mem::hash::fnv1a(&self.0).to_be_bytes());
        identity[8..16].copy_from_slice(&(self.0.len() as u64).to_be_bytes());
        identity
    }

    fn read(&self, start: u64, sectors: &mut [u8]) -> Result<(), SectorSourceError> {
        let held = usize::try_from(start)
            .ok()
            .and_then(|start| start.checked_mul(512))
            .and_then(|at| self.0.get(at..at.checked_add(sectors.len())?));
        let sector = start.max(self.0.len() as u64 / 512);
        sectors.copy_from_slice(held.ok_or(SectorSourceError::PastEnd { sector })?);
        Ok(())
    }
}

impl PartialEq for SectorSources {
    fn eq(&self, other: &Self) -> bool {
        self.identities().eq(other.identities())
    }
}

impl Eq for SectorSources {}

#[cfg(test)]
#[path = "tests/sector_source_tests.rs"]
mod tests;
