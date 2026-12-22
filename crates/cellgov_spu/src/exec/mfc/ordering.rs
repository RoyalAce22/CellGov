//! MFC ordering and storage-control commands: the barriers, putqlluc,
//! and the SL1 commands.

use crate::state::SpuState;
use cellgov_dma::{DmaDirection, DmaRequest, MfcCommandClass, MfcCommandError, MfcOrdering};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu;
use cellgov_ps3_abi::hw::spu::MfcTagId;
use cellgov_sync::RESERVATION_LINE_BYTES;

use super::command::queue_invalid;
use super::transfer::{atomic_line, checked_transfer, enqueue, local_store_transfer, queued_tag};
use crate::exec::outcome::SpuStepOutcome;
use crate::exec::storage::MainStorage;

/// Queues an ordering command, which holds a slot without moving bytes.
///
/// [CBEA p:72 s:7.9.3] the barrier command is not tag-specific, and its tag says when it is complete.
/// [CBEA p:308 s:Appendix D Table D-4] the barrier does not order the immediate atomic commands.
pub(super) fn issue_ordering_command(
    cmd: u32,
    ordering: MfcOrdering,
    state: &mut SpuState,
    unit_id: UnitId,
) -> SpuStepOutcome {
    let tag = match queued_tag(cmd, state, unit_id) {
        Ok(tag) => tag,
        Err(queued) => return queued,
    };
    let request = ordered_empty_command(cmd, tag, ordering, unit_id);
    enqueue(state, request, Some(Vec::new()))
}

/// Queues a line write behind a fence for its tag group.
///
/// The command reads its line at completion.
///
/// [CBEA p:68 s:7.8.4] putqlluc is putlluc placed in the command queue; it creates a tag-specific fence and completes through its tag group.
/// [CBEA p:131 s:9.4] MFC_RdAtomicStat gives no status for the queued putqlluc.
///
/// After the tag check, [`atomic_line`] checks the address and storage attributes.
/// A refusal preserves the line and its reservation.
///
/// [CBEA p:66 s:7.8] a putqlluc on caching-inhibited storage is undefined, and it can raise a class 1 MFC interrupt.
///
/// Facts: `hw.spu.atomic_refusal.queued_label`, `hw.spu.atomic_refusal.queued_label_dar`, `hw.spu.atomic_refusal.read_only`, `hw.spu.atomic_refusal.read_only_dar`.
pub(super) fn issue_queued_lock_line(
    cmd: u32,
    ea: u64,
    line_lsa: u32,
    state: &mut SpuState,
    unit_id: UnitId,
    storage: &dyn MainStorage,
) -> SpuStepOutcome {
    let tag = match queued_tag(cmd, state, unit_id) {
        Ok(tag) => tag,
        Err(queued) => return queued,
    };
    let line = match atomic_line(cmd, ea, state, unit_id, storage) {
        Ok(line) => line,
        Err(queued) => return queued,
    };
    let main = ByteRange::new(GuestAddr::new(line.addr()), RESERVATION_LINE_BYTES)
        .expect("valid EA range");
    let local = ByteRange::new(GuestAddr::new(u64::from(line_lsa)), RESERVATION_LINE_BYTES)
        .expect("valid LS range");
    // [CBE-Handbook p:479 s:18.6.4] a matching putllc, putlluc or putqlluc resets the SPE's reservation, and raises no lock-line reservation lost event.
    state.drop_reservation_on(line);
    let request = local_store_transfer(DmaDirection::Put, local, main, unit_id)
        .with_tag_id(tag)
        .with_ordering(MfcOrdering::Fence)
        .with_command_word(cmd);
    enqueue(state, request, None)
}

/// Queues an SL1 storage control command as a tag-specific barrier.
///
/// With `zero`, the command writes zeros over whole data blocks. The
/// blocks start at the block that holds the address, and their count is
/// the size divided by the block size, rounded down. Otherwise it moves
/// no bytes: CellGov's main storage has no cache for a store or flush to
/// write back.
///
/// [CBEA p:62 s:7.7] the storage control commands affect the bytes the transfer size names, and each creates a tag-specific barrier.
/// [CBEA p:64 s:7.7.3] The architecture describes clearing the block containing the effective address.
/// Captures show that a size below one block leaves it intact.
///
/// Facts: `topic:hw.spu.storage_control`.
pub(super) fn issue_storage_control(
    cmd: u32,
    zero: bool,
    state: &mut SpuState,
    unit_id: UnitId,
) -> SpuStepOutcome {
    let tag = match checked_transfer(cmd, MfcCommandClass::StorageControl, state, unit_id) {
        Ok(tag) => tag,
        Err(queued) => return queued,
    };
    let c = &state.channels;
    let ea = (u64::from(c.mfc_eah) << 32) | u64::from(c.mfc_eal);
    let block = spu::MFC_SL1_DATA_BLOCK_BYTES;
    let size = if zero {
        u64::from(c.mfc_size) & !(block - 1)
    } else {
        0
    };
    let start = ea & !(block - 1);
    let end = start.checked_add(size);
    // A block past 2^64 names no segment.
    let Some(blocks) = end.and_then(|end| ByteRange::new(GuestAddr::new(start), end - start))
    else {
        return queue_invalid(cmd, MfcCommandError::DataSegment { ea }, state, unit_id);
    };
    // The payload supplies zeros without a local-store read. The transfer
    // record uses local-store address 0 because the command has no source.
    let none = ByteRange::new(GuestAddr::new(0), blocks.length()).expect("valid LS range");
    let request = DmaRequest::new(DmaDirection::Put, none, blocks, unit_id)
        .expect("matching sizes")
        .with_tag_id(tag)
        .with_ordering(MfcOrdering::TagBarrier)
        .with_command_word(cmd);
    enqueue(state, request, Some(vec![0; blocks.length() as usize]))
}

/// The command holds its slot and tag group until completion.
pub(super) fn ordered_empty_command(
    cmd: u32,
    tag: MfcTagId,
    ordering: MfcOrdering,
    unit_id: UnitId,
) -> DmaRequest {
    let none = ByteRange::new(GuestAddr::new(0), 0).expect("an empty range");
    DmaRequest::new(DmaDirection::Put, none, none, unit_id)
        .expect("matching sizes")
        .with_tag_id(tag)
        .with_ordering(ordering)
        .with_command_word(cmd)
}

#[cfg(test)]
#[path = "tests/mfc_inhibited_putqlluc_tests.rs"]
mod mfc_inhibited_putqlluc_tests;

#[cfg(test)]
#[path = "tests/mfc_ordering_form_tests.rs"]
mod mfc_ordering_form_tests;

#[cfg(test)]
#[path = "tests/mfc_storage_control_tests.rs"]
mod mfc_storage_control_tests;
