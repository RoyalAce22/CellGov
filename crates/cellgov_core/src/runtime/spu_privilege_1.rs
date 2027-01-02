//! The privilege 1 registers of the physical SPUs of a kernel run.
//!
//! No page of the kernel reaches these registers. lv1 accesses them for
//! the kernel's SPE hypercalls, so the runtime's memory holds a window at
//! each register that a source gives:
//! - A handler reads the interrupt status of a class, or `MFC_DSISR`, at
//!   the register's real address.
//! - A handler clears status bits, or replaces `MFC_DSISR`, with a store
//!   to that address. The runtime applies the store after it lands.
//! - The memory holds no bytes at any other register. A handler that needs
//!   the word of such a register for its answer refuses the call. A handler
//!   that copies the register to the shadow page answers the call, and marks
//!   the copy as bytes that no source gives.
//!
//! `MFC_DAR` has a window from the first MFC command of the SPU. No source
//! gives the word before that command. After it, the window shows the word
//! that [`cellgov_exec::last_translated_address`] gives for the last transfer
//! or list element. After an atomic command, it shows the first address of
//! the line.
//!
//! `MFC_CER`, `MFC_DSIPR` and `MFC_LSCRR` have no window. They describe the
//! MFC command of an error, of a translation fault or of a local storage
//! address compare. lv1's reset writes none of them, and no source gives
//! their words before the first such event.
//!
//! Facts: `topic:hw.spu.privilege_1`, `topic:hw.spu.area_reset`.

use cellgov_effects::Effect;
use cellgov_mem::{ByteRange, GuestAddr, MemError};
use cellgov_ps3_abi::hw::spu_privilege_1::{
    INT_CLASS_TRANSLATION, INT_STAT_MFC_DATA_STORAGE, INT_STAT_OFFSETS, MFC_DAR_OFFSET,
    MFC_DSISR_OFFSET,
};
use cellgov_ps3_abi::lv2::spu::raw_spu;
use cellgov_sync::MailboxId;

use super::spaces::AddressSpaceId;
use super::spu_area::{word_of, SpuArea};
use super::spu_channels::OutboundMailbox;
use super::Runtime;

/// The label of each window of a privilege 1 area.
pub const SPU_PRIVILEGE_1_LABEL: &str = "spu_privilege_1";

/// The parts of a privilege 1 area that the model answers, as offset and
/// size, in order of offset: the three interrupt status registers, then
/// `MFC_DSISR`, then `MFC_DAR`.
///
/// Before [`Runtime::open_spu_area`], the caller gives the memory a reserved
/// region at each part. The part of `MFC_DAR` stays reserved until the first
/// MFC command of the SPU.
pub const SPU_PRIVILEGE_1_WINDOWS: [(u64, u64); 3] = [
    (INT_STAT_OFFSETS[0], 8 * INT_STAT_OFFSETS.len() as u64),
    (MFC_DSISR_OFFSET, 8),
    (MFC_DAR_OFFSET, 8),
];

/// The class whose status holds the mailbox threshold interrupt.
const APPLICATION: usize = raw_spu::CLASS_APPLICATION as usize;

/// The interrupt status register of each class of an SPU.
///
/// lv1's reset clears each register. After it, the model sets only these
/// bits:
/// - the mailbox threshold bit of class 2;
/// - the mailbox bit of class 2, when the SPU writes its outbound
///   interrupt mailbox;
/// - the data storage bit of class 1, when lv1 stores a bit to
///   `MFC_DSISR`;
/// - the bit of each stop of the SPU, in class 0 or class 2.
///
/// The tag-group bit T of class 2 stays 0, because the area takes no store
/// that requests a query in `Prxy_QueryType`.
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

    /// Sets the mailbox bit while the outbound interrupt mailbox holds a
    /// message. The bit then stays set until a store clears it.
    ///
    /// [CBEA p:268 s:21.5.3] The bit is set whenever the channel count is below its maximum.
    /// [CBEA p:269 s:21.5.3] The condition is a level, so it sets the bit again after a clear.
    fn sample_outbound_interrupt_mailbox(&mut self, holds: bool) {
        if holds {
            self.0[APPLICATION] |= raw_spu::INT_STAT_MAILBOX;
        }
    }

    /// Sets the data storage bit while a bit of `mfc_dsisr` is 1. The bit
    /// then stays set until a store clears it.
    ///
    /// [CBEA p:266 s:21.5.2] A bit of `MFC_DSISR` that is 1 sets MF. Software clears `MFC_DSISR` before it resets MF.
    /// [CBEA p:267 s:21.5.2] The condition is a level, so it sets the bit again after a clear.
    fn sample_data_storage(&mut self, mfc_dsisr: u64) {
        if mfc_dsisr != 0 {
            self.0[INT_CLASS_TRANSLATION] |= INT_STAT_MFC_DATA_STORAGE;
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

/// A register that takes a store of the hypervisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Register {
    /// The interrupt status register of a class.
    InterruptStatus(usize),
    /// `MFC_DSISR`.
    MfcDsisr,
}

impl SpuArea {
    /// The word of each register that a window shows, by real address.
    fn privilege_1_words(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        INT_STAT_OFFSETS
            .into_iter()
            .zip(self.interrupts.0)
            .chain([(MFC_DSISR_OFFSET, self.mfc_dsisr)])
            .chain(self.mfc_dar.map(|ea| (MFC_DAR_OFFSET, ea)))
            .map(|(offset, word)| (self.at.privilege_1 + offset, word))
    }

    /// The register that `range` covers exactly and that takes a store of the
    /// hypervisor. No handler stores to `MFC_DAR`.
    fn privilege_1_register_at(&self, range: ByteRange) -> Option<Register> {
        if range.length() != 8 {
            return None;
        }
        let offset = range.start().raw().checked_sub(self.at.privilege_1)?;
        if offset == MFC_DSISR_OFFSET {
            return Some(Register::MfcDsisr);
        }
        let class = INT_STAT_OFFSETS.iter().position(|&at| at == offset)?;
        Some(Register::InterruptStatus(class))
    }

    /// Lands a store of `value` to `register`.
    ///
    /// [CBEA p:220 s:15.5] `MFC_DSISR` takes loads and stores.
    fn store_privilege_1(&mut self, register: Register, value: u64) {
        match register {
            Register::InterruptStatus(class) => self.interrupts.clear(class, value),
            Register::MfcDsisr => self.mfc_dsisr = value,
        }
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
    /// Maps the windows of the privilege 1 area at `base`, apart from the one
    /// of `MFC_DAR`; see [`Self::map_shown_mfc_dar`].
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
            })?;
        // The map above proves that the memory holds the reserved region.
        self.memory
            .unmap_window(base.saturating_add(MFC_DAR_OFFSET))
    }

    /// Maps the window of `MFC_DAR` of `spu` when the area holds the word of
    /// the register for the first time. The runtime logs a refusal as a broken
    /// invariant.
    pub(super) fn map_shown_mfc_dar(&mut self, spu: u64) {
        let area = self.spu_areas.0.get(&spu);
        let Some(area) = area.filter(|area| area.mfc_dar.is_some()) else {
            return;
        };
        let at = area.at.privilege_1.saturating_add(MFC_DAR_OFFSET);
        let window = ByteRange::new(GuestAddr::new(at), 8);
        if window.is_some_and(|window| self.memory.read(window).is_some()) {
            return;
        }
        if let Err(err) = self.memory.map_window(at, 8, SPU_PRIVILEGE_1_LABEL) {
            self.lv2_host.log_invariant_break(
                "runtime.spu_mfc_dar_unmapped",
                format_args!("MFC_DAR of physical SPU {spu} has no reserved region: {err}"),
            );
        }
    }

    /// Repeats the stores of lv1's take-back reset to the interrupt status
    /// registers and `MFC_DSISR` of `spu`.
    ///
    /// The store to `MFC_DSISR` comes after the clear of class 1. So an old
    /// bit of `MFC_DSISR` sets MF of class 1 again, and MF stays set.
    ///
    /// Facts: `hw.spu.area_reset.take_back_interrupt_status`.
    pub(super) fn reset_spu_privilege_1(&mut self, spu: u64) {
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            for class in 0..INT_STAT_OFFSETS.len() {
                area.store_privilege_1(Register::InterruptStatus(class), u64::MAX);
            }
        }
        self.sample_spu_privilege_1(spu);
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            area.store_privilege_1(Register::MfcDsisr, 0);
        }
    }

    /// Samples the interrupt lines of `spu`, and gives the word of each
    /// privilege 1 register by real address.
    pub(super) fn sample_spu_privilege_1(&mut self, spu: u64) -> Vec<(u64, u64)> {
        let Some(unit) = self.spu_areas.0.get(&spu).map(|area| area.unit) else {
            return Vec::new();
        };
        let inbound = self.mailbox_registry.get(MailboxId::new(unit.raw()));
        let empty = inbound.is_some_and(|mailbox| mailbox.is_empty())
            && !self.held_inputs.hides_empty_mailbox(unit);
        let message = self.spu_outbound_message(unit, OutboundMailbox::Interrupt);
        let Some(area) = self.spu_areas.0.get_mut(&spu) else {
            return Vec::new();
        };
        area.interrupts.sample_mailbox(empty);
        area.interrupts
            .sample_outbound_interrupt_mailbox(message.is_some());
        area.interrupts.sample_data_storage(area.mfc_dsisr);
        area.privilege_1_words().collect()
    }

    /// Applies the stores of a hypervisor answer to the privilege 1
    /// registers of the SPUs, after the stores landed in `space`.
    ///
    /// A store that starts in a window and is not one whole register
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
            match area.privilege_1_register_at(*range) {
                Some(register) => area.store_privilege_1(register, word_of(bytes.bytes())),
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
#[path = "tests/spu/spu_privilege_1_tests.rs"]
pub(super) mod tests;
