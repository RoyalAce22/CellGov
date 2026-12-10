//! RSX FIFO command decoder and method dispatch table.
//!
//! The header encoding is NVIDIA's NV4-and-later DMA pusher format,
//! which the RSX inherits. The `hw/fifo/dma-pusher` chapter of
//! envytools documents it.
//!
//! [`decode_header`] turns a host-endian u32 FIFO word into an
//! [`NvMethodHeader`]; the advance pass consumes the declared
//! argument count and looks up the handler in [`NvMethodTable`].
//! Unregistered methods take the advance pass's unknown-method
//! fallback. Constants live in `cellgov_ps3_abi::hw::rsx`;
//! this module is the decode and dispatch surface.

use crate::rsx::{RsxFifoCursor, RsxSemaphoreOffsets};
use cellgov_effects::Effect;
use cellgov_ps3_abi::lv2::rsx::driver_info_init::REPORTS_REPORT_OFFSET;
use cellgov_time::GuestTicks;
use std::collections::BTreeMap;

pub use cellgov_ps3_abi::hw::rsx::{
    CONTEXT_DMA_REPORT_LOCATION_LOCAL, CONTEXT_DMA_SEMAPHORE_R, CONTEXT_DMA_SEMAPHORE_RW,
    GCM_DRIVER_QUEUE, GCM_FLIP_COMMAND, GCM_FLIP_HEAD, NV406E_SEMAPHORE_ACQUIRE,
    NV406E_SEMAPHORE_ALIGN, NV406E_SEMAPHORE_OFFSET, NV406E_SEMAPHORE_RELEASE,
    NV406E_SET_CONTEXT_DMA_SEMAPHORE, NV406E_SET_REFERENCE, NV4097_BACK_END_SEMAPHORE_ALIGN,
    NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE, NV4097_GET_REPORT, NV4097_NO_OPERATION,
    NV4097_REPORT_OFFSET_MASK, NV4097_SET_CONTEXT_DMA_REPORT, NV4097_SET_SEMAPHORE_OFFSET,
    NV_CALL_OFFSET_MASK, NV_COUNT_MASK_11, NV_COUNT_SHIFT, NV_FLAG_CALL, NV_FLAG_JUMP,
    NV_FLAG_NEW_JUMP, NV_FLAG_NON_INCREMENT, NV_FLAG_RETURN, NV_METHOD_MASK,
    NV_NEW_JUMP_OFFSET_MASK, NV_OLD_JUMP_OFFSET_MASK,
};

/// Catch-all for non-normal-method bits, tested after every
/// control-flow classifier rejects the word.
///
/// Bits 17 and 16 sit in this mask because both pusher method forms
/// require them clear. An increasing method is
/// `cmd & 0xe003_0003 == 0`; a non-increasing method is the same with
/// bit 30 set.
const NON_METHOD_MASK: u32 =
    0x8000_0000 | NV_FLAG_JUMP | NV_FLAG_RETURN | 0x0001_0000 | NV_FLAG_NEW_JUMP | NV_FLAG_CALL;

/// Decoded command class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvCommandKind {
    /// Each argument increments the method address by 4.
    Increment,
    /// All arguments write to the same method address.
    NonIncrement,
    /// Sony's JUMP form; 29-bit byte offset.
    Jump {
        /// Absolute byte offset into the FIFO target buffer.
        offset: u32,
    },
    /// The NV1A-and-later JUMP form; 30-bit byte offset. The reference
    /// console takes it from libgcm's command buffer
    /// (`rsx_fifo_forms`).
    NewJump {
        /// Absolute byte offset, 30-bit range.
        offset: u32,
    },
    /// CALL; return address pushed on the RSX call stack.
    Call {
        /// Subroutine entry byte offset into the FIFO target buffer.
        offset: u32,
    },
    /// RSX RETURN: pops the call stack to resume the caller.
    Return,
    /// Header that matched no recognised pattern. The raw word is
    /// preserved so downstream diagnostics can distinguish cause
    /// classes (RETURN-with-stray-bits, bit-31-alone, etc.).
    Malformed {
        /// Original header word; preserved verbatim for diagnostics.
        raw: u32,
    },
}

/// Decoded NV method header. `method` and `count` are zero for the
/// control-flow variants of [`NvCommandKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvMethodHeader {
    /// Classified command form (Increment / NonIncrement / Jump / Call / Return / Malformed).
    pub kind: NvCommandKind,
    /// Method byte address (bits 2..=15, 4-byte aligned).
    pub method: u16,
    /// Number of u32 argument dwords following the header (0..=2047).
    pub count: u16,
}

impl NvMethodHeader {
    #[inline]
    const fn normal(kind: NvCommandKind, method: u16, count: u16) -> Self {
        Self {
            kind,
            method,
            count,
        }
    }

    #[inline]
    const fn control(kind: NvCommandKind) -> Self {
        Self {
            kind,
            method: 0,
            count: 0,
        }
    }
}

/// Decode a host-endian u32 FIFO word into a structured header.
///
/// Two forms are narrower here than the published pusher encoding:
///
/// - A new JUMP must have bits 31..=29 clear. The pusher tests only
///   the low two bits.
/// - `NV_CALL_OFFSET_MASK` keeps 27 offset bits. A CALL address
///   spans bits 2..=31.
///
/// RETURN is classified strictly (exact `cmd == NV_FLAG_RETURN`)
/// because it carries no offset or count, so there is nothing
/// legitimate to reject.
///
/// `count` is returned verbatim from bits 18..=28; arity validation
/// (a method receiving fewer args than it semantically requires) is
/// the handler's job, not the decoder's.
pub const fn decode_header(cmd: u32) -> NvMethodHeader {
    if cmd == NV_FLAG_RETURN {
        return NvMethodHeader::control(NvCommandKind::Return);
    }
    if (cmd & 0x0000_0003) == NV_FLAG_CALL {
        return NvMethodHeader::control(NvCommandKind::Call {
            offset: cmd & NV_CALL_OFFSET_MASK,
        });
    }
    if (cmd & 0xE000_0003) == NV_FLAG_NEW_JUMP {
        return NvMethodHeader::control(NvCommandKind::NewJump {
            offset: cmd & NV_NEW_JUMP_OFFSET_MASK,
        });
    }
    if (cmd & 0xE000_0003) == NV_FLAG_JUMP {
        return NvMethodHeader::control(NvCommandKind::Jump {
            offset: cmd & NV_OLD_JUMP_OFFSET_MASK,
        });
    }
    if (cmd & NON_METHOD_MASK) != 0 {
        return NvMethodHeader::control(NvCommandKind::Malformed { raw: cmd });
    }
    let kind = if (cmd & NV_FLAG_NON_INCREMENT) != 0 {
        NvCommandKind::NonIncrement
    } else {
        NvCommandKind::Increment
    };
    let method = (cmd & NV_METHOD_MASK) as u16;
    let count = ((cmd >> NV_COUNT_SHIFT) & NV_COUNT_MASK_11) as u16;
    NvMethodHeader::normal(kind, method, count)
}

/// Mutable state handed to every NV method handler. Built once per
/// FIFO header by the drain and reused across that header's handler
/// dispatches.
pub struct NvDispatchContext<'a> {
    /// Drain-owned FIFO cursor; handlers read/write reference and
    /// flip state via this rather than the runtime directly.
    pub cursor: &'a mut RsxFifoCursor,
    /// Semaphore offset registers of the channel class and the 3D
    /// class. Each class's offset method sets its own register, and
    /// each class's release method reads its own register.
    pub sem_offsets: &'a mut RsxSemaphoreOffsets,
    /// Base the emitted `RsxLabelWrite` and `RsxReportTimerWrite`
    /// offsets resolve against at landing time. Handlers read it only
    /// to place an offset inside the right block of the `RsxReports`
    /// area; zero is the absolute-offset regime, where no block base
    /// applies.
    pub label_base: u32,
    /// FIFO-order sink for the drain's effects. The runtime lands every
    /// effect in the sink after the walk, in order, in the same pass.
    pub emitted: &'a mut Vec<Effect>,
    /// Frozen for the duration of one drain; advances by
    /// `consumed_cost` per commit elsewhere.
    pub now: GuestTicks,
    /// Count of label writes that a handler refused because the write
    /// falls outside its method's block of the label area.
    pub labels_refused: u32,
    /// Count of semaphore releases that a handler refused because the
    /// semaphore offset is not aligned for the release method.
    pub labels_unaligned: u32,
    /// Count of reports that a handler refused because the selected
    /// report DMA object is not the local report block.
    pub reports_unmodeled: u32,
}

/// Whether `width` bytes at `offset` fit in a block of `block_size`
/// bytes.
///
/// Under a label base, a handler refuses a label write that does not
/// fit in its method's block: it emits nothing and counts the refusal
/// in [`NvDispatchContext::labels_refused`]. A write past its block
/// would land in the next block of the label area, or past the area,
/// so the handler refuses it. This includes a write that starts
/// inside the block and ends past it.
const fn fits_block(offset: u32, width: usize, block_size: usize) -> bool {
    offset as u64 + width as u64 <= block_size as u64
}

impl NvDispatchContext<'_> {
    /// Emit a semaphore release of `value` at `offset`.
    ///
    /// The release writes nothing in two cases:
    ///
    /// - The offset is not a multiple of `align`. The handler counts the
    ///   refusal in [`Self::labels_unaligned`], in either offset regime.
    /// - Under a label base, the label falls outside the semaphore
    ///   block. The handler counts the refusal in
    ///   [`Self::labels_refused`].
    ///
    /// No console capture shows an unaligned release. It can raise an
    /// RSX exception that wedges the GPU channel, so no probe sends one.
    /// CellGov therefore writes no guest bytes for it, and does not
    /// model what the channel does next.
    fn push_semaphore_release(&mut self, offset: u32, value: u32, align: u32) {
        use cellgov_ps3_abi::lv2::rsx::reports::SEMAPHORE_BLOCK_SIZE;
        if !offset.is_multiple_of(align) {
            self.labels_unaligned = self.labels_unaligned.saturating_add(1);
            return;
        }
        if self.label_base != 0 && !fits_block(offset, 4, SEMAPHORE_BLOCK_SIZE) {
            self.labels_refused = self.labels_refused.saturating_add(1);
            return;
        }
        self.emitted.push(Effect::RsxLabelWrite { offset, value });
    }
}

/// Handler signature for a registered NV method. Failures are
/// emitted as effects, not returned -- handler errors are caller-side
/// bugs caught by unit tests, not a runtime condition.
pub type NvMethodHandler = fn(ctx: &mut NvDispatchContext<'_>, args: &[u32]);

/// `NV406E_SEMAPHORE_OFFSET`: store the argument in the channel-class
/// offset register that the next `NV406E_SEMAPHORE_RELEASE` reads.
pub fn nv406e_semaphore_offset(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if let Some(&offset) = args.first() {
        ctx.sem_offsets.nv406e = offset;
    }
}

/// `NV406E_SEMAPHORE_RELEASE`: emit an [`Effect::RsxLabelWrite`] at
/// the channel-class offset with the release value. A release with
/// no prior offset emits at offset 0; the oracle records the
/// CPU-visible outcome of the stream including guest-side bugs.
/// The handler refuses an offset that is not a multiple of
/// [`NV406E_SEMAPHORE_ALIGN`]. Under a label base, it also refuses a
/// label outside the semaphore block.
pub fn nv406e_semaphore_release(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if let Some(&value) = args.first() {
        let offset = ctx.sem_offsets.nv406e;
        ctx.push_semaphore_release(offset, value, NV406E_SEMAPHORE_ALIGN);
    }
}

/// `NV406E_SET_REFERENCE`: write the arg into the cursor's
/// `current_reference` slot. Emits no effect; the slot reaches the
/// sync-state hash through [`crate::rsx::RsxFifoCursor::sync_term`].
pub fn nv406e_set_reference(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if let Some(&value) = args.first() {
        ctx.cursor.set_reference(value);
    }
}

/// Register the NV406E semaphore offset / release pair. Errors on
/// collision (call sites must propagate, not paper over).
pub fn register_nv406e_label_handlers(
    table: &mut NvMethodTable,
) -> Result<(), DuplicateRegistration> {
    table.register_unique(NV406E_SEMAPHORE_OFFSET, nv406e_semaphore_offset)?;
    table.register_unique(NV406E_SEMAPHORE_RELEASE, nv406e_semaphore_release)?;
    Ok(())
}

/// `NV406E_SET_CONTEXT_DMA_SEMAPHORE`: a select of
/// [`CONTEXT_DMA_SEMAPHORE_RW`] stops method execution on the channel.
/// The reference console's `rsx_channel_semaphore_methods` capture
/// shows this behaviour:
///
/// - The methods behind that select in its flush do not take effect.
/// - `get` still reaches `put`.
///
/// Its `rsx_channel_semaphore_rw_select` capture shows that the methods
/// in each later flush also do not take effect. Its
/// `rsx_channel_rw_select_other_classes` capture shows the same for the
/// 3D class's back-end semaphore pair and a driver-queue method. Its
/// `rsx_channel_rw_select_jump` and `rsx_channel_rw_select_flip`
/// captures show that nothing starts the channel again. These are a
/// JUMP, libgcm's flip sequence, and the select of
/// [`CONTEXT_DMA_SEMAPHORE_R`] inside that sequence.
///
/// Any other handle changes nothing, as for
/// [`CONTEXT_DMA_SEMAPHORE_R`] on the console.
pub fn nv406e_set_context_dma_semaphore(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if args.first() == Some(&CONTEXT_DMA_SEMAPHORE_RW) {
        ctx.cursor.stop_methods();
    }
}

/// Register the `NV406E_SET_CONTEXT_DMA_SEMAPHORE` handler.
pub fn register_nv406e_context_dma_semaphore_handler(
    table: &mut NvMethodTable,
) -> Result<(), DuplicateRegistration> {
    table.register_unique(
        NV406E_SET_CONTEXT_DMA_SEMAPHORE,
        nv406e_set_context_dma_semaphore,
    )?;
    Ok(())
}

/// Register the `NV406E_SET_REFERENCE` handler. Separate from the
/// label pair so a caller can opt into reference-slot semantics
/// without also opting into label writes.
pub fn register_nv406e_reference_handler(
    table: &mut NvMethodTable,
) -> Result<(), DuplicateRegistration> {
    table.register_unique(NV406E_SET_REFERENCE, nv406e_set_reference)?;
    Ok(())
}

/// `GCM_FLIP_COMMAND` (`0xFEAC`, Sony extension): emit
/// [`Effect::RsxFlipRequest`] with the low-byte buffer index. Flip
/// state transitions happen on commit; this handler does not touch
/// runtime flip state because it lives outside the dispatch context.
pub fn nv4097_flip_buffer(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if let Some(&arg) = args.first() {
        ctx.emitted.push(Effect::RsxFlipRequest {
            buffer_index: arg as u8,
        });
    }
}

/// Register the `GCM_FLIP_COMMAND` handler, and the flip method of
/// the head a completed flip publishes to
/// ([`FLIP_HEAD`](cellgov_ps3_abi::lv2::rsx::driver_info::FLIP_HEAD)).
/// That method's argument carries the buffer id in its low byte, so
/// both share [`nv4097_flip_buffer`]. Head 0's method takes the
/// unknown-method fallback, because a flip on it would complete on
/// head 1.
pub fn register_nv4097_flip_handler(
    table: &mut NvMethodTable,
) -> Result<(), DuplicateRegistration> {
    use cellgov_ps3_abi::lv2::rsx::driver_info::FLIP_HEAD;
    table.register_unique(GCM_FLIP_COMMAND, nv4097_flip_buffer)?;
    table.register_unique(GCM_FLIP_HEAD + 4 * FLIP_HEAD as u16, nv4097_flip_buffer)?;
    Ok(())
}

/// The bits a driver-queue method with argument `arg` sets in its head
/// slot's flag word. The reference console's `rsx_driver_queue_flags`
/// capture shows these rules:
///
/// - Every argument sets
///   [`DRIVER_QUEUE_PENDING`](cellgov_ps3_abi::lv2::rsx::driver_info::DRIVER_QUEUE_PENDING).
/// - An argument from 0 to 31 also sets bit `arg`.
/// - An argument of 32 or more sets no other bit.
pub const fn driver_queue_bits(arg: u32) -> u32 {
    use cellgov_ps3_abi::lv2::rsx::driver_info::DRIVER_QUEUE_PENDING;
    match 1u32.checked_shl(arg) {
        Some(bit) => DRIVER_QUEUE_PENDING | bit,
        None => DRIVER_QUEUE_PENDING,
    }
}

/// `GCM_DRIVER_QUEUE + 4 * SLOT`: emit [`Effect::RsxDriverQueueFlags`]
/// for head slot `SLOT` with the bits of [`driver_queue_bits`].
pub fn gcm_driver_queue<const SLOT: u8>(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if let Some(&arg) = args.first() {
        ctx.emitted.push(Effect::RsxDriverQueueFlags {
            slot: SLOT,
            bits: driver_queue_bits(arg),
        });
    }
}

/// Register the driver-queue method of each of the
/// [`DRIVER_QUEUE_SLOTS`](cellgov_ps3_abi::lv2::rsx::driver_info::DRIVER_QUEUE_SLOTS)
/// head slots.
pub fn register_gcm_driver_queue_handlers(
    table: &mut NvMethodTable,
) -> Result<(), DuplicateRegistration> {
    use cellgov_ps3_abi::lv2::rsx::driver_info::DRIVER_QUEUE_SLOTS;
    const HANDLERS: [NvMethodHandler; DRIVER_QUEUE_SLOTS] = [
        gcm_driver_queue::<0>,
        gcm_driver_queue::<1>,
        gcm_driver_queue::<2>,
        gcm_driver_queue::<3>,
        gcm_driver_queue::<4>,
        gcm_driver_queue::<5>,
        gcm_driver_queue::<6>,
        gcm_driver_queue::<7>,
    ];
    for (slot, handler) in (0u16..).zip(HANDLERS) {
        table.register_unique(GCM_DRIVER_QUEUE + 4 * slot, handler)?;
    }
    Ok(())
}

/// Mask for the report offset field of `NV4097_GET_REPORT`'s arg.
/// Widened to the full u32 (vs Sony's low-24) so microtests that
/// run without `cellGcmInit` (label_base = 0) can target their own
/// statics by absolute address, matching the NV406E absolute-offset
/// convention.
pub(crate) const NV4097_REPORT_OFFSET_MASK_U: u32 = NV4097_REPORT_OFFSET_MASK;

/// `NV4097_GET_REPORT` (`0x1800`): write a report record's timer from
/// the low 32 bits of guest time in nanoseconds. The record's value
/// word (the Z-pass count) is not modeled and stays as the guest left
/// it. Each timer word is an [`Effect::RsxReportTimerWrite`].
///
/// Under a label base the argument's low 24 bits are the record's
/// byte offset in the report block and the top byte is the report
/// type ([`NV4097_REPORT_RECORD_OFFSET_MASK`]). The report block sits
/// [`REPORTS_REPORT_OFFSET`] into the label area, behind the semaphore
/// and notify blocks. libgcm_sys.sprx resolves a report address the
/// same way. Its report-address getter adds the report-block offset
/// the kernel published in the driver-info block, then scales the
/// guest's index; its label-address getter adds a separate
/// semaphore-block offset. The timer is a big-endian `u64` at the
/// record's start, so it lands as a zero high word and the nanoseconds
/// in the low word.
///
/// A zero `label_base` is the absolute-offset regime the commit
/// pipeline documents: the whole argument names the target, and the
/// nanoseconds land there as one word.
///
/// The handler refuses a report in two cases:
///
/// - The last `NV4097_SET_CONTEXT_DMA_REPORT` selected a handle other
///   than [`CONTEXT_DMA_REPORT_LOCATION_LOCAL`], in either offset
///   regime. CellGov models only the local report block, so it writes
///   no guest bytes for another location. Before the first select, the
///   report lands in the local report block.
/// - Under a label base, the timer does not fit in the report block.
///
/// [`REPORTS_REPORT_OFFSET`]: cellgov_ps3_abi::lv2::rsx::driver_info_init::REPORTS_REPORT_OFFSET
/// [`NV4097_REPORT_RECORD_OFFSET_MASK`]: cellgov_ps3_abi::hw::rsx::NV4097_REPORT_RECORD_OFFSET_MASK
pub fn nv4097_get_report(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    use cellgov_ps3_abi::lv2::rsx::reports::{REPORT_BLOCK_SIZE, TIMESTAMP_SIZE};
    let Some(&arg) = args.first() else {
        return;
    };
    if ctx
        .cursor
        .report_dma()
        .is_some_and(|handle| handle != CONTEXT_DMA_REPORT_LOCATION_LOCAL)
    {
        ctx.reports_unmodeled = ctx.reports_unmodeled.saturating_add(1);
        return;
    }
    let nsec = cellgov_time::ticks_to_nsec(ctx.now.raw()) as u32;
    if ctx.label_base == 0 {
        ctx.emitted.push(Effect::RsxReportTimerWrite {
            offset: arg & NV4097_REPORT_OFFSET_MASK_U,
            value: nsec,
        });
        return;
    }
    let in_block = arg & cellgov_ps3_abi::hw::rsx::NV4097_REPORT_RECORD_OFFSET_MASK;
    if !fits_block(in_block, TIMESTAMP_SIZE, REPORT_BLOCK_SIZE) {
        ctx.labels_refused = ctx.labels_refused.saturating_add(1);
        return;
    }
    // The mask keeps 24 bits and the block offset is small, so the
    // sums cannot wrap.
    let record = in_block + REPORTS_REPORT_OFFSET;
    ctx.emitted.push(Effect::RsxReportTimerWrite {
        offset: record,
        value: 0,
    });
    ctx.emitted.push(Effect::RsxReportTimerWrite {
        offset: record + 4,
        value: nsec,
    });
}

/// `NV4097_SET_CONTEXT_DMA_REPORT`: store the argument as the report
/// DMA object handle that the next [`nv4097_get_report`] reads.
pub fn nv4097_set_context_dma_report(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if let Some(&handle) = args.first() {
        ctx.cursor.set_report_dma(handle);
    }
}

/// Register the `NV4097_GET_REPORT` handler and the
/// `NV4097_SET_CONTEXT_DMA_REPORT` handler that selects its location.
pub fn register_nv4097_report_handler(
    table: &mut NvMethodTable,
) -> Result<(), DuplicateRegistration> {
    table.register_unique(NV4097_GET_REPORT, nv4097_get_report)?;
    table.register_unique(NV4097_SET_CONTEXT_DMA_REPORT, nv4097_set_context_dma_report)?;
    Ok(())
}

/// Undo the inline `cellGcmSetWriteBackEndLabel` byte-0 / byte-2
/// pre-swap. The RSX performs the same swap on write: the reference
/// console's `rsx_fifo_forms` capture reads a back-end release of
/// 0x11223344 as 0x11443322. The oracle applies it here to land the
/// same guest-visible bytes.
/// `const fn` so tests can compute expected values without
/// duplicating the bit math.
pub const fn back_end_semaphore_value_swap(value: u32) -> u32 {
    (value & 0xFF00_FF00) | ((value >> 16) & 0xFF) | (((value) & 0xFF) << 16)
}

/// `NV4097_SET_SEMAPHORE_OFFSET`: store the argument in the 3D-class
/// offset register that the next back-end release reads. The handler
/// leaves the channel-class register unchanged.
pub fn nv4097_set_semaphore_offset(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if let Some(&offset) = args.first() {
        ctx.sem_offsets.nv4097 = offset;
    }
}

/// `NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE`: emit an
/// [`Effect::RsxLabelWrite`] at the 3D-class offset with the
/// byte-swapped release value (see
/// [`back_end_semaphore_value_swap`]). The handler refuses an offset
/// that is not a multiple of [`NV4097_BACK_END_SEMAPHORE_ALIGN`]. Under
/// a label base, it also refuses a label outside the semaphore block.
pub fn nv4097_back_end_write_semaphore_release(ctx: &mut NvDispatchContext<'_>, args: &[u32]) {
    if let Some(&value) = args.first() {
        let offset = ctx.sem_offsets.nv4097;
        ctx.push_semaphore_release(
            offset,
            back_end_semaphore_value_swap(value),
            NV4097_BACK_END_SEMAPHORE_ALIGN,
        );
    }
}

/// Register the back-end semaphore offset / release pair.
pub fn register_nv4097_back_end_semaphore_handlers(
    table: &mut NvMethodTable,
) -> Result<(), DuplicateRegistration> {
    table.register_unique(NV4097_SET_SEMAPHORE_OFFSET, nv4097_set_semaphore_offset)?;
    table.register_unique(
        NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE,
        nv4097_back_end_write_semaphore_release,
    )?;
    Ok(())
}

/// Method-address-keyed dispatch table populated at boot by the
/// `register_nv*` helpers above. Unregistered methods take the
/// advance pass's unknown-method fallback.
#[derive(Debug, Default, Clone)]
pub struct NvMethodTable {
    handlers: BTreeMap<u16, NvMethodHandler>,
}

/// Returned by [`NvMethodTable::register_unique`] when a handler is
/// already registered at the same address. The table is unmodified;
/// `prior` is the existing handler.
// fn-pointer equality is unpredictable across codegen units; `prior`
// is a diagnostic pointer only, which is why PartialEq / Eq are not
// derived.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("NV method 0x{method:04x} already registered")]
pub struct DuplicateRegistration {
    /// Method address whose handler was already bound.
    pub method: u16,
    /// Handler that was already installed at `method`.
    pub prior: NvMethodHandler,
}

impl NvMethodTable {
    /// Empty table; populate via [`register`](Self::register) or
    /// [`register_unique`](Self::register_unique).
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a handler, silently replacing any prior handler at
    /// the same address. Use [`Self::register_unique`] when a
    /// collision should surface.
    ///
    /// Address `0x0000` fires on every NOP (alignment padding in
    /// real FIFO streams); a handler there is almost always a bug.
    #[inline]
    pub fn register(&mut self, method: u16, handler: NvMethodHandler) -> Option<NvMethodHandler> {
        self.handlers.insert(method, handler)
    }

    /// Register a handler expected to be the first at this address.
    /// Returns [`DuplicateRegistration`] on collision, leaving the
    /// table untouched.
    ///
    /// Address `0x0000` has the same NOP caveat as [`Self::register`].
    #[inline]
    pub fn register_unique(
        &mut self,
        method: u16,
        handler: NvMethodHandler,
    ) -> Result<(), DuplicateRegistration> {
        if let Some(&prior) = self.handlers.get(&method) {
            Err(DuplicateRegistration { method, prior })
        } else {
            self.handlers.insert(method, handler);
            Ok(())
        }
    }

    /// `None` is the advance pass's unknown-method fallback.
    #[inline]
    pub fn lookup(&self, method: u16) -> Option<NvMethodHandler> {
        self.handlers.get(&method).copied()
    }

    /// Number of registered handlers.
    #[inline]
    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    /// True when no handlers are registered (every method takes the
    /// unknown-method fallback).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }

    /// Table populated with the default workspace handler roster.
    /// `register_*` calls only fail on address collision. Each
    /// registrar binds only constant addresses, and no two registrars
    /// share one, so no call here can collide.
    pub fn with_default_handlers() -> Self {
        let mut t = Self::new();
        register_nv406e_label_handlers(&mut t)
            .expect("fresh NvMethodTable cannot collide on NV406E label pair");
        register_nv406e_reference_handler(&mut t)
            .expect("fresh NvMethodTable cannot collide on NV406E_SET_REFERENCE");
        register_nv406e_context_dma_semaphore_handler(&mut t)
            .expect("fresh NvMethodTable cannot collide on NV406E_SET_CONTEXT_DMA_SEMAPHORE");
        register_nv4097_flip_handler(&mut t)
            .expect("fresh NvMethodTable cannot collide on GCM_FLIP_COMMAND");
        register_gcm_driver_queue_handlers(&mut t)
            .expect("fresh NvMethodTable cannot collide on GCM_DRIVER_QUEUE");
        register_nv4097_report_handler(&mut t)
            .expect("fresh NvMethodTable cannot collide on NV4097_GET_REPORT");
        register_nv4097_back_end_semaphore_handlers(&mut t)
            .expect("fresh NvMethodTable cannot collide on NV4097 back-end semaphore pair");
        t
    }
}

#[cfg(test)]
#[path = "tests/method_tests.rs"]
mod tests;
