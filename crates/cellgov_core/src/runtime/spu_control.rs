//! `SPU_PrivCntl`, `SPU_LSLR` and `MFC_MSSync` in the area of a physical
//! SPU.
//!
//! The area holds the word of `SPU_PrivCntl` and the last request of
//! `MFC_MSSync`. The SPU unit holds the limit of `SPU_LSLR`, because its
//! own loads, stores and fetches wrap at the limit.
//!
//! The model refuses these accesses by name:
//! - a store that asks `SPU_PrivCntl` for the single-step mode or for the
//!   attention event;
//! - a store to `SPU_LSLR` of a value that is no limit, or while the SPU runs
//!   or its MFC holds a command;
//! - an access of the kernel, or of a proxy command, to a byte of the local
//!   store past the limit.
//!
//! CellGov chose that a synchronization takes no time of its own: `MFC_MSSync`
//! gives 0 from the commit at which the last tracked transfer lands. No
//! source gives the time.
//!
//! Facts: `hw.spu.area_reset.privileged_control`,
//! `hw.spu.area_reset.storage_limit`,
//! `hw.spu.area_save.privileged_control`,
//! `hw.spu.area_save.multisource_sync`.

use cellgov_event::UnitId;
use cellgov_exec::ProblemStateError;
use cellgov_ps3_abi::hw::spu::{is_local_store_limit, MFC_MSSYNC_S, SPU_LS_SIZE};
use cellgov_ps3_abi::hw::spu_area::SPU_PRIV_CNTL_LE;

use super::spu_area::{SpuArea, SpuAreaRefusal};
use super::Runtime;

/// A register of this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ControlRegister {
    /// `MFC_MSSync`.
    MultisourceSync,
    /// `SPU_PrivCntl`.
    Privileged,
    /// `SPU_LSLR`.
    StorageLimit,
}

impl ControlRegister {
    /// The bits that a store can set.
    ///
    /// [CBEA p:234 s:16.1] A sets the attention event request, and S sets the single-step mode.
    /// [CBEA p:105 s:8.8.1] A store of any value to MFC_MSSync requests a synchronization.
    pub(super) fn store_bits(self) -> u64 {
        match self {
            Self::MultisourceSync => u64::MAX,
            Self::Privileged => SPU_PRIV_CNTL_LE,
            Self::StorageLimit => u64::from(u32::MAX),
        }
    }
}

/// The control state that an area holds. lv1's reset leaves the default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ControlState {
    /// The word of `SPU_PrivCntl`.
    pub(super) privileged: u64,
    /// The last request of `MFC_MSSync`, or `None` before the first one.
    /// The request tracks each queued transfer with a sequence number below
    /// this one.
    pub(super) sync: Option<u64>,
}

impl Runtime {
    /// The offset of the first byte past the storage limit of the SPU
    /// `unit`.
    pub(super) fn spu_storage_end(&self, unit: UnitId) -> u64 {
        let unit = self.registry.get(unit);
        unit.and_then(|unit| unit.local_storage_limit())
            .map_or(SPU_LS_SIZE as u64, |limit| u64::from(limit) + 1)
    }

    /// Whether the state of `area` permits a store of `value` to
    /// `register`.
    ///
    /// [SPU-ISA p:31 s:3] the limit must not change while the SPU runs.
    pub(super) fn check_spu_control_store(
        &self,
        area: &SpuArea,
        register: ControlRegister,
        value: u64,
    ) -> Result<(), SpuAreaRefusal> {
        if register != ControlRegister::StorageLimit {
            return Ok(());
        }
        let limit = u32::try_from(value)
            .map_err(|_| SpuAreaRefusal::StoreBits(value & !u64::from(u32::MAX)))?;
        if !is_local_store_limit(limit) {
            return Err(SpuAreaRefusal::StorageLimitValue(limit));
        }
        let stopped = self.unit_stop_registers(area.unit).is_some()
            && !self.held_inputs.spu_stops_after(area.unit, self.time);
        if stopped && self.mfc_queue_empty(area) {
            Ok(())
        } else {
            Err(SpuAreaRefusal::StorageLimitInUse)
        }
    }

    /// The word of `register` of `area` and the bits of it that a source
    /// gives, or `None` for a unit with no storage limit.
    ///
    /// [CBEA p:105 s:8.8.1] A load of MFC_MSSync gives the status of the last request.
    pub(super) fn spu_control_word(
        &self,
        area: &SpuArea,
        register: ControlRegister,
    ) -> Option<(u64, u64)> {
        Some(match register {
            ControlRegister::Privileged => (area.control.privileged, u64::MAX),
            ControlRegister::StorageLimit => {
                let limit = self.registry.get(area.unit)?.local_storage_limit()?;
                (u64::from(limit), u64::MAX)
            }
            ControlRegister::MultisourceSync => match area.control.sync {
                // No source gives the status before the first request.
                None => (0, u64::from(!MFC_MSSYNC_S)),
                Some(end) => {
                    let (_, oldest) = self.mfc_transfer_view(area.unit);
                    let tracked = oldest.is_some_and(|oldest| oldest < end);
                    let status = if tracked { MFC_MSSYNC_S } else { 0 };
                    (u64::from(status), u64::from(u32::MAX))
                }
            },
        })
    }

    /// Lands the checked store of `value` to `register` of `spu`.
    ///
    /// A request of `MFC_MSSync` tracks each transfer that is in the queue
    /// at the commit of the store. A list element that the MFC has not
    /// issued is no such transfer, so a list that waits does not keep S at 1.
    ///
    /// [CBE-Handbook p:360 s:12.5] A context save suspends the MFC queues, polls MFC_MSSync until it is 0, and then saves the commands that the queues still hold.
    ///
    /// # Errors
    ///
    /// Returns the refusal of a unit that takes no storage limit.
    pub(super) fn land_spu_control_store(
        &mut self,
        spu: u64,
        register: ControlRegister,
        value: u64,
    ) -> Result<(), ProblemStateError> {
        let Some(unit) = self.spu_areas.0.get(&spu).map(|area| area.unit) else {
            return Err(ProblemStateError::UnknownUnit);
        };
        if register == ControlRegister::StorageLimit {
            // A kept step stored under the old limit, and a read of those
            // bytes after the change wraps at the new limit.
            self.show_spu_stores(spu, unit);
        }
        let next_transfer = self.mfc_transfer_view(unit).0;
        let Some(area) = self.spu_areas.0.get_mut(&spu) else {
            return Err(ProblemStateError::UnknownUnit);
        };
        match register {
            ControlRegister::MultisourceSync => area.control.sync = Some(next_transfer),
            ControlRegister::Privileged => area.control.privileged = value,
            ControlRegister::StorageLimit => self
                .registry
                .unit_mut(unit)?
                .set_local_storage_limit(value as u32)?,
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/spu/spu_control_tests.rs"]
mod tests;
