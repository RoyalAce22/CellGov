//! The walk record of a companion controller's register file, and the
//! expiry that forgets the walk when the memory that it read changes.
//!
//! The record holds the real address ranges that a walk of the periodic
//! schedule read: the interrupt table and the 16 bytes of each ED that the
//! walk reached. The known 0s of [`WALKED_SOURCES`] rest on those bytes.

use std::collections::BTreeSet;

use cellgov_mem::{ByteRange, DmaView, GuestAddr, RegisterChange, RegisterExpiry, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    HC_INTERRUPT_SO, HC_INTERRUPT_UE, HC_INTERRUPT_WDH, OHCI_CONTROLLERS,
};

use super::{ENABLE, OWNED, RECORD, RECORD_SLOTS, SLOT_WORDS, STATUS, WORDS};

#[cfg(test)]
#[path = "tests/ohci_record_tests.rs"]
mod tests;

/// The HcInterruptStatus bits that are known 0 only while the walked
/// schedule stays idle: SchedulingOverrun, WritebackDoneHead and
/// UnrecoverableError.
pub(super) const WALKED_SOURCES: u32 = HC_INTERRUPT_SO | HC_INTERRUPT_WDH | HC_INTERRUPT_UE;

/// The expiry of each controller of [`OHCI_CONTROLLERS`], in the order of
/// the table. The array has the length of the table, so a new controller
/// row does not compile without its own expiry.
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
        .chunks_exact(SLOT_WORDS)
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
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the HcControl start rule records its walk")
)]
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
    for (slot, (start, length)) in words[RECORD..OWNED].chunks_exact_mut(SLOT_WORDS).zip(slots) {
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
/// - a write of `change` writes a recorded byte;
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
/// The expiry returns `false` when it forgets the walk while
/// HcInterruptEnable enables, or may enable, a source of
/// [`WALKED_SOURCES`]. That source can then interrupt with no later load
/// or store, and the model does not deliver the interrupt. So the memory
/// refuses the change.
///
/// [OHCI p:113 s:7.1.4] A set status bit generates an interrupt when its enable bit and MIE are set.
fn expire_walk<const C: usize>(words: &mut [RegisterWord], change: &RegisterChange<'_>) -> bool {
    let Ok(words) = <&mut [RegisterWord; WORDS]>::try_from(words) else {
        return true;
    };
    let controller = const { OHCI_CONTROLLERS[C] };
    let remapped = change
        .remapped
        .contains(&(controller.bus, controller.device));
    let rests =
        recorded(words).any(|range| remapped || change.written.iter().any(|w| w.overlaps(range)));
    if !rests {
        return true;
    }
    forget_walk(words);
    let enables = words[ENABLE];
    enables.known & WALKED_SOURCES == WALKED_SOURCES && enables.value & WALKED_SOURCES == 0
}

/// Makes the bits of [`WALKED_SOURCES`] unknown and empties the walk
/// record. The functional state keeps its state.
///
/// The known 0s of those bits rest on a walk that found each ED of the
/// periodic schedule idle. The expiry means that a guest write or the
/// hypervisor changed the memory that the walk read. The controller can
/// then retire a TD and write the done queue back, overrun a frame on a
/// longer schedule, or fetch outside its windows and stop on a system
/// error, before the next store. So a new walk does not show that the bits
/// stayed 0, and the rule does not walk again.
///
/// [OHCI p:114 s:7.1.4] WDH is set after HC writes HcDoneHead to HccaDoneHead, SO when the schedule of a frame overruns, and UE when HC detects a system error not related to USB.
fn forget_walk(words: &mut [RegisterWord; WORDS]) {
    let status = words[STATUS];
    words[STATUS] = RegisterWord {
        value: status.value & !WALKED_SOURCES,
        known: status.known & !WALKED_SOURCES,
    };
    clear_record(words);
}
