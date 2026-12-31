//! The memory behind the GPU regions of the partition, and what lv1 writes
//! there.
//!
//! CellGov holds storage for these parts, because lv1's code gives their
//! bytes:
//! - lv1's own area of the GPU open, which holds the driver info blocks;
//! - the labels, the notifiers and the reports of each context. For a slot
//!   with no context, see
//!   [`region_page`](super::region_page::region_page);
//! - the start of the region of device 1;
//! - the words `PUT`, `GET` and `REF` of each context's channel. They are
//!   registers of the GPU, and a program and the GPU both change them.
//!
//! Before the first context of a slot, its `PUT`, `GET` and `REF` hold
//! 0xDEADBEEF. lv1 fills the saved words of each channel with it. No source
//! gives the value that a load of the registers returns then, and CellGov
//! chose the saved words. Facts: `lv1.gpu.channel_objects.saved_words`.
//!
//! CellGov also holds storage for the region of device 8, which programs and
//! GPU commands use for semaphores. No source gives its first bytes, and
//! CellGov chose 0. It is the most likely value: the shell itself stores 0 in
//! a semaphore of the region before its first acquire.
//! Facts: `topic:lv1.gpu.device_8_page`.
//!
//! The rest of the storage is the local memory that a partition can
//! allocate. A load there gives the bytes that the CPU stored last. CellGov
//! chose these three values:
//! - A byte that nobody stored is 0. It is the most likely value, because
//!   the 4.93 kernel stores 0 over the requested size of an allocation
//!   before its allocation syscall returns.
//! - A byte of a render target is the last byte that the CPU stored. On the
//!   console, it is the byte that the GPU drew. CellGov renders nothing.
//! - A byte stays at its address when a call sets a tile region over it.
//!   The console can give another byte there, because the GPU places the
//!   bytes of a tile region in another order. No capture shows it.
//!
//! Facts: `lv1.gpu.4_93_kernel_s_calls_of_gpu_memory_allocate.clear`.
//!
//! Every other byte of the GPU's registers and local memory is an
//! unmodelled span. An access there stops the run, unless a register word of
//! the audio device answers it; see [`audio_output`](super::audio_output).

use std::ops::Range;

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, MemError, PageSize};
use cellgov_ps3_abi::lv1::gpu::{
    gpu_device_bytes, gpu_device_real, gpu_fifo_words_real, gpu_open_handler,
    GPU_ALLOCATABLE_BYTES, GPU_CONTEXT_SLOTS, GPU_DEVICE_1_WRITTEN_BYTES, GPU_DRIVER_INFO_BYTES,
    GPU_DRIVER_INFO_CAUSES, GPU_DRIVER_INFO_CLEARED_BYTES, GPU_FIFO_WORDS_BYTES, GPU_HEAD_BLOCK,
    GPU_HEAD_EVENTS, GPU_HEAD_FIELD, GPU_HEAD_FLIP_RECORD, GPU_HEAD_FLIP_TIME,
    GPU_HEAD_LABEL_BYTES, GPU_HEAD_TIME_LOW, GPU_KEPT_AREA_REAL, GPU_LABELS_BYTES,
    GPU_LABEL_PATTERN, GPU_LOCAL_MEMORY_BYTES, GPU_LOCAL_MEMORY_REAL, GPU_NOTIFY_BYTES,
    GPU_NOTIFY_ENTRY, GPU_OPEN_REGION_SIZES, GPU_REGISTERS_BYTES, GPU_REGISTERS_REAL,
    GPU_REPORTS_BYTES, GPU_REPORTS_NOTIFY_OFFSET, GPU_REPORTS_REPORT_OFFSET,
    GPU_REPORT_ENTRIES_BYTES, GPU_REPORT_ENTRY, GPU_SEMAPHORE_AREA_BYTES, GPU_UNUSED_CHANNEL_WORD,
};
use cellgov_ps3_abi::lv1::page_table::STORED_MEMORY_LIMIT;
use cellgov_ps3_abi::lv2::rsx::driver_info::{HEAD_FLIP_FLAGS_OFFSET, HEAD_STRIDE};
use cellgov_ps3_abi::lv2::rsx::driver_info_init::VERSION_DRIVER;
use cellgov_time::GuestTicks;

use super::audio_output::declare_audio_registers;
use super::driver_info::DriverInfo;
use super::GpuChange;
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::group::memory::page_table::{PAGE_TABLE_STORAGE_BASE, PAGE_TABLE_STORAGE_BYTES};
use crate::group::state::StateChange;
use crate::request::HypercallRequest;

/// The real address of the storage that holds lv1's area of the GPU open.
///
/// CellGov chooses the address, with these properties:
/// - It lies between the hypervisor's page table storage and the storage of
///   the shadow pages.
/// - Each byte is at or below [`STORED_MEMORY_LIMIT`], so an entry that
///   maps a page of the area stores the WIMG of memory, M.
pub const GPU_LV1_AREA_BASE: u64 = 0x1080_0000;

/// The size of lv1's area of the GPU open.
const LV1_AREA_BYTES: u64 = GPU_OPEN_REGION_SIZES[1];

const _: () = assert!(PAGE_TABLE_STORAGE_BASE + PAGE_TABLE_STORAGE_BYTES <= GPU_LV1_AREA_BASE);
const _: () = assert!(GPU_LV1_AREA_BASE + LV1_AREA_BYTES <= crate::group::spe::SHADOW_STORAGE_BASE);
const _: () = assert!(GPU_LV1_AREA_BASE + LV1_AREA_BYTES - 1 <= STORED_MEMORY_LIMIT);

// A GPU command can release or acquire each semaphore of the two areas. An
// offset with no storage would lose a release in silence.
const _: () = assert!(GPU_SEMAPHORE_AREA_BYTES as u64 <= GPU_LABELS_BYTES);
const _: () =
    assert!(matches!(gpu_device_bytes(8), Some(b) if GPU_SEMAPHORE_AREA_BYTES as u64 <= b));

/// The real address of the driver info block of the context in slot
/// `slot`.
fn driver_info_real(slot: u32) -> u64 {
    GPU_LV1_AREA_BASE + u64::from(slot) * GPU_DRIVER_INFO_BYTES
}

/// The real address of the reports of the context in slot `slot`.
pub(super) fn reports_real(slot: u32) -> u64 {
    GPU_KEPT_AREA_REAL + u64::from(slot) * GPU_REPORTS_BYTES
}

/// The parts that CellGov holds of the local memory that lv1 keeps, ascending,
/// each with the label of its region.
fn held_kept_memory() -> Vec<(Range<u64>, &'static str)> {
    let mut parts = Vec::new();
    for slot in 0..GPU_CONTEXT_SLOTS {
        let reports = reports_real(slot);
        let notify_end = reports + GPU_REPORTS_NOTIFY_OFFSET + GPU_NOTIFY_BYTES;
        parts.push((reports..notify_end, "gpu labels"));
        let first = reports + GPU_REPORTS_REPORT_OFFSET;
        parts.push((first..first + GPU_REPORT_ENTRIES_BYTES, "gpu reports"));
    }
    if let (Some(device), Some(bytes)) = (gpu_device_real(8), gpu_device_bytes(8)) {
        parts.push((device..device + bytes, "gpu device 8"));
    }
    if let Some(device) = gpu_device_real(1) {
        parts.push((device..device + GPU_DEVICE_1_WRITTEN_BYTES, "gpu device 1"));
    }
    parts
}

/// Gives `mem` the memory behind the GPU regions at `firmware`: the storage
/// that CellGov holds, and an unmodelled span over each other byte of the
/// GPU's registers and local memory. It also declares the registers of the
/// audio device.
///
/// A firmware whose `gpu_open` handler no lv1 image read shows gets none.
///
/// # Errors
///
/// Returns the refusal of `mem` when a part overlaps a region or a span
/// that it holds. The parts before it stay.
pub fn install_gpu_memory(mem: &mut GuestMemory, firmware: &str) -> Result<(), MemError> {
    if gpu_open_handler(firmware).is_none() {
        return Ok(());
    }
    mem.install_region(
        GPU_LV1_AREA_BASE,
        LV1_AREA_BYTES as usize,
        "lv1 gpu driver info",
        PageSize::Page4K,
    )?;
    install_fifo_words(mem)?;
    declare_audio_registers(mem, firmware)?;
    install_local_memory(mem)
}

/// Gives `mem` the FIFO words of each context's channel, filled as lv1 fills
/// the saved ones, in an otherwise unmodelled register area.
fn install_fifo_words(mem: &mut GuestMemory) -> Result<(), MemError> {
    let mut end = GPU_REGISTERS_REAL;
    for words in (0..GPU_CONTEXT_SLOTS).map(gpu_fifo_words_real) {
        mem.declare_unmodelled(end, words - end)?;
        mem.install_caching_inhibited_region(
            words,
            GPU_FIFO_WORDS_BYTES as usize,
            "gpu fifo words",
            PageSize::Page4K,
        )?;
        let (base, size) = (words, GPU_FIFO_WORDS_BYTES);
        let range = ByteRange::new(GuestAddr::new(base), size);
        let range = range.ok_or(MemError::RegionOverflow { base, size })?;
        let fill = GPU_UNUSED_CHANNEL_WORD.to_be_bytes();
        mem.apply_commit(range, &fill.repeat(size as usize / fill.len()))?;
        end = words + GPU_FIFO_WORDS_BYTES;
    }
    mem.declare_unmodelled(end, GPU_REGISTERS_REAL + GPU_REGISTERS_BYTES - end)
}

/// Gives `mem` the local memory that a partition can allocate and the parts
/// that CellGov holds of the memory that lv1 keeps.
fn install_local_memory(mem: &mut GuestMemory) -> Result<(), MemError> {
    // The kernel stores 0 over the requested size of each allocation. The
    // region is in pieces, so those zeros take no host memory.
    mem.install_caching_inhibited_region_in_pieces(
        GPU_LOCAL_MEMORY_REAL,
        GPU_ALLOCATABLE_BYTES as usize,
        "gpu local memory",
        PageSize::Page1M,
    )?;
    let mut end = GPU_KEPT_AREA_REAL;
    for (part, label) in held_kept_memory() {
        mem.declare_unmodelled(end, part.start - end)?;
        mem.install_caching_inhibited_region(
            part.start,
            (part.end - part.start) as usize,
            label,
            PageSize::Page4K,
        )?;
        end = part.end;
    }
    mem.declare_unmodelled(end, GPU_LOCAL_MEMORY_REAL + GPU_LOCAL_MEMORY_BYTES - end)
}

/// Whether [`install_gpu_memory`] gave `storage` the GPU's memory.
pub(crate) fn holds_gpu_memory(storage: &GuestMemory) -> bool {
    storage.holds(GPU_LV1_AREA_BASE, LV1_AREA_BYTES)
}

/// The real address of the flip status word `index` of the context in slot
/// `slot`.
fn flip_status_real(slot: u32, index: usize) -> u64 {
    let offset = HEAD_FLIP_FLAGS_OFFSET + index * HEAD_STRIDE;
    driver_info_real(slot) + offset as u64
}

/// The flip status word whose value the block does not give.
const UNREAD_FLIP_STATUS: UnmodelledError = UnmodelledError::new(
    "a flip status word of a driver info block with a byte whose value a device owns",
);

/// The flip status word `index` that the driver info block of the context
/// in slot `slot` holds, or `None` when `storage` holds no GPU memory.
///
/// # Errors
///
/// The function fails when a device owns a byte of the word.
pub(super) fn flip_status_word(
    storage: &GuestMemory,
    slot: u32,
    index: usize,
) -> Result<Option<u32>, UnmodelledError> {
    let word = stored(storage, flip_status_real(slot, index), UNREAD_FLIP_STATUS)?;
    Ok(word.map(u32::from_be_bytes))
}

/// The `N` bytes at `offset` in the driver info block of the context in
/// slot `slot`, or `None` when `storage` holds no GPU memory.
///
/// # Errors
///
/// The function fails when a device owns one of the bytes.
pub(super) fn block_bytes<const N: usize>(
    storage: &GuestMemory,
    slot: u32,
    offset: usize,
) -> Result<Option<[u8; N]>, UnmodelledError> {
    const UNREAD: UnmodelledError =
        UnmodelledError::new("a word of a driver info block with a byte whose value a device owns");
    stored(storage, driver_info_real(slot) + offset as u64, UNREAD)
}

/// The `N` bytes of `storage` at the real address `at`, or `None` when
/// `storage` holds no GPU memory. The function fails with `unread` when
/// `storage` gives no value there.
fn stored<const N: usize>(
    storage: &GuestMemory,
    at: u64,
    unread: UnmodelledError,
) -> Result<Option<[u8; N]>, UnmodelledError> {
    if !holds_gpu_memory(storage) {
        return Ok(None);
    }
    ByteRange::new(GuestAddr::new(at), N as u64)
        .and_then(|range| storage.read(range)?.first_chunk().copied())
        .map(Some)
        .ok_or(unread)
}

/// `words` as big-endian bytes, repeated through `bytes` bytes.
fn repeated(words: [u32; 4], bytes: u64) -> Vec<u8> {
    let entry: Vec<u8> = words.into_iter().flat_map(u32::to_be_bytes).collect();
    entry.repeat(bytes as usize / entry.len())
}

/// The bytes that lv1 writes for `change`, each with its real address.
fn written(change: &GpuChange) -> Vec<(u64, Vec<u8>)> {
    match *change {
        GpuChange::OutletsOpened(ids) => gpu_device_real(1)
            .map(|device| {
                let mut bytes: Vec<u8> = ids.into_iter().flat_map(u64::to_be_bytes).collect();
                bytes.extend_from_slice(&VERSION_DRIVER.to_be_bytes());
                (device, bytes)
            })
            .into_iter()
            .collect(),
        GpuChange::ContextFreed { slot } => {
            let filled = vec![0xFF; GPU_DRIVER_INFO_CLEARED_BYTES as usize];
            // [OFW-4.93 lv1 a:0x21568C-0x2156B8] The free sets up the FIFO with PUT, GET and REF 0.
            let words = vec![0; GPU_FIFO_WORDS_BYTES as usize];
            vec![
                (driver_info_real(slot), filled),
                (gpu_fifo_words_real(slot), words),
            ]
        }
        GpuChange::FifoSetUp { slot, fifo } => {
            let words = [fifo.put, fifo.get, fifo.reference];
            let bytes = words.into_iter().flat_map(u32::to_be_bytes).collect();
            vec![(gpu_fifo_words_real(slot), bytes)]
        }
        GpuChange::FlipStatusSet { slot, index, word } => {
            vec![(flip_status_real(slot, index), word.to_be_bytes().to_vec())]
        }
        GpuChange::InterruptCausesSet { slot, causes } => {
            let at = driver_info_real(slot) + GPU_DRIVER_INFO_CAUSES as u64;
            vec![(at, causes.to_be_bytes().to_vec())]
        }
        GpuChange::DisplayEventCounted {
            slot,
            head,
            count,
            time_base,
        } => {
            let block = driver_info_real(slot) + (GPU_HEAD_BLOCK + head * HEAD_STRIDE) as u64;
            // A progressive video mode has the field 0, and the high word of
            // the time base follows the field.
            let field_and_high = time_base >> 32;
            vec![
                (
                    block + GPU_HEAD_TIME_LOW as u64,
                    (time_base as u32).to_be_bytes().to_vec(),
                ),
                (block + GPU_HEAD_EVENTS as u64, count.to_be_bytes().to_vec()),
                (
                    block + GPU_HEAD_FIELD as u64,
                    field_and_high.to_be_bytes().to_vec(),
                ),
            ]
        }
        GpuChange::FlipCompleted { slot, head, flip } => {
            let block = driver_info_real(slot) + (GPU_HEAD_BLOCK + head * HEAD_STRIDE) as u64;
            // A progressive video mode has the field 0.
            let record = [flip.offset, flip.buffer, flip.context, 0];
            vec![
                (
                    block + GPU_HEAD_FLIP_TIME as u64,
                    flip.time_base.to_be_bytes().to_vec(),
                ),
                (
                    block + GPU_HEAD_FLIP_RECORD as u64,
                    record.into_iter().flat_map(u32::to_be_bytes).collect(),
                ),
                (
                    reports_real(slot) + (head * GPU_HEAD_LABEL_BYTES) as u64,
                    vec![0; GPU_HEAD_LABEL_BYTES],
                ),
            ]
        }
        GpuChange::LabelSet { slot, index, value } => {
            let at = reports_real(slot) + u64::from(index) * GPU_HEAD_LABEL_BYTES as u64;
            vec![(at, repeated([value; 4], GPU_HEAD_LABEL_BYTES as u64))]
        }
        _ => Vec::new(),
    }
}

/// The driver info block, the reports and the FIFO words of a new context,
/// each with its real address.
///
/// Facts: `topic:lv1.gpu.driver_info_block`, `topic:lv1.gpu.initial_reports`,
/// `lv1.gpu.channel_objects.new_channel`.
fn written_for_context(info: &DriverInfo) -> [(u64, Vec<u8>); 4] {
    let reports = reports_real(info.slot);
    let mut labels = repeated(GPU_LABEL_PATTERN, GPU_LABELS_BYTES);
    labels.extend(repeated(GPU_NOTIFY_ENTRY, GPU_NOTIFY_BYTES));
    [
        (driver_info_real(info.slot), info.bytes()),
        (reports, labels),
        (
            reports + GPU_REPORTS_REPORT_OFFSET,
            repeated(GPU_REPORT_ENTRY, GPU_REPORT_ENTRIES_BYTES),
        ),
        (
            gpu_fifo_words_real(info.slot),
            vec![0; GPU_FIFO_WORDS_BYTES as usize],
        ),
    ]
}

/// `disposition` with the memory writes of the GPU changes that its answer
/// carries. `info` describes the context that the answer makes, if any.
///
/// A `storage` with no GPU memory gets no write, and `write_htab_entry`
/// then refuses each page of the GPU regions.
pub(super) fn with_writes(
    mut disposition: HypercallDisposition,
    info: Option<&DriverInfo>,
    request: &HypercallRequest,
    storage: &GuestMemory,
) -> HypercallDisposition {
    let HypercallDisposition::Answered(answer) = &mut disposition else {
        return disposition;
    };
    if !holds_gpu_memory(storage) {
        return disposition;
    }
    let made = info.into_iter().flat_map(written_for_context);
    let made = effects(made, request.unit, request.tick);
    answer.effects.extend(made);
    let changed = change_writes(&answer.changes, request.unit, request.tick, storage);
    answer.effects.extend(changed);
    disposition
}

/// The memory writes of the GPU changes in `changes`, from `unit` at
/// `tick`. A `storage` with no GPU memory gets no write.
pub(super) fn change_writes(
    changes: &[StateChange],
    unit: UnitId,
    tick: GuestTicks,
    storage: &GuestMemory,
) -> Vec<Effect> {
    if !holds_gpu_memory(storage) {
        return Vec::new();
    }
    let changed = changes.iter().flat_map(|change| match change {
        StateChange::Gpu(change) => written(change),
        _ => Vec::new(),
    });
    effects(changed, unit, tick)
}

/// `writes` as effects from `unit` at `tick`.
fn effects(
    writes: impl Iterator<Item = (u64, Vec<u8>)>,
    unit: UnitId,
    tick: GuestTicks,
) -> Vec<Effect> {
    writes
        .filter_map(|(at, bytes)| {
            let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64)?;
            Some(Effect::SharedWriteIntent {
                range,
                bytes: WritePayload::new(bytes),
                source: unit,
                source_time: tick,
            })
        })
        .collect()
}

/// Whether each register file of `storage` can settle the writes in
/// `effects`.
pub(super) fn settles(storage: &GuestMemory, effects: &[Effect]) -> bool {
    let writes: Vec<ByteRange> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } => Some(*range),
            _ => None,
        })
        .collect();
    storage.unsettled_by(&writes, &[]).is_none()
}

#[cfg(test)]
#[path = "tests/storage_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/storage_device_8_tests.rs"]
mod device_8_tests;

#[cfg(test)]
#[path = "tests/storage_tests.rs"]
pub(super) mod tests;
