//! MFC transfers: the parameter checks and the DMA requests a put or
//! a get queues.
//!
//! Facts: `hw.ppu.reservation.caching_inhibited`, `hw.spu.coherence.external_access`.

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
    let Some(main) = request_main_storage(ea, u64::from(size), state) else {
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

/// The main storage that the request of a transfer of `len` bytes at the
/// effective address `ea` names. `None` means that the address has no
/// segment.
///
/// An SPU behind no area has no address translation, and storage that ends
/// at 2^64 or after it has no segment.
///
/// Behind an area, the range gives only the length, and `state` records `ea`.
/// The translation then gives the real range. A [`ByteRange`] cannot end at
/// 2^64, and a page can. No translation follows for a transfer of no byte, so
/// its range keeps `ea`, which selects the time of the transfer.
///
/// [CBEA p:120 s:9.1.7] with translation on, the MMU translates the 64-bit effective address of a command, and an address with no segment raises the MFC data-segment interrupt.
///
/// The caller queues the request before it calls the function again.
pub(super) fn request_main_storage(ea: u64, len: u64, state: &mut SpuState) -> Option<ByteRange> {
    if len == 0 || !state.behind_area() {
        return ByteRange::new(GuestAddr::new(ea), len);
    }
    state.note_transfer_address(ea);
    ByteRange::new(GuestAddr::new(0), len)
}

/// The caller checks for a free command-queue slot first.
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
/// The runtime completes a put in bus-request order and reads each part
/// from local store as it completes. A get replaces its whole destination at
/// completion. Software waits for tag completion before reusing either range.
///
/// [CBEA p:173 s:10.3] the local-storage access of a queued command is complete when its tag group reads complete.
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
/// On `Err`, the caller returns the supplied step outcome. The refused
/// command retires and holds a queue slot. The queue raises the error when
/// it reaches the command.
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
/// If a reserved tag bit is set, the caller returns the invalid-command outcome in `Err`.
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

/// CellGov models no segment table: an address past the real-address bound names no segment.
/// [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt.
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
/// - A line that touches caching-inhibited storage raises the data-storage
///   exception that suspends the queues, at the first byte of the line.
/// - A command that writes the line (every one but the getllar) raises a
///   data-storage fault at the first byte of a line that touches a
///   read-only page of the program.
///
/// [CBEA p:66 s:7.8] an atomic update command on caching-inhibited storage is undefined, and it can raise a class 1 MFC interrupt.
/// [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] an atomic access to a caching-inhibited page raises the MFC data-storage interrupt and suspends the DMA controller.
///
/// Facts: `topic:hw.spu.atomic_refusal`.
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
    if storage.caching_inhibited(line, RESERVATION_LINE_BYTES) {
        return Some(MfcCommandError::AtomicCachingInhibited { ea: line });
    }
    let writes = MfcCmd::new(cmd).opcode() != spu::MFC_GETLLAR;
    (writes && storage.read_only(line, RESERVATION_LINE_BYTES))
        .then_some(MfcCommandError::DataStorage { ea: line })
}

/// The reservation line that contains `ea` for the atomic command `cmd`.
///
/// On refusal, the caller returns the invalid-command outcome in `Err`.
/// The refusal preserves the line, reservation and atomic status. It takes
/// a slot, so a subsequent transition from zero free slots raises Qv.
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
