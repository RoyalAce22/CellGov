//! The privilege 1 registers of the physical SPUs of a kernel run.
//!
//! No page of the kernel reaches these registers. lv1 accesses them for
//! the kernel's SPE hypercalls, so the runtime's memory holds a window at
//! each register that a source gives:
//! - A handler reads the interrupt status of a class, or `MFC_DSISR`, at
//!   the register's real address.
//! - A handler clears status bits with a store to that address. The
//!   runtime applies the clear after the store lands.
//! - The memory holds no bytes at any other register, and at none after
//!   lv1 took the SPU back. A handler that finds no bytes refuses the
//!   call.
//!
//! `MFC_CER`, `MFC_DSIPR`, `MFC_DAR` and `MFC_LSCRR` have no window. They
//! describe the MFC command of an error, of a translation fault or of a
//! local storage address compare. lv1's reset writes none of them, and no
//! source gives their words before the first such event.
//!
//! Facts: `topic:hw.spu.privilege_1`, `topic:hw.spu.area_reset`.

use cellgov_effects::Effect;
use cellgov_mem::{ByteRange, MemError};
use cellgov_ps3_abi::hw::spu_privilege_1::{INT_STAT_OFFSETS, MFC_DSISR_OFFSET};
use cellgov_ps3_abi::lv2::spu::raw_spu;
use cellgov_sync::MailboxId;

use super::spaces::AddressSpaceId;
use super::spu_area::{word_of, SpuArea};
use super::Runtime;

/// The label of each window of a privilege 1 area.
pub const SPU_PRIVILEGE_1_LABEL: &str = "spu_privilege_1";

/// The parts of a privilege 1 area that the model answers, as offset and
/// size, in order of offset: the three interrupt status registers, then
/// `MFC_DSISR`.
///
/// Before [`Runtime::open_spu_area`], the caller gives the memory a reserved
/// region at each part.
pub const SPU_PRIVILEGE_1_WINDOWS: [(u64, u64); 2] = [
    (INT_STAT_OFFSETS[0], 8 * INT_STAT_OFFSETS.len() as u64),
    (MFC_DSISR_OFFSET, 8),
];

/// The class whose status holds the mailbox threshold interrupt.
const APPLICATION: usize = raw_spu::CLASS_APPLICATION as usize;

/// The interrupt status register of each class of an SPU that does not
/// run.
///
/// lv1's reset clears each register, so the only bit that such an SPU sets
/// is the mailbox threshold bit of class 2.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct InterruptStatus(pub(super) [u64; INT_STAT_OFFSETS.len()]);

impl InterruptStatus {
    /// Sets the mailbox threshold bit while the inbound mailbox is empty.
    /// The bit then stays set until a store clears it.
    ///
    /// [CBEA p:268 s:21.5.3] The bit is set when the inbound mailbox holds less than the threshold.
    /// [CBEA p:269 s:21.5.3] The condition is a level, so it sets the bit again after a clear.
    /// [CBE-Handbook p:279 s:9.8.1] The threshold interrupt comes when the number of messages drops from 1 to 0.
    fn sample_mailbox(&mut self, empty: bool) {
        if empty {
            self.0[APPLICATION] |= raw_spu::INT_STAT_MAILBOX_THRESHOLD;
        }
    }

    /// Clears the bits that a store of `value` to the register of `class`
    /// sets.
    ///
    /// [CBEA p:273 s:21.7] A 1 clears its status bit, and a 0 leaves it.
    fn clear(&mut self, class: usize, value: u64) {
        self.0[class] &= !value;
    }
}

impl SpuArea {
    /// The word of each register that a window shows, by real address.
    ///
    /// lv1's reset stores 0 to `MFC_DSISR`, and no MFC command of the SPU
    /// fails after it.
    fn privilege_1_words(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        INT_STAT_OFFSETS
            .into_iter()
            .zip(self.interrupts.0)
            .chain([(MFC_DSISR_OFFSET, 0)])
            .map(|(offset, word)| (self.at.privilege_1 + offset, word))
    }

    /// The class of the interrupt status register that `range` covers
    /// exactly.
    fn status_class_at(&self, range: ByteRange) -> Option<usize> {
        let offset = range.start().raw().checked_sub(self.at.privilege_1)?;
        let class = INT_STAT_OFFSETS.iter().position(|&at| at == offset)?;
        (range.length() == 8).then_some(class)
    }

    /// Whether `range` starts in a window of the privilege 1 area.
    fn holds_privilege_1(&self, range: ByteRange) -> bool {
        let Some(offset) = range.start().raw().checked_sub(self.at.privilege_1) else {
            return false;
        };
        SPU_PRIVILEGE_1_WINDOWS
            .iter()
            .any(|&(at, len)| (at..at + len).contains(&offset))
    }
}

impl Runtime {
    /// Maps the windows of the privilege 1 area at `base`.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the first window that the memory holds no
    /// reserved region for. The windows before it stay mapped.
    pub(super) fn map_spu_privilege_1(&mut self, base: u64) -> Result<(), MemError> {
        SPU_PRIVILEGE_1_WINDOWS
            .into_iter()
            .try_for_each(|(offset, len)| {
                let at = base.saturating_add(offset);
                self.memory
                    .map_window(at, len as usize, SPU_PRIVILEGE_1_LABEL)
            })
    }

    /// Unmaps the privilege 1 windows of `spu` after lv1 took the SPU back.
    ///
    /// The model does not repeat lv1's reset, so it gives no word.
    pub(super) fn unmap_spu_privilege_1(&mut self, spu: u64) {
        let Some(base) = self.spu_areas.0.get(&spu).map(|area| area.at.privilege_1) else {
            return;
        };
        for (offset, _) in SPU_PRIVILEGE_1_WINDOWS {
            if let Err(err) = self.memory.unmap_window(base + offset) {
                self.lv2_host.log_invariant_break(
                    "runtime.spu_privilege_1_window_missing",
                    format_args!("physical SPU {spu} has no window at 0x{offset:x}: {err}"),
                );
            }
        }
    }

    /// Samples the interrupt lines of `spu`, and gives the word of each
    /// privilege 1 register by real address.
    pub(super) fn sample_spu_privilege_1(&mut self, spu: u64) -> Vec<(u64, u64)> {
        let Some(area) = self.spu_areas.0.get_mut(&spu) else {
            return Vec::new();
        };
        let inbound = self.mailbox_registry.get(MailboxId::new(area.unit.raw()));
        area.interrupts
            .sample_mailbox(inbound.is_some_and(|mailbox| mailbox.is_empty()));
        area.privilege_1_words().collect()
    }

    /// Applies the stores of a hypervisor answer to the interrupt status
    /// registers of the SPUs, after the stores landed in `space`.
    ///
    /// A store that starts in a window and is not one whole status register
    /// changes no state. The runtime logs it as a broken invariant.
    pub(super) fn route_spu_privilege_1_stores(
        &mut self,
        space: AddressSpaceId,
        effects: &[Effect],
    ) {
        if self.spu_areas.0.is_empty() || space != AddressSpaceId::BOOT {
            return;
        }
        for effect in effects {
            let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
                continue;
            };
            let holder = self.spu_areas.0.iter_mut();
            let Some((&spu, area)) = holder
                .into_iter()
                .find(|(_, area)| area.holds_privilege_1(*range))
            else {
                continue;
            };
            match area.status_class_at(*range) {
                Some(class) => area.interrupts.clear(class, word_of(bytes.bytes())),
                None => self.lv2_host.log_invariant_break(
                    "runtime.spu_privilege_1_store_refused",
                    format_args!("physical SPU {spu} takes no hypervisor store at {range:?}"),
                ),
            }
            self.project_spu_area(spu);
        }
    }
}

#[cfg(test)]
#[path = "tests/spu_privilege_1_tests.rs"]
mod tests;
