//! Hypercall 225, `gpu_context_attribute`: lv1 runs one operation on a
//! GPU context, or on the state that the contexts share.
//!
//! The handler answers the operations that lv1 has at 4.93, except
//! [`GPU_ATTRIBUTE_OTHER_OPERATIONS`]. Each of these is a refusal that names
//! the operation. Some arguments of an operation that the handler answers
//! also make the call a refusal, such as a second display event. A set-up of
//! the frame buffer copy that passes lv1's size checks is also a refusal.

use cellgov_diag::Gap;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_ATTRIBUTE;
use cellgov_ps3_abi::lv1::gpu::*;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::device::{pause_and_resume_fifo, pause_fifo, resume_fifo};
use super::display_event::{no_event_is_due, signal};
use super::{
    display_frequency, flip, frame_buffer_copy, storage, GpuChange, GpuContext, GpuContextControl,
    GpuCursor, GpuDevice, GpuDisplayBuffer, GpuFifoSetup, GpuHead, GpuMemoryShare, GpuState,
    GpuTile, GpuZcull,
};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::mask_history::MaskHistory;
use crate::group::memory::region::MemoryState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_CONTEXT_ATTRIBUTE,
    name: "gpu_context_attribute",
    cost: None,
    handler: |request, input| {
        let (gpu, regions) = (input.groups.gpu(), input.groups.memory().regions());
        let masks = input.groups.interrupt().bitmaps().mask_history();
        let memory = (input.storage, masks);
        let (run, signalled) = attribute_with(request, input.firmware, gpu, regions, memory);
        let mut run = storage::with_writes(run, None, request, input.storage);
        if let HypercallDisposition::Answered(answer) = &mut run {
            let origin = input.origin(request);
            let interrupt = input.groups.interrupt();
            let events = signal(&signalled, origin, interrupt, input.storage, answer);
            if let Err((_, missing)) = events {
                return missing.refusal(request);
            }
        }
        run
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_context_attribute at a firmware whose lv1 handler is not read");

/// A display buffer whose DMA object lv1 cannot make. lv1 prints a message
/// and stops [OFW-4.93 lv1 a:0x220144-0x22015C]
/// [OFW-4.93 lv1 a:0x220228-0x220248].
const UNALIGNED_BUFFER: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x104 with an offset that is not a multiple of 16, for \
     which lv1 stops",
);

/// A flip status word while a display event or the end of a flip timer is due.
pub(super) const EVENT_DUE_BEFORE_STATUS: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x10A, which sets a flip status word, after the time of a \
     display event or of the end of a flip timer that CellGov did not give yet: lv1 handles that \
     event before the call",
);

/// The label of a display head while a display event or the end of a flip
/// timer is due.
pub(super) const EVENT_DUE_BEFORE_LABEL: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x400, which sets the label of a display head, after the \
     time of a display event or of the end of a flip timer that CellGov did not give yet: lv1 \
     handles that event before the call",
);

/// The operation of a context whose memory allocation the state does not
/// hold.
const NO_MEMORY: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute on a context whose memory allocation is not held",
);

/// The operation of a context whose flip status words the state does not
/// hold.
const NO_CONTROL: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute on a context whose flip status words are not held",
);

/// The index of the memory of the compression tags in the shares of a
/// memory allocation.
///
/// Facts: `lv1.gpu.memory_manager.allocation_ranges`.
const COMPRESSION_SHARE: usize = 1;

/// The index of the zcull memory in the shares of a memory allocation.
///
/// Facts: `lv1.gpu.memory_manager.allocation_ranges`.
const ZCULL_MEMORY_SHARE: usize = 2;

/// The index of the tile units in the shares of a memory allocation.
///
/// Facts: `lv1.gpu.memory_manager.9`.
pub(super) const TILE_SHARE: usize = 3;

/// The index of the zcull units in the shares of a memory allocation.
///
/// Facts: `lv1.gpu.memory_manager.9`.
pub(super) const ZCULL_SHARE: usize = 4;

/// [`ContextMemory::part`] computes in 32 bits. An amount can be up to one
/// unit above the whole units of its share.
const _: () = {
    let tags = GPU_MEMORY_RESOURCES[COMPRESSION_SHARE];
    let zcull = GPU_MEMORY_RESOURCES[ZCULL_MEMORY_SHARE];
    assert!(
        tags.unit * (tags.units as u64 + 1) <= u32::MAX as u64
            && zcull.unit * (zcull.units as u64 + 1) <= u32::MAX as u64,
        "the bounds of a share do not fit in the 32 bits of ContextMemory::part"
    );
};

/// The refusal of an operation that lv1 has and the model does not answer,
/// or `None` for each other number.
///
/// The operations are [`GPU_ATTRIBUTE_OTHER_OPERATIONS`]. No source gives the
/// GPU registers that lv1 stores for the operation 0x202, such as 0x2100,
/// 0x3204 and 0x400100.
fn unmodelled(operation: u32) -> Option<UnmodelledError> {
    let what = match operation {
        0x202 => {
            "a gpu_context_attribute operation 0x202, for which lv1 stores GPU registers in the \
             driver info block of each context"
        }
        _ => return None,
    };
    Some(UnmodelledError::new(what))
}

/// Why an operation changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum OperationError {
    /// lv1 fails the call with this r3.
    #[error("lv1 fails the call with r3 0x{:016x}", .0)]
    Failed(u64),
    /// The model does not know lv1's answer.
    #[error(transparent)]
    Unmodelled(#[from] UnmodelledError),
}

/// lv1's refusal of an argument.
pub(super) const REFUSED: OperationError = OperationError::Failed(GPU_CONTEXT_ATTRIBUTE_R3);

/// The change of a successful operation, or `None` when lv1 changes
/// nothing that the model keeps.
type Outcome = Result<Option<GpuChange>, OperationError>;

/// The memory allocation of a context.
pub(super) struct ContextMemory {
    /// Where the memory starts in the local memory of the GPU.
    pub(super) start: u32,
    /// The size in bytes.
    size: u32,
    /// The shares of [`GPU_MEMORY_RESOURCES`], in that order.
    shares: [GpuMemoryShare; GPU_MEMORY_RESOURCES.len()],
}

impl ContextMemory {
    /// The start and the amount of the share with the index `share`. lv1
    /// compares the low word of the amount.
    ///
    /// Facts: `lv1.gpu.memory_manager.allocation_ranges`.
    fn part(&self, share: usize) -> (u32, u32) {
        let GpuMemoryShare { amount, first, .. } = self.shares[share];
        (first * GPU_MEMORY_RESOURCES[share].unit as u32, low(amount))
    }

    /// The word of a compressed tile format whose two tags count from the
    /// start of the GPU's memory of compression tags. `format` holds tags
    /// that count from the start of the allocation's part.
    ///
    /// # Errors
    ///
    /// Returns [`REFUSED`] when either tag, times
    /// [`GPU_COMPRESSION_TAG_STEP`], is not below the amount of that part.
    ///
    /// Facts: `lv1.gpu.tile.compression_check`,
    /// `lv1.gpu.tile.compression_tags`.
    fn with_moved_tags(&self, format: u32) -> Result<u32, OperationError> {
        const TAG: u32 = (1 << GPU_COMPRESSION_TAG_BITS) - 1;
        const TAGS: u32 = TAG << GPU_COMPRESSION_TAG_BITS | TAG;
        let (start, amount) = self.part(COMPRESSION_SHARE);
        let (first, last) = (format & TAG, format >> GPU_COMPRESSION_TAG_BITS & TAG);
        if first.max(last) * GPU_COMPRESSION_TAG_STEP >= amount {
            return Err(REFUSED);
        }
        let moved = |tag| (tag + start / GPU_COMPRESSION_TAG_STEP) & TAG;
        Ok(format & !TAGS | moved(last) << GPU_COMPRESSION_TAG_BITS | moved(first))
    }
}

/// A context that a call names, with the parts of the state that belong
/// to it.
pub(super) struct Target<'a> {
    pub(super) slot: u32,
    context: GpuContext,
    pub(super) state: &'a GpuState,
    /// The partition's memory regions.
    regions: &'a MemoryState,
    pub(super) storage: &'a GuestMemory,
    /// The history of the cause masks in `storage`.
    pub(super) masks: &'a MaskHistory,
}

impl<'a> Target<'a> {
    /// The context in slot `slot`, or `None` when the slot is free.
    pub(super) fn of_slot(&self, slot: u32) -> Option<Target<'a>> {
        let &context = self.state.contexts().get(&slot)?;
        Some(Target {
            slot,
            context,
            ..*self
        })
    }

    pub(super) fn control(&self) -> Result<&'a GpuContextControl, OperationError> {
        let control = self.state.controls().get(&self.slot);
        control.ok_or(OperationError::Unmodelled(NO_CONTROL))
    }

    /// The memory allocation of the context.
    ///
    /// lv1 gives an allocation whole steps of 1 MB, and the GPU has less
    /// than 4 GB, so both values fit in 32 bits.
    ///
    /// Facts: `lv1.gpu.attribute_memory.1`, `lv1.gpu.attribute_memory.2`.
    pub(super) fn memory(&self) -> Result<ContextMemory, OperationError> {
        let allocation = self
            .state
            .memory_allocations()
            .get(&self.context.memory_slot)
            .ok_or(OperationError::Unmodelled(NO_MEMORY))?;
        let bytes = |units| units * GPU_MEMORY_RESOURCES[0].unit as u32;
        Ok(ContextMemory {
            start: bytes(allocation.shares[0].first),
            size: bytes(allocation.shares[0].units),
            shares: allocation.shares,
        })
    }

    /// Masks and sets bits of a flip status word: r5 is the index, r6 the
    /// bits to keep and r7 the bits to set.
    ///
    /// The partition can store to the word in the driver info block, and
    /// lv1 merges the word that the block then holds. A storage with no GPU
    /// memory has no block, so the old word is the one that the state keeps.
    fn flip_status(&self, request: &HypercallRequest) -> Outcome {
        let index = usize::try_from(request.r(5)).map_err(|_| REFUSED)?;
        let kept = *self.control()?.flip_status.get(index).ok_or(REFUSED)?;
        // An event changes only the words of the display heads.
        if index < GPU_HEADS {
            no_event_is_due(self.state, request.tick, EVENT_DUE_BEFORE_STATUS)?;
        }
        // lv1 loads the old word from the block [OFW-4.93 lv1 a:0x210FC8-0x210FF8].
        let old = storage::flip_status_word(self.storage, self.slot, index)?.unwrap_or(kept);
        Ok(Some(GpuChange::FlipStatusSet {
            slot: self.slot,
            index,
            word: old & low(request.r(6)) | low(request.r(7)),
        }))
    }

    /// Registers a display buffer. The registers hold these values:
    /// - r5: the id;
    /// - r6: the width in the high half and the height in the low half;
    /// - r7: the pitch in the high half and the offset in the low half.
    ///
    /// lv1 checks the size with 4 bytes for each pixel and does not check
    /// the pitch. A buffer whose end is the end of the memory allocation
    /// fails [OFW-4.93 lv1 a:0x213D28-0x213D50].
    ///
    /// The handler drops the function's r3, so a buffer that fails gets 0
    /// and changes nothing [OFW-4.93 lv1 a:0x211120-0x211140].
    fn display_buffer(&self, request: &HypercallRequest) -> Outcome {
        let id = low(request.r(5)) as usize;
        let buffer = GpuDisplayBuffer {
            width: high(request.r(6)),
            height: low(request.r(6)),
            pitch: high(request.r(7)),
            offset: low(request.r(7)),
        };
        if id >= GPU_DISPLAY_BUFFERS
            || buffer.width > GPU_DISPLAY_BUFFER_SIDE_MAX
            || buffer.height > GPU_DISPLAY_BUFFER_SIDE_MAX
        {
            return Ok(None);
        }
        let size = self.memory()?.size;
        let bytes = buffer.width * buffer.height * GPU_DISPLAY_BUFFER_PIXEL_BYTES;
        if buffer.offset >= size || buffer.offset + bytes >= size {
            return Ok(None);
        }
        if !buffer.offset.is_multiple_of(16) {
            return Err(OperationError::Unmodelled(UNALIGNED_BUFFER));
        }
        Ok(Some(GpuChange::DisplayBufferSet {
            slot: self.slot,
            id,
            buffer: Some(buffer),
        }))
    }

    /// Removes the display buffer of the id in r5. The handler drops the
    /// function's r3, so an id with no buffer gets 0 too
    /// [OFW-4.93 lv1 a:0x21131C-0x21132C].
    fn remove_display_buffer(&self, request: &HypercallRequest) -> Outcome {
        let id = low(request.r(5)) as usize;
        Ok(
            (id < GPU_DISPLAY_BUFFERS).then_some(GpuChange::DisplayBufferSet {
                slot: self.slot,
                id,
                buffer: None,
            }),
        )
    }

    /// Sets one part of the cursor of a head: r5 is the head, r6 the part,
    /// and r7 and r8 the values of the part.
    fn cursor(&self, request: &HypercallRequest, device: &GpuDevice) -> Outcome {
        let (head, GpuHead { mut cursor, .. }) = find_head(device, request.r(5))?;
        let value = low(request.r(7));
        match request.r(6) {
            GPU_CURSOR_INIT => cursor = GpuCursor::hidden(self.memory()?.start),
            GPU_CURSOR_OFFSET => {
                let memory = self.memory()?;
                if !value.is_multiple_of(GPU_CURSOR_ALIGNMENT)
                    || value >= memory.size
                    || value + GPU_CURSOR_BYTES > memory.size
                {
                    return Err(REFUSED);
                }
                cursor.owner = Some(self.slot);
                cursor.offset = memory.start + value;
            }
            GPU_CURSOR_POSITION => {
                cursor.position = gpu_cursor_position(value, low(request.r(8)));
            }
            GPU_CURSOR_FORMAT if matches!(value, 1 | 2) => cursor.format = value,
            _ => return Err(REFUSED),
        }
        Ok(Some(GpuChange::CursorSet { head, cursor }))
    }

    /// Sets a tile region. The registers hold these values:
    /// - r5: the index of the region among those of the context's memory
    ///   allocation;
    /// - r6: the first bound in the high half and the last bound in the low
    ///   half;
    /// - r7: the pitch in the high half and the format in the low half.
    ///
    /// lv1 checks the index and the first bound
    /// [OFW-4.93 lv1 a:0x2162B8-0x21630C]. For a compressed format it also
    /// checks the two compression tags; see
    /// [`ContextMemory::with_moved_tags`]. It checks no other part of the
    /// region.
    fn tile(&self, request: &HypercallRequest) -> Outcome {
        let (index, mut format) = (low(request.r(5)), low(request.r(7)));
        let (first, last) = (high(request.r(6)), low(request.r(6)));
        let memory = self.memory()?;
        let tiles = memory.shares[TILE_SHARE];
        let window = gpu_context_io_window(self.slot, self.context.system_mode);
        // The window has bus addresses below 2^32.
        let (start, size) = if first & GPU_TILE_MAIN_MEMORY == 0 {
            (memory.start, memory.size)
        } else {
            (window.address as u32, window.size as u32)
        };
        let offset = (first & !GPU_TILE_MAIN_MEMORY) / GPU_TILE_STEP * GPU_TILE_STEP;
        if offset >= size || index >= tiles.units {
            return Err(REFUSED);
        }
        if gpu_tile_is_compressed(format) {
            format = memory.with_moved_tags(format)?;
        }
        let limit_start = if last & GPU_TILE_MAIN_MEMORY == 0 {
            memory.start
        } else {
            window.address as u32
        };
        Ok(Some(GpuChange::TileSet {
            index: tiles.first + index,
            tile: GpuTile {
                region: start + first % GPU_TILE_STEP + offset,
                limit: (last & !GPU_TILE_MAIN_MEMORY).wrapping_add(limit_start),
                pitch: high(request.r(7)),
                format,
            },
        }))
    }

    /// Sets a zcull region for a depth buffer in the local memory, or in the
    /// I/O window for [`GPU_ATTRIBUTE_ZCULL_MAIN_MEMORY`]. The registers hold
    /// these values:
    /// - r5: the index of the region among those of the context's memory
    ///   allocation in the low half. For the I/O window, bits 0 and 1 of the
    ///   high half go in bits 1 and 2 of [`GpuZcull::base`];
    /// - r6: [`GpuZcull::region`] in the high half and [`GpuZcull::size`] in
    ///   the low half;
    /// - r7: the start of the region in the allocation's zcull memory in the
    ///   high half, and [`GpuZcull::offset`] in the low half;
    /// - r8: [`GpuZcull::status`].
    ///
    /// Facts: `lv1.gpu.tile.zcull_check`,
    /// `lv1.gpu.tile.zcull_registers`, `lv1.gpu.tile.zcull_window_check`,
    /// `lv1.gpu.tile.zcull_window_registers`.
    fn zcull(&self, operation: u32, request: &HypercallRequest) -> Outcome {
        let index = low(request.r(5));
        let (size, offset) = (low(request.r(6)), high(request.r(7)));
        let memory = self.memory()?;
        let units = memory.shares[ZCULL_SHARE];
        let (first, amount) = memory.part(ZCULL_MEMORY_SHARE);
        if index >= units.units || offset >= amount {
            return Err(REFUSED);
        }
        // lv1 computes the ends in 32 bits.
        let start = first.wrapping_add(offset);
        let last = start.wrapping_add(gpu_zcull_amount(size)).wrapping_sub(1);
        if last < first || last >= first.wrapping_add(amount) {
            return Err(REFUSED);
        }
        let base = if operation == GPU_ATTRIBUTE_ZCULL_MAIN_MEMORY {
            let window = gpu_context_io_window(self.slot, self.context.system_mode);
            low(window.address) | (high(request.r(5)) & 3) << 1
        } else {
            memory.start
        };
        Ok(Some(GpuChange::ZcullSet {
            index: units.first + index,
            zcull: GpuZcull {
                region: high(request.r(6)),
                size,
                start,
                base,
                offset: low(request.r(7)),
                status: [high(request.r(8)), low(request.r(8))],
            },
        }))
    }
}

/// The low word of a register.
pub(super) const fn low(value: u64) -> u32 {
    value as u32
}

/// The high word of a register.
const fn high(value: u64) -> u32 {
    (value >> 32) as u32
}

/// The index and the state of the head that all 64 bits of `value` name.
fn find_head(device: &GpuDevice, value: u64) -> Result<(usize, GpuHead), OperationError> {
    let index = usize::try_from(value).map_err(|_| REFUSED)?;
    let head = device.heads.get(index).ok_or(REFUSED)?;
    Ok((index, *head))
}

/// Sets the flip mode of a head: the low word of r5 is the head, and the
/// low word of r6 the mode.
fn flip_mode(
    request: &HypercallRequest,
    state: &GpuState,
    device: &GpuDevice,
) -> Result<Vec<GpuChange>, OperationError> {
    let (head, _) = find_head(device, u64::from(low(request.r(5))))?;
    let mode = low(request.r(6));
    if !(1..=GPU_FLIP_MODE_MAX).contains(&mode) {
        return Err(REFUSED);
    }
    let changes = display_frequency::flip_modes(&[(head, mode)], request.tick, state)?;
    Ok(changes)
}

/// Shows or hides the cursor of the head in r5. lv1 shows a cursor only
/// when a context set its image [OFW-4.93 lv1 a:0x223D28-0x223D30].
fn cursor_shown(request: &HypercallRequest, device: &GpuDevice) -> Outcome {
    let (head, GpuHead { mut cursor, .. }) = find_head(device, request.r(5))?;
    cursor.shown = match request.r(6) {
        GPU_CURSOR_SHOW if cursor.owner.is_some() => true,
        GPU_CURSOR_HIDE => false,
        _ => return Err(REFUSED),
    };
    Ok(Some(GpuChange::CursorSet { head, cursor }))
}

/// Runs an operation that lv1 runs with or without a context.
fn shared_operation(
    operation: u32,
    request: &HypercallRequest,
    state: &GpuState,
    device: &GpuDevice,
) -> Result<Vec<GpuChange>, OperationError> {
    let pauses = |count| Ok(vec![GpuChange::FifoPausesSet(count)]);
    match operation {
        GPU_ATTRIBUTE_FIFO_PAUSE => pauses(pause_fifo(device.fifo_pauses)),
        GPU_ATTRIBUTE_FIFO_RESUME => pauses(resume_fifo(device.fifo_pauses)),
        GPU_ATTRIBUTE_NO_EFFECT => Ok(Vec::new()),
        GPU_ATTRIBUTE_FLIP_MODE => flip_mode(request, state, device),
        GPU_ATTRIBUTE_CLEAR_1588 => Ok(vec![paired_pause(device)]),
        GPU_ATTRIBUTE_DISPLAY_FREQUENCY => display_frequency::operation(request, state),
        GPU_ATTRIBUTE_COUPLED => {
            let changes = display_frequency::couple(request.r(5) != 0, request.tick, state)?;
            Ok(changes)
        }
        GPU_ATTRIBUTE_CURSOR_SHOWN => cursor_shown(request, device).map(Vec::from_iter),
        _ => Err(unlisted(operation)),
    }
}

/// The changes that store the low word of r6 in the four words of a label of
/// each context. The low word of r5 is the index of the label.
///
/// The first labels are the labels of the display heads. lv1 clears the label
/// of a head when a flip of the head completes, so the call is a refusal for
/// such a label while an event is due; see [`no_event_is_due`].
///
/// Facts: `lv1.gpu.attribute_operations.label`, `lv1.gpu.flips.label`.
fn label(request: &HypercallRequest, state: &GpuState) -> Result<Vec<GpuChange>, OperationError> {
    let (index, value) = (low(request.r(5)), low(request.r(6)));
    if index >= GPU_ATTRIBUTE_LABELS {
        return Err(REFUSED);
    }
    if (index as usize) < GPU_HEADS {
        no_event_is_due(state, request.tick, EVENT_DUE_BEFORE_LABEL)?;
    }
    let set = |&slot| GpuChange::LabelSet { slot, index, value };
    Ok(state.contexts().keys().map(set).collect())
}

/// Runs an operation that needs the context `target`.
fn context_operation(
    operation: u32,
    request: &HypercallRequest,
    firmware: &str,
    target: &Target<'_>,
    device: &GpuDevice,
) -> Result<Vec<GpuChange>, OperationError> {
    match operation {
        GPU_ATTRIBUTE_SET_400720 | GPU_ATTRIBUTE_COPY_END => Ok(Vec::new()),
        GPU_ATTRIBUTE_LABEL => label(request, target.state),
        GPU_ATTRIBUTE_COPY_SETUP => {
            Err(frame_buffer_copy::set_up(request, firmware, target.regions))
        }
        // The partition never has a set-up.
        GPU_ATTRIBUTE_COPY_START | GPU_ATTRIBUTE_COPY_WAIT => {
            Err(OperationError::Failed(GPU_COPY_NOT_SET_UP_R3))
        }
        _ => one_change(operation, request, target, device).map(Vec::from_iter),
    }
}

/// Runs an operation that needs the context `target` and makes one change at
/// most.
fn one_change(
    operation: u32,
    request: &HypercallRequest,
    target: &Target<'_>,
    device: &GpuDevice,
) -> Outcome {
    match operation {
        GPU_ATTRIBUTE_FIFO_SETUP => Ok(Some(GpuChange::FifoSetUp {
            slot: target.slot,
            fifo: GpuFifoSetup {
                put: low(request.r(5)),
                get: low(request.r(6)),
                reference: low(request.r(7)),
            },
        })),
        GPU_ATTRIBUTE_DISPLAY_BUFFER => target.display_buffer(request),
        GPU_ATTRIBUTE_REMOVE_DISPLAY_BUFFER => target.remove_display_buffer(request),
        GPU_ATTRIBUTE_FLIP_STATUS => target.flip_status(request),
        GPU_ATTRIBUTE_CURSOR => target.cursor(request, device),
        GPU_ATTRIBUTE_TILE => target.tile(request),
        GPU_ATTRIBUTE_ZCULL | GPU_ATTRIBUTE_ZCULL_MAIN_MEMORY => target.zcull(operation, request),
        _ => Err(unlisted(operation)),
    }
}

/// The part of a successful operation that the model leaves out, or `None`.
///
/// A tile region with no pitch and no format is off, so it moves no byte. For
/// the bytes under another region, see [`storage`].
fn left_out(operation: u32, request: &HypercallRequest) -> Option<Gap> {
    match operation {
        GPU_ATTRIBUTE_SET_400720 => Some(crate::answer::unmodelled("GPU register 0x400720")),
        GPU_ATTRIBUTE_TILE if request.r(7) != 0 => Some(crate::answer::unmodelled(
            "the byte order of a tile region of the GPU",
        )),
        _ => None,
    }
}

/// The change of the pause count for a pause of the FIFO and its resume.
fn paired_pause(device: &GpuDevice) -> GpuChange {
    GpuChange::FifoPausesSet(pause_and_resume_fifo(device.fifo_pauses))
}

/// Whether lv1 pauses and resumes the FIFO as it makes `change`.
///
/// For a display buffer, lv1 does so only to release the DMA object of the
/// buffer that the id already holds.
///
/// Facts: `lv1.gpu.attribute_operations.fifo_pause_buffer`,
/// `lv1.gpu.attribute_operations.fifo_pause_setup`,
/// `lv1.gpu.attribute_operations.fifo_pause_tile`,
/// `lv1.gpu.tile.zcull_fifo_pause`, `lv1.gpu.tile.zcull_window_fifo_pause`.
fn pauses_and_resumes(change: &GpuChange, state: &GpuState) -> bool {
    match change {
        GpuChange::FifoSetUp { .. } | GpuChange::TileSet { .. } | GpuChange::ZcullSet { .. } => {
            true
        }
        GpuChange::DisplayBufferSet { slot, id, .. } => state
            .controls()
            .get(slot)
            .and_then(|control| control.display_buffers.get(*id))
            .is_some_and(Option::is_some),
        _ => false,
    }
}

/// The error of an operation that the model does not answer: a refusal
/// when lv1 has the operation, and lv1's own r3 when it has none.
fn unlisted(operation: u32) -> OperationError {
    match unmodelled(operation) {
        Some(missing) => OperationError::Unmodelled(missing),
        None => OperationError::Failed(GPU_CONTEXT_ATTRIBUTE_UNKNOWN_R3),
    }
}

/// [`attribute_with`] for a partition with no allocated memory region, whose
/// storage holds no GPU memory.
#[cfg(test)]
pub(crate) fn attribute(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
) -> HypercallDisposition {
    let (regions, storage) = (MemoryState::default(), GuestMemory::new(0));
    let memory = (&storage, &MaskHistory::default());
    attribute_with(request, firmware, state, &regions, memory).0
}

/// Runs one operation of a GPU context (hypercall 225). The second value
/// lists the irq outlets that lv1 then signals.
///
/// On success, r3 is 0, and the answer carries the changes. The answer
/// clears r4 to r10. A flip in flip mode 3 or 4 also carries its changes
/// with r3 at [`GPU_CONTEXT_ATTRIBUTE_R3`].
///
/// The failures give these r3 values:
/// - With no GPU open, r3 is [`GPU_CONTEXT_ATTRIBUTE_R3`].
/// - With an r3 that names no context, r3 is [`GPU_CONTEXT_ATTRIBUTE_R3`],
///   unless [`gpu_attribute_needs_no_context`] holds for r4.
/// - After those two checks, an r4 that names no operation gets
///   [`GPU_CONTEXT_ATTRIBUTE_UNKNOWN_R3`].
/// - A refused argument gets [`GPU_CONTEXT_ATTRIBUTE_R3`], but a refused
///   argument of the two display buffer operations gets 0.
/// - A start of the frame buffer copy, and a wait for it, get
///   [`GPU_COPY_NOT_SET_UP_R3`].
/// - A set-up of that copy gets [`GPU_COPY_SETUP_NO_REGION_R3`] or
///   [`GPU_COPY_SETUP_REGION_R3`] for a refused command buffer.
///
/// The model makes these assumptions:
/// - lv1's GPU state word holds 0. A nonzero word needs a `gpu_open` that
///   CellGov refuses.
/// - lv1's allocation of a display buffer's DMA object succeeds.
///
/// lv1 also does these steps, which the model does not do:
/// - It writes the GPU registers of the new state. The state holds the
///   values, and CellGov models no GPU register. So
///   [`GPU_ATTRIBUTE_CLEAR_1588`] changes only the pause count here, and
///   [`GPU_ATTRIBUTE_SET_400720`] changes nothing.
/// - A FIFO set-up clears other parts of the channel's state.
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the call passes the checks of the GPU open and of the context, and r4
///   is one of [`GPU_ATTRIBUTE_OTHER_OPERATIONS`];
/// - the call sets up the frame buffer copy with a command buffer that passes
///   lv1's size checks, or that lies in a region that the model does not hold;
/// - a device owns a byte of the driver info block that the call reads;
/// - the call sets a flip timer whose length no source gives;
/// - the call flips in flip mode 2 after a vertical blank with no display
///   event;
/// - the call is a [`GPU_ATTRIBUTE_DISPLAY_FREQUENCY`] that turns on an event
///   for which lv1 stores a GPU register that no source gives, or that changes
///   the source of the display events while an event is due;
/// - the clock of the display events is off, a head shows the driven output,
///   and the call sets the flip mode of that head or uncouples the heads;
/// - a display event or the end of a flip timer is due, and the call flips a
///   head, queues a flip of a head, or sets the flip status word or the label
///   of a head;
/// - a display event is due, and the call sets a flip mode or uncouples the
///   heads;
/// - a display buffer has an offset that is not a multiple of 16.
///
/// Facts: `hcall:gpu_context_attribute`.
fn attribute_with(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
    regions: &MemoryState,
    (storage, masks): (&GuestMemory, &MaskHistory),
) -> (HypercallDisposition, Vec<u64>) {
    let Some(firmware) = firmware.filter(|fw| gpu_context_attribute_handler(fw).is_some()) else {
        return (UNREAD_FIRMWARE.refusal(request), Vec::new());
    };
    let answered = |r3| HypercallAnswer::lv1_status(r3, []);
    let failed = |error| {
        let disposition = match error {
            OperationError::Failed(r3) => HypercallDisposition::Answered(answered(r3)),
            OperationError::Unmodelled(missing) => missing.refusal(request),
        };
        (disposition, Vec::new())
    };
    let Some(device) = state.device() else {
        return failed(REFUSED);
    };
    let operation = low(request.r(4));
    let slot = gpu_context_handle_slot(request.r(3));
    let outcome = if gpu_attribute_needs_no_context(operation) {
        shared_operation(operation, request, state, device)
    } else if let Some(&context) = state.contexts().get(&slot) {
        let target = Target {
            slot,
            context,
            state,
            regions,
            storage,
            masks,
        };
        if matches!(operation, GPU_ATTRIBUTE_FLIP | GPU_ATTRIBUTE_QUEUE_FLIP) {
            let done = match flip::operation(operation, request, &target, device) {
                Ok(done) => done,
                Err(error) => return failed(error),
            };
            let mut answer = answered(done.r3);
            for change in done.changes {
                answer.push_change(change);
            }
            return (HypercallDisposition::Answered(answer), done.signalled);
        }
        context_operation(operation, request, firmware, &target, device)
    } else {
        return failed(REFUSED);
    };
    let changes = match outcome {
        Ok(changes) => changes,
        Err(error) => return failed(error),
    };
    let mut answer = answered(zero_extended(LV1_SUCCESS));
    if let Some(gap) = left_out(operation, request) {
        answer = answer.assuming(gap);
    }
    for change in changes {
        let paused = pauses_and_resumes(&change, state);
        answer.push_change(change);
        if paused {
            answer.push_change(paired_pause(device));
        }
    }
    (HypercallDisposition::Answered(answer), Vec::new())
}

#[cfg(test)]
#[path = "tests/attribute_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/attribute_console_tests.rs"]
mod console_tests;
