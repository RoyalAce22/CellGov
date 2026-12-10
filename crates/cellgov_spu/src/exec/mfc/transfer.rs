//! MFC transfers: the parameter checks and the DMA requests a put or
//! a get queues.

use crate::state::SpuState;
use cellgov_dma::{
    DmaDirection, DmaRequest, MfcCommandClass, MfcCommandError, MfcOrdering, MfcParameters,
};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::YieldReason;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::ppu::CELL_EA_LIMIT;
use cellgov_ps3_abi::hw::spu::{self, MfcCmd, MfcTagId};
use cellgov_sync::ReservedLine;

use super::command::queue_invalid;
use crate::exec::outcome::SpuStepOutcome;
use crate::exec::storage::MainStorage;
use cellgov_sync::RESERVATION_LINE_BYTES;

/// Checks a transfer's latched parameters against `class`, then queues it with `ordering`.
pub(super) fn issue_transfer(
    cmd: u32,
    direction: DmaDirection,
    class: MfcCommandClass,
    ordering: MfcOrdering,
    state: &mut SpuState,
    unit_id: UnitId,
) -> SpuStepOutcome {
    let tag = match checked_transfer(cmd, class, state, unit_id) {
        Ok(tag) => tag,
        Err(queued) => return queued,
    };
    let c = &state.channels;
    let ea = (u64::from(c.mfc_eah) << 32) | u64::from(c.mfc_eal);
    let (lsa, size) = (c.mfc_lsa, c.mfc_size);
    // A range past 2^64 names no segment: the queue raises it like any
    // address past the effective-address space.
    let Some(main) = ByteRange::new(GuestAddr::new(ea), u64::from(size)) else {
        return queue_invalid(cmd, MfcCommandError::DataSegment { ea }, state, unit_id);
    };
    let local =
        ByteRange::new(GuestAddr::new(u64::from(lsa)), u64::from(size)).expect("valid LS range");
    let request = local_store_transfer(direction, local, main, unit_id);
    let request = request
        .with_tag_id(tag)
        .with_ordering(ordering)
        .with_command_word(cmd);
    enqueue(state, request, None)
}

/// Queues `request` with `payload` in one command-queue slot.
///
/// The caller checks for a free slot before it calls.
#[inline]
pub(super) fn enqueue(
    state: &mut SpuState,
    request: DmaRequest,
    payload: Option<Vec<u8>>,
) -> SpuStepOutcome {
    state.channels.cmd_queue_free -= 1;
    SpuStepOutcome::Yield {
        effects: vec![Effect::DmaEnqueue { request, payload }],
        reason: YieldReason::DmaSubmitted,
    }
}

/// A transfer between `local` in the issuer's local store and `main`.
///
/// The runtime reads a put's source and writes its destination as the
/// put's bus requests complete, front to back. It lands a get when the
/// whole get completes. A store the issuer makes to a put's source while
/// the put is in flight reaches the part the MFC has not read yet. The
/// landing of a get replaces a store to its destination. A program
/// that orders its own accesses against a transfer waits for the tag
/// group first.
///
/// [CBEA p:173 s:10.3] the local-storage access of a queued command is complete when its tag group reads complete.
/// [SPU-ISA p:253 s:13] an external device's local-storage accesses can expose the SPU's reordering of its own, and the section names how to order the two.
pub(super) fn local_store_transfer(
    direction: DmaDirection,
    local: ByteRange,
    main: ByteRange,
    unit_id: UnitId,
) -> DmaRequest {
    match direction {
        DmaDirection::Put => DmaRequest::new(direction, local, main, unit_id)
            .expect("matching sizes")
            .with_local_store_source(),
        DmaDirection::Get => {
            DmaRequest::new(direction, main, local, unit_id).expect("matching sizes")
        }
    }
}

/// Checks a transfer's latched parameters against `class` and returns its tag group.
///
/// A command the MFC refuses still retires. It joins the queue as an
/// invalid command and takes a slot. The queue suspends when it reaches
/// that command. The `Err` is that step's outcome.
///
/// [CBEA p:113 s:9.1.1] the parameters' validity is checked asynchronous to the instruction stream.
pub(super) fn checked_transfer(
    cmd: u32,
    class: MfcCommandClass,
    state: &mut SpuState,
    unit_id: UnitId,
) -> Result<MfcTagId, SpuStepOutcome> {
    if let Err(error) = cellgov_dma::validate(class, latched_parameters(state)) {
        return Err(queue_invalid(cmd, error, state, unit_id));
    }
    queued_tag(cmd, state, unit_id)
}

/// The tag group latched in MFC_TagID for the command `cmd`.
///
/// A tag with a reserved bit set queues `cmd` as an invalid command, and
/// the `Err` is that step's outcome.
#[inline]
pub(super) fn queued_tag(
    cmd: u32,
    state: &mut SpuState,
    unit_id: UnitId,
) -> Result<MfcTagId, SpuStepOutcome> {
    let raw = state.channels.mfc_tag_id;
    u8::try_from(raw)
        .ok()
        .and_then(MfcTagId::new)
        .ok_or_else(|| {
            // [CBE-Handbook p:456 s:17. SPE Channel and Related MMIO Interface sub:17.9 MFC Command Parameter Channels] A set bit above the tag field suspends MFC command queue processing
            queue_invalid(cmd, MfcCommandError::ReservedTagBits(raw), state, unit_id)
        })
}

/// The parameters the channels latched for the next command.
pub(super) fn latched_parameters(state: &SpuState) -> MfcParameters {
    let c = &state.channels;
    MfcParameters {
        lsa: c.mfc_lsa,
        eah: c.mfc_eah,
        eal: c.mfc_eal,
        size: c.mfc_size,
        tag: c.mfc_tag_id,
    }
}

/// The data-segment exception an atomic command raises for an effective
/// address past the Cell's real-address bound, if it does.
///
/// CellGov models no segment table. It treats such an address as one no
/// segment names, as the runtime's translation check does for a
/// transfer. Naming its line would also break the reservation line's
/// own bound.
/// [CBEA p:120 s:9.1.7] a segment fault suspends the queue and raises the MFC data-segment interrupt.
pub(super) fn atomic_segment_fault(ea: u64) -> Option<MfcCommandError> {
    (ea > CELL_EA_LIMIT).then_some(MfcCommandError::DataSegment { ea })
}

/// The exception the MFC raises for an atomic command at `ea`, if it
/// raises one.
///
/// The checks run in this order:
/// - An address past the real-address bound raises the data-segment
///   exception ([`atomic_segment_fault`]).
/// - A line that touches a span the MFC does not translate raises the
///   data-segment exception at the first byte of the line.
/// - A line that touches caching-inhibited storage raises a data-storage
///   fault at the first byte of the line.
/// - A command that writes the line (every one but the getllar) raises the
///   same fault for a line that touches a read-only page of the program.
///
/// [CBE-Handbook p:253 s:9.5.8] an lwarx, ldarx, stwcx. or stdcx. operand in caching-inhibited storage takes the PPE alignment interrupt.
/// [CBEA p:66 s:7.8] an atomic update command on caching-inhibited storage is undefined, and it can raise a class 1 MFC interrupt.
/// [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] an atomic access to a caching-inhibited page raises the MFC data-storage interrupt and suspends the DMA controller.
/// The `spu_rsx_label_atomic` console capture: a getllar and a putllc
/// on an RSX label word each raise the data-storage cause. MFC_DAR names
/// the word, and the word keeps its value. The
/// `spu_rsx_label_atomic_edges` capture adds a putlluc on a label word.
/// A getllar at a label line's address plus 0x14 reports MFC_DAR as the
/// line's first byte.
/// The `spu_mfc_put_forms_rodata` capture: a putllc, a putlluc and a
/// putqlluc on a line of the program's read-only data each raise the
/// data-storage cause, MFC_DAR names the line, and the line keeps its
/// value.
/// The `spu_mfc_segment_edges` capture: a getllar on a line of a program
/// segment with no SPU flag raises the data-segment cause, and MFC_DAR
/// names the line.
pub(super) fn atomic_refusal(
    cmd: u32,
    ea: u64,
    storage: &dyn MainStorage,
) -> Option<MfcCommandError> {
    if let Some(error) = atomic_segment_fault(ea) {
        return Some(error);
    }
    let line = ReservedLine::containing(ea).addr();
    // [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt; a mapping fault or a protection violation raises the MFC data-storage interrupt.
    if storage.mfc_unmapped(line, RESERVATION_LINE_BYTES) {
        return Some(MfcCommandError::DataSegment { ea: line });
    }
    let writes = MfcCmd::new(cmd).opcode() != spu::MFC_GETLLAR;
    (storage.caching_inhibited(line, RESERVATION_LINE_BYTES)
        || (writes && storage.read_only(line, RESERVATION_LINE_BYTES)))
    .then_some(MfcCommandError::DataStorage { ea: line })
}

/// The reservation line that contains `ea` for the atomic command `cmd`.
///
/// A command the MFC refuses ([`atomic_refusal`]) queues as an invalid
/// command, and the `Err` is that step's outcome. The refused command
/// moves no line, changes no reservation and reports no atomic status.
/// It still takes a slot. A refusal that takes the last slot drops the
/// Qv level, so the slot that frees later raises Qv.
/// [CBEA p:149 s:9.11.1] Qv is the MFC_Cmd count rising from 0.
#[inline]
pub(super) fn atomic_line(
    cmd: u32,
    ea: u64,
    state: &mut SpuState,
    unit_id: UnitId,
    storage: &dyn MainStorage,
) -> Result<ReservedLine, SpuStepOutcome> {
    match atomic_refusal(cmd, ea, storage) {
        Some(error) => Err(queue_invalid(cmd, error, state, unit_id)),
        None => Ok(ReservedLine::containing(ea)),
    }
}

#[cfg(test)]
#[path = "tests/mfc_parameter_latch_tests.rs"]
mod mfc_parameter_latch_tests;
