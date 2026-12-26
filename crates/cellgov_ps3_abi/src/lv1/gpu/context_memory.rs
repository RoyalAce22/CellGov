//! What lv1 writes in the driver info block and the reports of a GPU
//! context, and in the region of device 1.
//!
//! The offsets of the driver info block that LV2 programs also read are in
//! [`crate::lv2::rsx::driver_info`].
//!
//! Facts: `topic:lv1.gpu.driver_info_block`, `topic:lv1.gpu.initial_reports`,
//! `lv1.gpu.open_outlets.2`.

/// The size of the part of the driver info block that lv1 clears for a new
/// context, and fills with 0xFF when it frees the context
/// [OFW-4.93 lv1 a:0x2147B0-0x2147D8] [OFW-4.93 lv1 a:0x2158A4-0x2158B4].
pub const GPU_DRIVER_INFO_CLEARED_BYTES: u64 = 0x2BA0;

/// The offset in the driver info block of the count of tile units of the
/// context's memory allocation [OFW-4.93 lv1 a:0x2148AC-0x21490C].
pub const GPU_DRIVER_INFO_TILE_UNITS: usize = 0x18;

/// The offset in the driver info block of the count of zcull units of the
/// context's memory allocation [OFW-4.93 lv1 a:0x2148AC-0x21490C].
pub const GPU_DRIVER_INFO_ZCULL_UNITS: usize = 0x1C;

/// The offset in the driver info block of the r4 amount of the context's
/// memory allocation [OFW-4.93 lv1 a:0x214910-0x21492C].
pub const GPU_DRIVER_INFO_R4_AMOUNT: usize = 0x20;

/// The offset in the driver info block of the r5 amount of the context's
/// memory allocation [OFW-4.93 lv1 a:0x214910-0x21492C].
pub const GPU_DRIVER_INFO_R5_AMOUNT: usize = 0x24;

/// The offset in the driver info block of three bytes that count units of
/// the GPU chip [OFW-4.93 lv1 a:0x214930-0x2149D0].
pub const GPU_DRIVER_INFO_UNIT_COUNTS: usize = 0x28;

/// The offset in the driver info block of the handle of the video DMA object
/// [OFW-4.93 lv1 a:0x214A34-0x214AD8].
pub const GPU_DRIVER_INFO_VIDEO_DMA: usize = 0x78;

/// The offset in the driver info block of the id of the context's irq
/// outlet [OFW-4.93 lv1 a:0x213644-0x213654].
pub const GPU_DRIVER_INFO_OUTLET: usize = 0x12B8;

/// The offset in the driver info block of the interrupt cause word
/// [OFW-4.93 lv1 a:0x213658].
pub const GPU_DRIVER_INFO_CAUSES: usize = 0x12BC;

/// The offset in the driver info block of the interrupt cause mask
/// [OFW-4.93 lv1 a:0x213668] [OFW-4.93 lv1 a:0x213684].
pub const GPU_DRIVER_INFO_CAUSE_MASK: usize = 0x12C0;

/// The bit of the system mode for which a context starts with a cause mask
/// of 0 in place of one with each bit set
/// [OFW-4.93 lv1 a:0x214F64-0x214F6C] [OFW-4.93 lv1 a:0x214FF8-0x215000].
pub const GPU_CONTEXT_CAUSES_MASKED: u64 = 0x800;

/// The bit of the system mode for which lv1 clears
/// [`GPU_CONTEXT_MODE_CLEARED`] in the mode that the context keeps
/// [OFW-4.93 lv1 a:0x214F24-0x214F3C].
pub const GPU_CONTEXT_MODE_CLEARS: u64 = 0x8;

/// The bit that [`GPU_CONTEXT_MODE_CLEARS`] clears.
pub const GPU_CONTEXT_MODE_CLEARED: u64 = 0x40;

/// The bit of the system mode for which a context has the DMA object of
/// the handle [`GPU_VIDEO_DMA_HANDLE`] [OFW-4.93 lv1 a:0x21303C-0x213044].
pub const GPU_CONTEXT_VIDEO_DMA: u64 = 0x20;

/// The handle at [`GPU_DRIVER_INFO_VIDEO_DMA`] in the driver info block of
/// a context with the mode bit [`GPU_CONTEXT_VIDEO_DMA`]
/// [OFW-4.93 lv1 a:0x213200-0x213228].
pub const GPU_VIDEO_DMA_HANDLE: u32 = 0xBAD6_8000;

/// The DMA object handles that each driver info block holds, by the offset
/// of the word.
///
/// Facts: `topic:lv1.gpu.driver_info_block`,
/// `lv2.rsx.driver_info.words_0x58_to_0x5c`,
/// `lv2.rsx.driver_info.words_0x64_to_0x6c`,
/// `lv2.rsx.driver_info.words_0x70_to_0x74`.
pub const GPU_DRIVER_INFO_DMA_HANDLES: [(usize, u32); 7] = [
    (0x58, 0xFEED_0000),
    (0x5C, 0xFEED_0001),
    (0x64, 0x6660_6660),
    (0x68, 0x6661_6661),
    (0x6C, 0x6662_6660),
    (0x70, 0x5661_6660),
    (0x74, 0x5661_6661),
];

/// The handles of the engine objects that each driver info block holds, by
/// the offset of the word.
///
/// Facts: `topic:lv1.gpu.driver_info_block`.
pub const GPU_DRIVER_INFO_ENGINE_HANDLES: [(usize, u32); 9] = [
    (0x458, 0),
    (0x45C, 0x3133_7000),
    (0x460, 0x3133_7303),
    (0x464, 0x3137_C0DE),
    (0x468, 0x3133_7A73),
    (0x46C, 0x3133_71C3),
    (0x470, 0x3137_AF00),
    (0x474, 0x3133_7808),
    (0x478, 0xCAFE_BABE),
];

/// The offset in the driver info block of the first of the 16 handles of
/// the notifiers [OFW-4.93 lv1 a:0x214A10-0x214A30].
pub const GPU_DRIVER_INFO_NOTIFIERS: usize = 0x858;

/// The handle of the first notifier. Each next one has the next handle
/// [OFW-4.93 lv1 a:0x2144F4-0x214534] [OFW-4.93 lv1 a:0x213048-0x213094].
pub const GPU_NOTIFIER_HANDLE: u32 = 0x6660_4200;

/// The count of notifier handles in the driver info block.
pub const GPU_NOTIFIERS: u32 = 16;

/// The offset in the driver info block of the start of the context's
/// memory in the local memory of the GPU
/// [OFW-4.93 lv1 a:0x214B80-0x214BCC].
pub const GPU_DRIVER_INFO_MEMORY_START: usize = 0x2B5C;

/// The offset in the driver info block of the bus address of the context's
/// I/O window [OFW-4.93 lv1 a:0x214BC4-0x214BD0].
pub const GPU_DRIVER_INFO_IO_WINDOW: usize = 0x2B60;

/// The offset in the driver info block of bits 8 to 16 of GPU register
/// 0x1540, a halfword, and then bits 0 to 7, a byte
/// [OFW-4.93 lv1 a:0x214BD4-0x214BF8].
pub const GPU_DRIVER_INFO_UNIT_MASKS: usize = 0x2B64;

/// The byte at +0x2A of the driver info block: the low two bits of GPU
/// register 0x100200, plus 1 [OFW-4.93 lv1 a:0x2149AC-0x2149D0].
///
/// The value is that of the reference console.
///
/// Source: `rsx_driver_info_units`.
pub const GPU_MEMORY_PARTITIONS: u8 = 2;

/// The four words that lv1 repeats through the labels of a new context
/// [OFW-4.93 lv1 a:0x214548-0x214590].
pub const GPU_LABEL_PATTERN: [u32; 4] = [0x1337_C0D3, 0x1337_BABE, 0x1337_BEEF, 0x1337_F001];

/// The size of the labels at the start of a context's reports
/// [OFW-4.93 lv1 a:0x214558-0x214590].
pub const GPU_LABELS_BYTES: u64 = 0x1000;

/// The offset in the reports of the first notifier's memory
/// [OFW-4.93 lv1 a:0x214474-0x21447C].
pub const GPU_REPORTS_NOTIFY_OFFSET: u64 = 0x1000;

/// The four words of each 16-byte entry of a notifier's memory in a new
/// context [OFW-4.93 lv1 a:0x2144B0-0x2144F0].
pub const GPU_NOTIFY_ENTRY: [u32; 4] = [u32::MAX, u32::MAX, 0, 0];

/// The size of the memory of the 8 notifiers in the reports, 64 bytes for
/// each one [OFW-4.93 lv1 a:0x2144B0-0x214534].
pub const GPU_NOTIFY_BYTES: u64 = 8 * 64;

/// The offset in the reports of the first report
/// [OFW-4.93 lv1 a:0x214470-0x214480].
pub const GPU_REPORTS_REPORT_OFFSET: u64 = 0x1400;

/// The four words of each report in a new context
/// [OFW-4.93 lv1 a:0x214624-0x214654].
pub const GPU_REPORT_ENTRY: [u32; 4] = [u32::MAX, u32::MAX, 0, u32::MAX];

/// The size of the 2048 reports of a context
/// [OFW-4.93 lv1 a:0x214628-0x214654].
pub const GPU_REPORT_ENTRIES_BYTES: u64 = 2048 * 16;

/// The offset in the region of device 1 of a word that holds the driver
/// version [OFW-4.93 lv1 a:0x21F5D8-0x21F5E0].
pub const GPU_DEVICE_1_VERSION_OFFSET: u64 = 0x10;

/// The size of the part of the region of device 1 that lv1 writes when it
/// opens the GPU: the ids of the two irq outlets of the open, and the
/// driver version.
///
/// Facts: `lv1.gpu.open_outlets.2`, `lv1.gpu.open_outlets.version`.
pub const GPU_DEVICE_1_WRITTEN_BYTES: u64 = GPU_DEVICE_1_VERSION_OFFSET + 4;

/// The ID in the microtest suite of the console capture that holds the
/// first 0x12F8 bytes of the driver info block of a game's context, after
/// libgcm started.
pub const GPU_DRIVER_INFO_CAPTURE: &str = "lv2_rsx_answers";
