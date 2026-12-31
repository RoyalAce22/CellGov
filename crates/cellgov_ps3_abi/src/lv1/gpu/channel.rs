//! The FIFO words of a GPU context's channel, and the objects that lv1
//! makes for the commands of the channel.
//!
//! A command names an object by a handle.
//!
//! Facts: `topic:lv1.gpu.channel_objects`.

use super::context::{GPU_CONTEXT_SLOTS, GPU_DMA_CONTROL_BYTES};
use super::real_address::GPU_REGISTER_AREA_REAL;

/// The offset of `PUT` in the control registers of a channel. `GET` and
/// `REF` are the next two words [OFW-4.93 lv1 a:0x215468-0x2154C4].
pub const GPU_FIFO_WORDS_OFFSET: u64 = 0x40;

/// The size of `PUT`, `GET` and `REF` together.
pub const GPU_FIFO_WORDS_BYTES: u64 = 12;

/// The real address of `PUT` of the context in slot `slot`.
pub const fn gpu_fifo_words_real(slot: u32) -> u64 {
    GPU_REGISTER_AREA_REAL + slot as u64 * GPU_DMA_CONTROL_BYTES + GPU_FIFO_WORDS_OFFSET
}

/// The word with which lv1 fills the saved words of each channel before the
/// first context [OFW-4.93 lv1 a:0x21CB58-0x21CB90].
pub const GPU_UNUSED_CHANNEL_WORD: u32 = 0xDEAD_BEEF;

const _: () = assert!(GPU_FIFO_WORDS_OFFSET + GPU_FIFO_WORDS_BYTES <= GPU_DMA_CONTROL_BYTES);
const _: () = assert!(GPU_CONTEXT_SLOTS > 0);

/// The class of an engine object of the GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GpuObjectClass {
    /// Class 0x30, the null object.
    Null,
    /// Class 0x39, which copies memory to memory.
    MemoryCopy,
    /// Class 0x3062, the surfaces of a 2D copy.
    Surfaces2d,
    /// Class 0x3089, which copies an image from memory and scales it.
    ScaledImage,
    /// Class 0x308A, which copies an image from the commands.
    ImageFromCpu,
    /// Class 0x309E, a swizzled surface.
    SwizzledSurface,
    /// Class 0x4097, the 3D engine.
    ThreeD,
    /// lv1's own object, whose methods lv1 runs.
    Lv1,
}

impl GpuObjectClass {
    /// The number of the class, or 0 for lv1's own object, which has none.
    pub const fn number(self) -> u32 {
        match self {
            Self::Null => 0x30,
            Self::MemoryCopy => 0x39,
            Self::Surfaces2d => 0x3062,
            Self::ScaledImage => 0x3089,
            Self::ImageFromCpu => 0x308A,
            Self::SwizzledSurface => 0x309E,
            Self::ThreeD => 0x4097,
            Self::Lv1 => 0,
        }
    }
}

/// The handle of lv1's own object [OFW-4.93 lv1 a:0x214248-0x214258].
pub const GPU_LV1_OBJECT_HANDLE: u32 = 0xCAFE_BABE;

/// The handle and the class of each engine object of a context
/// [OFW-4.93 lv1 a:0x21407C-0x214088] [OFW-4.93 lv1 a:0x214098-0x2140D8]
/// [OFW-4.93 lv1 a:0x2140F8-0x214104] [OFW-4.93 lv1 a:0x214128-0x214134]
/// [OFW-4.93 lv1 a:0x214168-0x214174] [OFW-4.93 lv1 a:0x214198-0x2141A4]
/// [OFW-4.93 lv1 a:0x2141D8-0x2141E4] [OFW-4.93 lv1 a:0x214208-0x214214].
///
/// The object 0x31337000 has the null class when a byte of lv1's
/// configuration is not 0. The byte is 0 on the reference console: a release
/// of the 3D class writes its label there, and no other object has the class.
///
/// Facts: `hw.rsx.semaphore_methods.3`.
pub const GPU_ENGINE_OBJECTS: [(u32, GpuObjectClass); 9] = [
    (0, GpuObjectClass::Null),
    (0x3133_7000, GpuObjectClass::ThreeD),
    (0x3133_71C3, GpuObjectClass::Surfaces2d),
    (0x3133_7303, GpuObjectClass::MemoryCopy),
    (0x3133_7808, GpuObjectClass::ImageFromCpu),
    (0x3133_7A73, GpuObjectClass::SwizzledSurface),
    (0x3137_AF00, GpuObjectClass::ScaledImage),
    (0x3137_C0DE, GpuObjectClass::MemoryCopy),
    (GPU_LV1_OBJECT_HANDLE, GpuObjectClass::Lv1),
];

/// The class of the engine object that `handle` names, or `None` when lv1
/// makes no such object.
pub fn gpu_object_class(handle: u32) -> Option<GpuObjectClass> {
    GPU_ENGINE_OBJECTS
        .iter()
        .find(|&&(object, _)| object == handle)
        .map(|&(_, class)| class)
}

/// The memory behind a DMA object that holds semaphores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuSemaphoreArea {
    /// The labels of the context.
    Labels,
    /// The region of device 8, which all contexts share.
    Device8,
}

/// A DMA object over semaphores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuSemaphoreObject {
    /// The handle.
    pub handle: u32,
    /// The memory.
    pub area: GpuSemaphoreArea,
    /// Whether lv1 makes the object with read and write rights. The others
    /// have read rights.
    pub writable: bool,
}

/// The size of the memory behind each DMA object over semaphores
/// [OFW-4.93 lv1 a:0x2145A0-0x2145B0] [OFW-4.93 lv1 a:0x2145E8-0x2145F8].
pub const GPU_SEMAPHORE_AREA_BYTES: u32 = 0x1000;

/// The DMA objects over semaphores of a context, by handle
/// [OFW-4.93 lv1 a:0x2145DC-0x214620] [OFW-4.93 lv1 a:0x214594-0x2145D8].
pub const GPU_SEMAPHORE_OBJECTS: [GpuSemaphoreObject; 4] = [
    GpuSemaphoreObject {
        handle: 0x5661_6660,
        area: GpuSemaphoreArea::Device8,
        writable: true,
    },
    GpuSemaphoreObject {
        handle: 0x5661_6661,
        area: GpuSemaphoreArea::Device8,
        writable: false,
    },
    GpuSemaphoreObject {
        handle: 0x6660_6660,
        area: GpuSemaphoreArea::Labels,
        writable: true,
    },
    GpuSemaphoreObject {
        handle: 0x6661_6661,
        area: GpuSemaphoreArea::Labels,
        writable: false,
    },
];

/// The DMA object over semaphores that `handle` names, or `None` for any
/// other handle.
pub fn gpu_semaphore_object(handle: u32) -> Option<GpuSemaphoreObject> {
    GPU_SEMAPHORE_OBJECTS
        .into_iter()
        .find(|object| object.handle == handle)
}

/// The first and the last handle of each run of the other DMA objects of a
/// context: the memory of the GPU, the memory of the partition, the
/// notifiers and the reports [OFW-4.93 lv1 a:0x212F88-0x21322C]
/// [OFW-4.93 lv1 a:0x2144F4-0x214528] [OFW-4.93 lv1 a:0x214658-0x21467C].
///
/// lv1 makes 0x13378080, 0x13378086, 0xBAD68000, 0xFEED0003 and 0xFEED0004
/// only for some system modes, and the table holds them for each mode. The
/// object of a display buffer is missing here: lv1 makes its handle from the
/// buffer and the channel [OFW-4.93 lv1 a:0x213DBC-0x213E2C].
pub const GPU_OTHER_DMA_OBJECTS: [(u32, u32); 7] = [
    (0x1337_8080, 0x1337_8080),
    (0x1337_8086, 0x1337_8086),
    (0x6660_4200, 0x6660_420F),
    (0x6662_6660, 0x6662_6660),
    (0xBAD6_8000, 0xBAD6_8000),
    (0xFEED_0000, 0xFEED_0001),
    (0xFEED_0003, 0xFEED_0004),
];

/// Whether `handle` names an engine object or a DMA object in the tables of
/// this module. [`GPU_OTHER_DMA_OBJECTS`] says how these differ from the
/// objects that lv1 makes.
pub fn gpu_object_exists(handle: u32) -> bool {
    gpu_object_class(handle).is_some()
        || gpu_semaphore_object(handle).is_some()
        || GPU_OTHER_DMA_OBJECTS
            .iter()
            .any(|&(first, last)| (first..=last).contains(&handle))
}

#[cfg(test)]
#[path = "tests/channel_tests.rs"]
mod tests;
