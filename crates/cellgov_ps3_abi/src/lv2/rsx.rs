//! sys_rsx PS3 ABI constants: region offsets, struct sizes, driver-info init
//! values, package ids, display-buffer limit. Data only -- behaviour lives in
//! `cellgov_lv2::host::rsx` and `cellgov_core::rsx`.

/// The window `sys_rsx_context_allocate` (670) opens for a context: the
/// DMA control block at its base, the driver-info block one megabyte
/// above it, and the reports block two. The window sits
/// [`region::WINDOW_OFFSET`] into the lowest 256 MiB area granule the
/// process holds nothing in: the `lv2_rsx_answers` capture reads it at
/// `0x6010_0000` with `0x5000_0000` held, and the `lv2_rsx_window_held`
/// capture at `0x8010_0000` with every granule below that held.
pub mod region {
    /// Offset of the context window from the base of its granule.
    pub const WINDOW_OFFSET: u32 = 0x0010_0000;
    /// Bytes of the DMA control block's part of the window.
    ///
    /// The console maps the control block caching-inhibited. In the
    /// `spu_rsx_control_getllar` capture, an SPU getllar on the line of
    /// the control register raises the MFC data-storage interrupt, and
    /// MFC_DAR names the line's first byte. A getllar on program data
    /// completes. In the `spu_rsx_control_block_getllar` capture, a
    /// getllar on the first byte of the line at each of the offsets 0x80,
    /// 0x1000, 0x10000, 0x80000 and 0xFFF80 raises the same interrupt.
    ///
    /// [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] An atomic access to a caching-inhibited page raises the MFC data-storage interrupt.
    pub const CONTROL_SIZE: u32 = 0x0010_0000;
    /// Driver-info region offset from the window base.
    pub const DRIVER_INFO_OFFSET: u32 = 0x0010_0000;
    /// Reports region offset from the window base.
    ///
    /// A game process maps the reports block caching-inhibited, and the
    /// driver-info block cacheable. On the reference console, each of
    /// these ends a child thread at the access, as an alignment
    /// interrupt does:
    ///
    /// - a `lwarx` of a label word (`rsx_label_write_reservation`)
    /// - a `lwz` one byte past a label word (`rsx_label_caching_inhibited`)
    /// - an aligned `lha` of a label word (`rsx_label_caching_inhibited`)
    ///
    /// An aligned `lwz` of the label word completes. A `lwarx` and
    /// `stwcx.` pair on a driver-info flag word completes and stores
    /// (`rsx_driver_queue_reservation`).
    ///
    /// [CBE-Handbook p:253 s:9.5.8] A `lwarx` operand in caching-inhibited storage takes the alignment interrupt.
    /// [CBE-Handbook p:253 s:9.5.8] An unaligned load operand in caching-inhibited storage takes the alignment interrupt.
    /// [CBE-Handbook p:253 s:9.5.8] An `lha` operand in caching-inhibited storage takes the alignment interrupt.
    pub const REPORTS_OFFSET: u32 = 0x0020_0000;
    /// Bytes of the whole window (control block, driver info, reports).
    pub const CONTEXT_RESERVATION: u32 = 0x0030_0000;
    /// Bytes of storage that back the driver-info block, from its start.
    /// The reference console's `rsx_window_block_end` capture completes
    /// an aligned `lwz` at each 4 KB page below this offset, and faults
    /// one at this offset.
    pub const DRIVER_INFO_BACKED_SIZE: u32 = 0x4000;
    /// Bytes of storage that back the reports block, from its start.
    /// The reference console's `rsx_window_block_end` capture completes
    /// an aligned `lwz` at each 4 KB page below this offset, and faults
    /// one at this offset.
    pub const REPORTS_BACKED_SIZE: u32 = 0x1_0000;

    const _: () = assert!(CONTROL_SIZE == DRIVER_INFO_OFFSET);
    // Each block's structure fits in the storage that backs it.
    const _: () = assert!(super::driver_info::SIZE <= DRIVER_INFO_BACKED_SIZE as usize);
    const _: () = assert!(super::reports::SIZE <= REPORTS_BACKED_SIZE as usize);
    const _: () = assert!(DRIVER_INFO_BACKED_SIZE <= REPORTS_OFFSET - DRIVER_INFO_OFFSET);
    const _: () = assert!(REPORTS_BACKED_SIZE <= CONTEXT_RESERVATION - REPORTS_OFFSET);
    const _: () = assert!(
        WINDOW_OFFSET as u64 + CONTEXT_RESERVATION as u64 <= crate::lv2::memory::VM_AREA_GRANULE
    );
}

/// `sys_rsx_device_map` (675) OUT-pointer value and its kernel reservation.
/// `RESERVATION_SIZE` is the PS3 ABI reservation; `ADDR` is CellGov's
/// deterministic pick from the range the asserts below bound, not a
/// console value.
pub mod device_map {
    /// `dev_addr` OUT for `dev_id == 8`.
    pub const ADDR: u32 = 0x4000_0000;

    /// Size of the kernel `rsx_context` reservation holding [`ADDR`]; the
    /// mmapper allocator skips `[ADDR, ADDR + RESERVATION_SIZE)` to avoid alias.
    pub const RESERVATION_SIZE: u32 = 0x1000_0000;

    // ADDR sits at or above the IO window base a title's own
    // sys_rsx_context_iomap call asks for, and below the lowest area
    // granule, where the context window can open.
    const _: () = assert!(ADDR as u64 >= crate::hw::address_space::PS3_RSX_IOMAP_BASE);
    const _: () = assert!(ADDR.saturating_add(RESERVATION_SIZE) <= 0x5000_0000);
}

/// `sys_rsx_context_iomap` (672) argument-validation constants.
///
/// No game can check these on the console: the `lv2_rsx_answers`
/// capture shows a game's own raw 672 refused with `CELL_EPERM` before
/// any argument is read, so the console never shows this alignment rule
/// or the pinned id to a game.
pub mod iomap {
    /// `context_id` the kernel pins for the single allocated RSX context.
    pub const CONTEXT_ID: u32 = 0x5555_5555;

    /// 1 MiB alignment mask. `io`, `ea`, and `size` must all be 1 MiB
    /// aligned; non-zero `value & ALIGN_MASK` is `CELL_EINVAL`.
    pub const ALIGN_MASK: u32 = 0x000F_FFFF;
}

/// RSX command-FIFO control register slots, as offsets from the DMA
/// control block `sys_rsx_context_allocate` (670) returns in
/// `lpar_dma_control`. libgcm derives the put / get / ref slots by
/// adding them; the `lv2_rsx_answers` capture reads libgcm's control
/// register at the block's base plus [`control_register::PUT_OFFSET`].
pub mod control_register {
    /// RSX control register `put` slot.
    pub const PUT_OFFSET: u32 = 0x40;
    /// RSX control register `get` slot.
    pub const GET_OFFSET: u32 = 0x44;
    /// RSX control register `reference` slot.
    pub const REF_OFFSET: u32 = 0x48;
}

/// `RsxReports` substructure (1024 semaphore slots + 64 notify entries
/// + 2048 report entries).
///
/// The semaphore block runs from offset 0 to
/// [`driver_info_init::REPORTS_NOTIFY_OFFSET`]. The notify array and
/// the report array follow at the two offsets `driver_info` publishes
/// to the guest. Those two offsets and [`reports::SIZE`] fix each
/// array's byte span, and [`reports::ENTRY_SIZE`] fixes its count.
///
/// The kernel fills the semaphore block with [`reports::SEMAPHORE_FILL`],
/// one copy per 16 bytes, as the `lv2_rsx_answers` capture reads it
/// after libgcm has set its first labels.
pub mod reports {
    /// `sizeof(RsxReports)`.
    pub const SIZE: usize = 0x9400;
    /// `sizeof(RsxNotify)`, and `sizeof(RsxReport)`: both are a
    /// 64-bit timestamp followed by 8 bytes of payload.
    pub const ENTRY_SIZE: usize = 16;
    /// Notify entries in the array at
    /// [`super::driver_info_init::REPORTS_NOTIFY_OFFSET`].
    pub const NOTIFY_COUNT: usize = 64;
    /// Report entries in the array at
    /// [`super::driver_info_init::REPORTS_REPORT_OFFSET`].
    pub const REPORT_COUNT: usize = 2048;
    /// Bytes of the semaphore block, which starts the region.
    pub const SEMAPHORE_BLOCK_SIZE: usize = super::driver_info_init::REPORTS_NOTIFY_OFFSET as usize;
    /// Bytes of the report array.
    pub const REPORT_BLOCK_SIZE: usize = REPORT_COUNT * ENTRY_SIZE;
    /// Bytes of an entry the leading timestamp occupies.
    pub const TIMESTAMP_SIZE: usize = 8;
    /// Offset of a report entry's trailing pad word.
    pub const REPORT_PAD_OFFSET: usize = 12;
    /// Width of that pad word.
    pub const REPORT_PAD_SIZE: usize = 4;
    /// The four words each 16 bytes of the semaphore block hold when
    /// the context is allocated.
    pub const SEMAPHORE_FILL: [u32; 4] = [0x1337_C0D3, 0x1337_BABE, 0x1337_BEEF, 0x1337_F001];

    // A wrong count or stride fails the build rather than shifting
    // the arrays inside the region.
    const _: () = assert!(
        super::driver_info_init::REPORTS_NOTIFY_OFFSET as usize + NOTIFY_COUNT * ENTRY_SIZE
            == super::driver_info_init::REPORTS_REPORT_OFFSET as usize
    );
    const _: () = assert!(
        super::driver_info_init::REPORTS_REPORT_OFFSET as usize + REPORT_BLOCK_SIZE == SIZE
    );
    const _: () = assert!(super::driver_info_init::REPORTS_OFFSET_FIELD == 0);
    const _: () = assert!(REPORT_PAD_OFFSET + REPORT_PAD_SIZE == ENTRY_SIZE);
    const _: () = assert!(TIMESTAMP_SIZE <= REPORT_PAD_OFFSET);
}

/// `RsxDriverInfo` substructure.
///
/// `sys_rsx_context_allocate` (670) writes every field below as a
/// 32-bit big-endian word. The `lv2_rsx_answers` capture reads the block
/// after libgcm's context bring-up and fixes each offset below. It also
/// holds words CellGov does not write: `0xF`, `8`, `0x80000`,
/// `0x300000` and `0x0818_0200` at 0x18 to 0x28, `0x200` at 0x54, and
/// head and flip state from 0x58 on, which libgcm's later attribute
/// calls change. The words the kernel leaves zero carry no constant
/// here.
pub mod driver_info {
    /// `sizeof(RsxDriverInfo)`.
    pub const SIZE: usize = 0x12F8;
    /// `version_driver`.
    pub const VERSION_DRIVER_OFFSET: usize = 0x00;
    /// `version_gpu`.
    pub const VERSION_GPU_OFFSET: usize = 0x04;
    /// `memory_size` -- local RSX memory exposed to the caller.
    pub const MEMORY_SIZE_OFFSET: usize = 0x08;
    /// `hardware_channel`.
    pub const HARDWARE_CHANNEL_OFFSET: usize = 0x0C;
    /// `nvcore_frequency`.
    pub const NVCORE_FREQUENCY_OFFSET: usize = 0x10;
    /// `memory_frequency`.
    pub const MEMORY_FREQUENCY_OFFSET: usize = 0x14;
    /// `reports_notify_offset` -- notify array, relative to the
    /// reports region base.
    pub const REPORTS_NOTIFY_OFFSET_FIELD: usize = 0x2C;
    /// `reports_offset` -- semaphore block, same base.
    pub const REPORTS_OFFSET_FIELD: usize = 0x30;
    /// `reports_report_offset` -- report array, same base.
    pub const REPORTS_REPORT_OFFSET_FIELD: usize = 0x34;
    /// `system_mode`.
    pub const SYSTEM_MODE_OFFSET: usize = 0x50;
    /// Offset of the `handler_queue` field within `RsxDriverInfo`.
    pub const HANDLER_QUEUE_OFFSET: usize = 0x12D0;
    /// Head 0's flip-flags word. libgcm_sys.sprx's flip-status getter
    /// reads `HEAD_FLIP_FLAGS_OFFSET + head * HEAD_STRIDE`.
    pub const HEAD_FLIP_FLAGS_OFFSET: usize = 0x10C0;
    /// Bytes between two heads' blocks.
    pub const HEAD_STRIDE: usize = 0x40;
    /// Display heads the block carries.
    pub const HEAD_COUNT: usize = 2;
    /// The head `cellGcmGetFlipStatus` asks about, and the head a
    /// flip queued through the command buffer completes on.
    pub const FLIP_HEAD: usize = 1;
    /// Bit of a head's flip-flags word that reads as a completed flip:
    /// libgcm_sys.sprx answers DONE when it is set, WAITING when clear.
    pub const FLIP_DONE: u32 = 0x8000_0000;
    /// Head slots that the driver-queue methods address. Each slot has
    /// a flag word at `HEAD_FLIP_FLAGS_OFFSET + slot * HEAD_STRIDE`. The
    /// reference console's `rsx_driver_queue_flags` capture shows all
    /// eight slots behave the same, although the block carries
    /// `HEAD_COUNT` display heads.
    pub const DRIVER_QUEUE_SLOTS: usize = 8;
    /// Bit that a driver-queue method sets in its slot's flag word for
    /// every argument (`rsx_driver_queue_flags`). On the flip head the
    /// console also clears it about once a display refresh.
    pub const DRIVER_QUEUE_PENDING: u32 = 0x4000_0000;
}

/// Values `sys_rsx_context_allocate` stamps into the driver-info region
/// during init. The `lv2_rsx_answers` capture reads each one from the
/// block a game's libgcm bring-up leaves behind.
pub mod driver_info_init {
    /// Driver version word.
    pub const VERSION_DRIVER: u32 = 0x211;
    /// GPU version word.
    pub const VERSION_GPU: u32 = 0x34;
    /// nvcore frequency in Hz; libgcm reports the same as its core
    /// frequency.
    pub const NVCORE_FREQUENCY: u32 = 500_000_000;
    /// Memory frequency in Hz; libgcm reports the same as its memory
    /// frequency.
    pub const MEMORY_FREQUENCY: u32 = 650_000_000;
    /// Offset from reports_base to the notify array.
    pub const REPORTS_NOTIFY_OFFSET: u32 = 0x1000;
    /// Offset from reports_base to the semaphore block.
    pub const REPORTS_OFFSET_FIELD: u32 = 0;
    /// Offset from reports_base to the report entries.
    pub const REPORTS_REPORT_OFFSET: u32 = 0x1400;
    /// Hardware channel: 1 for a game. VSH's channel 0 is not captured.
    pub const HARDWARE_CHANNEL: u32 = 1;
    /// Each head's flip-flags word after allocation: no flip pending,
    /// as the `lv2_rsx_answers` capture reads both heads.
    pub const HEAD_FLIP_FLAGS: u32 = super::driver_info::FLIP_DONE;
    /// Local RSX memory exposed to a game, as the `lv2_rsx_answers`
    /// capture reads it; libgcm reports the same value as its local
    /// size.
    pub const MEMORY_SIZE: u32 = 0x0EA0_0000;
}

/// Default event-queue parameters for the RSX handler queue.
pub mod event_queue {
    /// RSX handler queue depth. A game holds only the queue's id
    /// (`handler_queue` in the driver-info block) and cannot read its
    /// depth back, so no console capture checks this value.
    pub const SIZE: u32 = 0x20;
}

/// `sys_rsx_context_attribute` package ids (the `package_id` argument).
///
/// No game can check these on the console: the `lv2_rsx_answers`
/// capture shows a game's own raw 674 refused with `CELL_EPERM`, so only
/// the kernel's libgcm-side callers see a package id answered.
pub mod package {
    /// FIFO setup. a3 = initial GET pointer, a4 = initial PUT pointer.
    pub const FIFO_SETUP: u32 = 0x001;
    /// Set flip mode (vsync / hsync).
    pub const FLIP_MODE: u32 = 0x101;
    /// Trigger a flip buffer.
    pub const FLIP_BUFFER: u32 = 0x102;
    /// Set or clear a head's flip-flags word: `a3` is the head, and the
    /// word becomes `(word & a4) | a5`. libgcm_sys.sprx's
    /// `cellGcmSetFlipStatus` sends mask 0 and value
    /// [`super::driver_info::FLIP_DONE`]; `cellGcmResetFlipStatus`
    /// sends mask `!FLIP_DONE` and value 0.
    pub const FLIP_STATUS: u32 = 0x10A;
    /// Record display-buffer metadata.
    pub const SET_DISPLAY_BUFFER: u32 = 0x104;
}

/// `RsxDisplayBuffer` array sizing.
pub mod display_buffer {
    /// Maximum number of display buffer slots per context. The slots are
    /// filled through package [`super::package::SET_DISPLAY_BUFFER`],
    /// which a game cannot send raw, so no console capture checks this
    /// limit.
    pub const COUNT_MAX: usize = 8;
}
