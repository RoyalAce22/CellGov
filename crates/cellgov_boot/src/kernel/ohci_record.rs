//! The walk record of a companion controller's register file, and the
//! expiry that forgets the walk when the memory that it read changes.
//!
//! The record holds the real address ranges that a walk of the periodic
//! schedule read: the interrupt table and the 16 bytes of each ED that the
//! walk reached. The known 0s of [`WALKED_SOURCES`] rest on those bytes.

use std::collections::BTreeSet;

use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, OwnedBytes, RegisterChange, RegisterExpiry, RegisterWord,
};
use cellgov_ps3_abi::hw::ohci::{
    HC_INTERRUPT_MIE, HC_INTERRUPT_SO, HC_INTERRUPT_UE, HC_INTERRUPT_WDH, OHCI_CONTROLLERS,
};

use super::{ENABLE, OWNED, RECORD, RECORD_SLOTS, SLOT_WORDS, STATUS, WORDS};

#[cfg(test)]
#[path = "tests/ohci/ohci_record_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_record_master_enable_tests.rs"]
mod master_enable_tests;

/// The HcInterruptStatus bits that are known 0 only while the walked
/// schedule stays idle: SchedulingOverrun, WritebackDoneHead and
/// UnrecoverableError.
pub(super) const WALKED_SOURCES: u32 = HC_INTERRUPT_SO | HC_INTERRUPT_WDH | HC_INTERRUPT_UE;

/// The expiry of each controller of [`OHCI_CONTROLLERS`], in the order of
/// the table.
const EXPIRIES: [RegisterExpiry; OHCI_CONTROLLERS.len()] = [expire_walk::<0>, expire_walk::<1>];

/// The expiry of the companion controller of device `device` of bus `bus`
/// at `firmware`, or `None` when no controller of [`OHCI_CONTROLLERS`] is
/// that device.
///
/// It is the entry of [`EXPIRIES`] at the index of that controller, so it
/// reads the DMA windows of that device only.
pub(super) fn expiry_of(firmware: &str, bus: u64, device: u64) -> Option<RegisterExpiry> {
    OHCI_CONTROLLERS
        .iter()
        .zip(EXPIRIES)
        .find_map(|(c, expiry)| {
            ((c.firmware, c.bus, c.device) == (firmware, bus, device)).then_some(expiry)
        })
}

/// The ranges of real addresses that the walk record holds, in the order
/// of their start.
fn recorded(words: &[RegisterWord; WORDS]) -> impl Iterator<Item = ByteRange> + '_ {
    words[RECORD..OWNED]
        .as_chunks::<SLOT_WORDS>()
        .0
        .iter()
        .map(|slot| {
            let start = (u64::from(slot[0].value) << 32) | u64::from(slot[1].value);
            (start, u64::from(slot[2].value))
        })
        .take_while(|&(_, length)| length != 0)
        .filter_map(|(start, length)| ByteRange::new(GuestAddr::new(start), length))
}

/// Whether the walk record holds a range. A walk always reads the
/// interrupt table, so the record holds a range exactly while a walk holds.
pub(super) fn holds_walk(words: &[RegisterWord; WORDS]) -> bool {
    recorded(words).next().is_some()
}

/// Empties each slot of the walk record.
pub(super) fn clear_record(words: &mut [RegisterWord; WORDS]) {
    words[RECORD..OWNED].fill(RegisterWord::known(0));
}

/// Adds the 4 bytes at each real address of `read` to the walk record.
/// The record joins the ranges that overlap or touch.
///
/// Returns `false` and leaves the words unchanged when the record would
/// then hold more ranges than [`RECORD_SLOTS`].
pub(super) fn record_walk(words: &mut [RegisterWord; WORDS], read: &BTreeSet<u64>) -> bool {
    let mut ranges: Vec<(u64, u64)> = recorded(words)
        .map(|r| (r.start().raw(), r.end().raw()))
        .chain(read.iter().map(|&real| (real, real.saturating_add(4))))
        .collect();
    ranges.sort_unstable();
    let mut joined: Vec<(u64, u64)> = Vec::new();
    for (start, end) in ranges {
        match joined.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => joined.push((start, end)),
        }
    }
    if joined.len() > RECORD_SLOTS {
        return false;
    }
    let mut slots = Vec::with_capacity(joined.len());
    for (start, end) in joined {
        let Ok(length) = u32::try_from(end - start) else {
            return false;
        };
        slots.push((start, length));
    }
    clear_record(words);
    for (slot, (start, length)) in words[RECORD..OWNED]
        .as_chunks_mut::<SLOT_WORDS>()
        .0
        .iter_mut()
        .zip(slots)
    {
        // Each half of the start fills one word.
        slot[0] = RegisterWord::known((start >> 32) as u32);
        slot[1] = RegisterWord::known(start as u32);
        slot[2] = RegisterWord::known(length);
    }
    true
}

/// Runs [`forget_walk`] when an earlier write of the batch in `dma` writes
/// a recorded byte.
///
/// The check of a batch runs [`expire_walk`] for each write before the
/// store, so the record that the rule reads already holds. This check also
/// covers the earlier writes of the batch, in the view.
pub(super) fn expire_record(words: &mut [RegisterWord; WORDS], dma: DmaView<'_>) {
    if recorded(words).any(|range| dma.written_earlier(range)) {
        forget_walk(words);
    }
}

/// The expiry of the register file of the controller at index `C` of
/// [`OHCI_CONTROLLERS`]. It runs [`forget_walk`] when the walk record
/// holds a range and one of these holds:
/// - a write of `change` writes a recorded byte. The memory also gives
///   the bytes that another device starts to own as a write;
/// - the hypervisor changed the DMA windows of the controller's device,
///   so a bus address that the walk read can map to other memory.
///
/// A write to a byte that the walk did not read keeps the walk. The walk
/// read each word that decides what the controller does with an idle ED,
/// so such a write cannot change what the controller does.
///
/// The memory runs the expiry in the commit that makes the change, so a
/// load of HcInterruptStatus never gets a bit that the record no longer
/// supports. The expiry changes no file of another length.
///
/// The expiry returns `false` when it forgets the walk while both of these
/// hold:
/// - MasterInterruptEnable is not a known 0;
/// - the enable bit of one source of [`WALKED_SOURCES`] is not a known 0.
///
/// That source can then interrupt with no later load or store, and the
/// model does not deliver the interrupt. So the memory refuses the change.
/// With MasterInterruptEnable a known 0, a later store that sets it hides
/// no interrupt: the line of the file ([`super::request`]) reads the
/// unknown status bits.
///
/// The expiry also returns `false`, and changes no word, when the
/// hypervisor changes the DMA windows of the controller's device while the
/// owned-range words name an HCCA and the functional state is not a known
/// USBRESET or USBSUSPEND ([`super::processes_no_list`]). The change can
/// make HcHCCA map to other memory, which the running controller then
/// writes each frame. The memory never moves the owned bytes, so the run
/// cannot follow them.
///
/// [OHCI p:113 s:7.1.4] A set status bit generates an interrupt when its enable bit and MIE are set.
/// [OHCI p:115 s:7.1.5] MIE is the master enable of the interrupts that the other enable bits select.
/// [OHCI p:35 s:4.4.2.2] At each frame the controller writes HccaFrameNumber before it reads an ED.
fn expire_walk<const C: usize>(words: &mut [RegisterWord], change: &RegisterChange<'_>) -> bool {
    let Ok(words) = <&mut [RegisterWord; WORDS]>::try_from(words) else {
        return true;
    };
    let controller = const { OHCI_CONTROLLERS[C] };
    let remapped = change
        .remapped
        .contains(&(controller.bus, controller.device));
    let owns_hcca = super::owned(&words[..]) != OwnedBytes::Nothing;
    if remapped && owns_hcca && !super::processes_no_list(words) {
        return false;
    }
    let rests =
        recorded(words).any(|range| remapped || change.written.iter().any(|w| w.overlaps(range)));
    if !rests {
        return true;
    }
    forget_walk(words);
    let enables = words[ENABLE];
    let disabled = |bits: u32| enables.known & !enables.value & bits == bits;
    disabled(HC_INTERRUPT_MIE) || disabled(WALKED_SOURCES)
}

/// Clears the known status of [`WALKED_SOURCES`], makes HcFmNumber unknown
/// and empties the walk record. The controller's functional state stays the
/// same.
///
/// The known zeros depend on an idle periodic schedule. If a guest write or a DMA
/// remap changes the bytes that the walk read, the controller can raise an interrupt
/// before the next store. The model does not repeat the walk after expiry.
/// An unrecoverable error can also stop the controller, and HcFmNumber with it.
///
/// [OHCI p:114 s:7.1.4] HC should not proceed with any processing or signaling before the system error that set UE has been corrected.
/// [OHCI p:114 s:7.1.4] WDH is set after HC writes HcDoneHead to HccaDoneHead, SO when the schedule of a frame overruns, and UE when HC detects a system error not related to USB.
fn forget_walk(words: &mut [RegisterWord; WORDS]) {
    let status = words[STATUS];
    words[STATUS] = RegisterWord {
        value: status.value & !WALKED_SOURCES,
        known: status.known & !WALKED_SOURCES,
    };
    super::frame::lose_frame_number(words);
    clear_record(words);
}
