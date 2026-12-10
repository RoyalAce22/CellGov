//! cellGcm / NVIDIA RSX command-stream PS3 ABI: NV header flags,
//! method codes, flip status enum, label-region geometry.
//!
//! Behaviour (the FIFO parser, the dispatch registry, the
//! commit-boundary semantics, the `RsxFlipState` machine) lives in
//! `cellgov_core::rsx`; this module is data only.

// CellGcmDisplayFlipStatus byte values written to the flip-status slot
// in guest-visible RSX driver-info memory.

/// Flip status byte value: no flip pending or prior flip completed.
pub const CELL_GCM_DISPLAY_FLIP_STATUS_DONE: u8 = 0;

/// Flip status byte value: flip issued, not yet complete.
pub const CELL_GCM_DISPLAY_FLIP_STATUS_WAITING: u8 = 1;

// NVIDIA RSX command header bit flags / shifts / masks.
//
// The reference console's `rsx_fifo_forms` capture executes each form
// below from libgcm's command buffer: a method header, a non-increment
// header, the old and the new JUMP, a CALL with its RETURN, and the
// count at bit 18.

/// Header bit: arguments do not increment the method register. Each
/// argument writes the same method in turn: on the reference console
/// (`rsx_fifo_forms`) a non-increment SET_REFERENCE of three words
/// leaves the third.
pub const NV_FLAG_NON_INCREMENT: u32 = 0x4000_0000;

/// Header bit: this header is a JUMP (FIFO control transfer).
pub const NV_FLAG_JUMP: u32 = 0x2000_0000;

/// Header bit: this header is a CALL (FIFO subroutine call).
pub const NV_FLAG_CALL: u32 = 0x0000_0002;

/// Header bit: this header is a RETURN (FIFO subroutine return).
pub const NV_FLAG_RETURN: u32 = 0x0002_0000;

/// Header bit: this header is a NEW-style JUMP (longer offset field).
pub const NV_FLAG_NEW_JUMP: u32 = 0x0000_0001;

/// Bit position of the per-header argument count.
pub const NV_COUNT_SHIFT: u32 = 18;

/// 11-bit mask for the per-header argument count.
pub const NV_COUNT_MASK_11: u32 = 0x7FF;

/// Mask for the method-id bits in a header.
pub const NV_METHOD_MASK: u32 = 0x0000_FFFC;

/// Offset mask for old-style JUMP headers.
pub const NV_OLD_JUMP_OFFSET_MASK: u32 = 0x1FFF_FFFC;

/// Offset mask for new-style JUMP headers.
pub const NV_NEW_JUMP_OFFSET_MASK: u32 = 0xFFFF_FFFC;

/// Offset mask for CALL headers.
pub const NV_CALL_OFFSET_MASK: u32 = 0x1FFF_FFFC;

// NV406E (Channel command engine) method codes.

/// `NV406E_SET_REFERENCE`: writes the FIFO reference register.
pub const NV406E_SET_REFERENCE: u16 = 0x0050;

/// `NV406E_SET_CONTEXT_DMA_SEMAPHORE`: selects the DMA object that the
/// channel's semaphore methods address. The ps3dev image's `rsx/nv40.h`
/// names it `NV406ETCL_SET_CTX_DMA_SEMAPHORE`.
pub const NV406E_SET_CONTEXT_DMA_SEMAPHORE: u16 = 0x0060;

/// The read-only semaphore DMA object handle
/// (`CELL_GCM_CONTEXT_DMA_SEMAPHORE_R`). The reference console's
/// `rsx_channel_semaphore_methods` capture shows the channel executing
/// on after a select of it.
pub const CONTEXT_DMA_SEMAPHORE_R: u32 = 0x6661_6661;

/// The read-write semaphore DMA object handle
/// (`CELL_GCM_CONTEXT_DMA_SEMAPHORE_RW`). The reference console's
/// `rsx_channel_semaphore_methods` capture shows the channel executing
/// no method after a select of it, while `get` still reaches `put`.
pub const CONTEXT_DMA_SEMAPHORE_RW: u32 = 0x6660_6660;

/// `NV406E_SEMAPHORE_OFFSET`: sets the semaphore-write target offset.
pub const NV406E_SEMAPHORE_OFFSET: u16 = 0x0064;

/// `NV406E_SEMAPHORE_ACQUIRE`: blocks the FIFO until the labelled
/// semaphore matches. The reference console's `rsx_fifo_forms` capture
/// shows an acquire at the value the label already holds letting the
/// stream go on; it does not show the block.
pub const NV406E_SEMAPHORE_ACQUIRE: u16 = 0x0068;

/// `NV406E_SEMAPHORE_RELEASE`: writes the labelled semaphore.
pub const NV406E_SEMAPHORE_RELEASE: u16 = 0x006C;

/// Byte alignment of the offset an `NV406E_SEMAPHORE_RELEASE` writes:
/// the width of its label word.
pub const NV406E_SEMAPHORE_ALIGN: u32 = 4;

// NV4097 (3D engine) method codes.

/// `NV4097_NO_OPERATION`: filler; the reference console runs past one
/// with an argument of 0 (`rsx_fifo_forms`).
pub const NV4097_NO_OPERATION: u16 = 0x0100;

/// `NV4097_SET_CONTEXT_DMA_REPORT`: selects the DMA object that
/// `NV4097_GET_REPORT` writes its record through. The ps3dev image's
/// `rsx/nv40.h` names it `NV40TCL_DMA_QUERY`.
pub const NV4097_SET_CONTEXT_DMA_REPORT: u16 = 0x01A8;

/// The DMA object handle of the local report block
/// (`CELL_GCM_CONTEXT_DMA_REPORT_LOCATION_LOCAL`). The reference
/// console's `lv2_rsx_answers` capture holds it in the driver-info
/// block, after [`CONTEXT_DMA_SEMAPHORE_RW`] and
/// [`CONTEXT_DMA_SEMAPHORE_R`].
pub const CONTEXT_DMA_REPORT_LOCATION_LOCAL: u32 = 0x6662_6660;

/// `NV4097_GET_REPORT`: writes a report record at `reports_base +
/// (offset & NV4097_REPORT_OFFSET_MASK)`.
pub const NV4097_GET_REPORT: u16 = 0x1800;

/// `NV4097_SET_SEMAPHORE_OFFSET`: sets the back-end semaphore target.
pub const NV4097_SET_SEMAPHORE_OFFSET: u16 = 0x1D6C;

/// `NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE`: writes the back-end
/// semaphore at the previously-set offset, with bytes 0 and 2 of the
/// argument exchanged: on the reference console (`rsx_fifo_forms`) a
/// release of 0x11223344 reads back as 0x11443322.
pub const NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE: u16 = 0x1D70;

/// Byte alignment of the offset an
/// `NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE` writes: one 16-byte
/// semaphore slot.
pub const NV4097_BACK_END_SEMAPHORE_ALIGN: u32 = 16;

/// `NV4097_GET_REPORT` offset-field mask in the absolute-offset regime
/// (no label base): the whole argument names the target.
pub const NV4097_REPORT_OFFSET_MASK: u32 = 0xFFFF_FFFF;

/// `NV4097_GET_REPORT` offset-field mask under a label base: the
/// record's byte offset in the report block. The top byte carries the
/// report type: the reference console's `rsx_semaphore_post` capture
/// passes `ZPASS_PIXEL_CNT` (1) there over index 1 (offset 0x10) and
/// gets its record at report index 1.
pub const NV4097_REPORT_RECORD_OFFSET_MASK: u32 = 0x00FF_FFFF;

/// `cellGcm` flip command code: writes a buffer-id arg to trigger a
/// flip on the next commit boundary.
pub const GCM_FLIP_COMMAND: u16 = 0xFEAC;

/// Head 0's flip method. Head `n`'s sits at `GCM_FLIP_HEAD + 4 * n`.
/// libgcm_sys.sprx's `cellGcmSetFlip` puts head 1's in the command
/// buffer with `0x8000_0000 | buffer_id` as its argument, after a
/// semaphore release.
pub const GCM_FLIP_HEAD: u16 = 0xE920;

/// Head slot 0's driver-queue method, one argument. Slot `h`'s sits at
/// `GCM_DRIVER_QUEUE + 4 * h`. On the reference console
/// (`rsx_driver_queue_flags`) the method sets bits in slot `h`'s flag
/// word of the driver-info block.
pub const GCM_DRIVER_QUEUE: u16 = 0xE940;

// Reports-region label addressing.

/// Bytes between consecutive labels in the reports semaphore region.
/// The reference console's `rsx_fifo_forms` capture reads it as the
/// distance between libgcm's label 64 and label 65 addresses.
pub const LABEL_STRIDE: u32 = 0x10;

/// Number of addressable labels.
pub const LABEL_COUNT: u32 = 256;
