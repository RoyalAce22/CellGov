//! The methods of the GPU's engine objects, sorted by what a program can
//! see of them.
//!
//! CellGov draws no picture. A method that changes only the picture has no
//! effect here, and [`changes_only_the_picture`] says which methods these
//! are. The GPU channel in `cellgov_core` models a few other methods, such as
//! the semaphore methods, and refuses the rest. [`memory_method`] names the
//! memory that a refused method writes.
//!
//! The ps3dev image's `rsx/nv40.h` names most of the methods. The 3D
//! rows that it does not name are in `UNLISTED_3D` and
//! [`UNNAMED_3D_METHODS`].

use crate::lv1::gpu::GpuObjectClass;

/// A run of methods at consecutive offsets, 4 bytes apart.
struct Run {
    /// The offset of the first method.
    first: u16,
    /// The number of methods.
    count: u16,
}

impl Run {
    const fn holds(&self, method: u16) -> bool {
        method.is_multiple_of(4) && method >= self.first && method - self.first < 4 * self.count
    }
}

/// The methods from `first` to `last`, both included.
const fn run(first: u16, last: u16) -> Run {
    Run {
        first,
        count: (last - first) / 4 + 1,
    }
}

const fn one(method: u16) -> Run {
    run(method, method)
}

/// The 3D methods that start a drawing or a clear.
///
/// On the console, the target of the drawing then holds the picture. In
/// CellGov, each byte of the target keeps its value, in the local memory of
/// the GPU and in main memory.
const DRAWING_3D: &[Run] = &[
    // The clear of the zcull surface.
    one(0x1438),
    // The start and the end of a drawing, and its vertices and indices.
    run(0x1808, 0x1824),
    // The clear of the render targets.
    one(0x1D94),
];

/// The 3D methods that set the state of a drawing.
const STATE_3D: &[Run] = &[
    // No operation, and the wait for an idle engine.
    one(0x0100),
    one(0x0110),
    // The DMA objects of the notifier, the textures, the render targets,
    // the vertices and the reports.
    run(0x0180, 0x018C),
    run(0x0194, 0x01A0),
    run(0x01A8, 0x01B8),
    // The render targets.
    run(0x0200, 0x0220),
    one(0x022C),
    run(0x0234, 0x023C),
    run(0x0280, 0x028C),
    // The window, the per-fragment tests, the blending and the depth range.
    one(0x02B8),
    run(0x02C0, 0x02FC),
    run(0x0300, 0x0388),
    run(0x0394, 0x0398),
    one(0x03B0),
    run(0x03B8, 0x03FC),
    run(0x08C0, 0x08C4),
    run(0x08CC, 0x08D8),
    // The fragment program and the vertex textures.
    one(0x08E4),
    run(0x0900, 0x097C),
    // The viewport, the polygon offset and the depth test.
    run(0x0A00, 0x0A04),
    run(0x0A20, 0x0A3C),
    run(0x0A60, 0x0A7C),
    // The vertex attributes, the texture controls and the vertex program.
    run(0x0A80, 0x0AFC),
    run(0x0B00, 0x0B5C),
    run(0x0B80, 0x0BFC),
    one(0x142C),
    run(0x1478, 0x14FC),
    run(0x1680, 0x16BC),
    run(0x1710, 0x1714),
    run(0x1740, 0x177C),
    // The count of drawn pixels and the zcull statistics, which only a
    // report shows.
    one(0x17CC),
    one(0x1804),
    // The polygon modes, the culling and the textures.
    run(0x1828, 0x185C),
    run(0x1880, 0x19FC),
    run(0x1A00, 0x1BFC),
    run(0x1C00, 0x1CFC),
    one(0x1D60),
    run(0x1D78, 0x1D7C),
    run(0x1D84, 0x1D90),
    run(0x1DAC, 0x1DB8),
    // The condition of a drawing, the zcull controls, the upload of the
    // vertex program and the branch bits.
    run(0x1E98, 0x1EAC),
    run(0x1EE0, 0x1EE8),
    run(0x1EF8, 0x1F3C),
    one(0x1FC0),
    one(0x1FD8),
    one(0x1FE0),
    run(0x1FEC, 0x1FF8),
];

/// The 3D methods that set the state of a drawing and that `rsx/nv40.h`
/// does not name.
///
/// The envytools database names 0x190, 0x2BC, 0x1450, 0x1454, 0x145C, 0x173C
/// and 0x1E94. The others have the `NV4097_` names of the public header
/// `rpcs3/Emu/RSX/gcm_enums.h`, such as `NV4097_SET_SPECULAR_ENABLE`.
const UNLISTED_3D: &[Run] = &[
    // The DMA object of the state.
    one(0x0190),
    // The type of the window clip.
    one(0x02BC),
    // The center of a point, and the last two texture coordinate controls.
    one(0x0A0C),
    run(0x0B60, 0x0B64),
    // The specular light, the fragment program registers, the vertex of a
    // flat shade and the edge flag.
    one(0x1428),
    run(0x1450, 0x1454),
    one(0x145C),
    // The base offset and the base index of the vertices.
    run(0x1738, 0x173C),
    // The depth of the textures 8 to 15.
    run(0x1860, 0x187C),
    // The limits of the vertex constants, the surface compression, the
    // rectangle of a clear and the clip id test.
    one(0x1D64),
    one(0x1D80),
    run(0x1D98, 0x1D9C),
    one(0x1DA4),
    // The mode of the vertex program.
    one(0x1E94),
    // The attributes of the fragment program and the texture fetches.
    run(0x1FC4, 0x1FD4),
    one(0x1FE8),
];

/// The 3D methods that the 4.93 shell queues and that no public source
/// explains, each with the one argument that the shell sends.
///
/// `rsx/nv40.h` gives the methods from 0x400 a number for a name, and no
/// source names the others. On the console, none of them with this argument
/// changes a label, a notifier, a report or a word of the host memory that
/// holds no command, and the commands after it run. CellGov takes each one
/// as a method that changes only the picture. No capture looked at the local
/// memory of the GPU or at another argument.
///
/// Facts: `topic:vsh.gpu_commands`, `hw.rsx.unnamed_methods.no_store`.
pub const UNNAMED_3D_METHODS: [(u16, u32); 39] = {
    let mut rows = [(0, 0x0000_7421); 39];
    let targets = [
        (0x0224, 0x80),
        (0x0228, 0x100),
        (0x0230, 0),
        (0x0240, 0xFFFF),
        (0x0244, 0),
        (0x0248, 0),
        (0x024C, 0),
    ];
    let mut row = 0;
    while row < targets.len() {
        rows[row] = targets[row];
        row += 1;
    }
    let weights = [
        0x9AAB_AA98,
        0x6666_6789,
        0x9876_6666,
        0x89AA_BAA9,
        0x9999_9999,
        0x8888_8889,
        0x9888_8888,
        0x9999_9999,
        0x5667_6654,
        0x3333_3345,
        0x5433_3333,
        0x4566_7665,
        0xAABB_BA99,
        0x6666_7899,
        0x9987_6666,
        0x99AB_BBAA,
    ];
    let mut index = 0;
    while index < 2 * weights.len() {
        rows[row].0 = 0x0400 + 4 * index as u16;
        if index >= weights.len() {
            rows[row].1 = weights[index - weights.len()];
        }
        row += 1;
        index += 1;
    }
    rows
};

/// The methods that set the state of a memory copy.
const STATE_MEMORY_COPY: &[Run] = &[one(0x0100), run(0x0180, 0x0188), run(0x030C, 0x0324)];

const STATE_SURFACES_2D: &[Run] = &[one(0x0100), run(0x0180, 0x0188), run(0x0300, 0x030C)];

const STATE_SWIZZLED_SURFACE: &[Run] = &[one(0x0100), run(0x0180, 0x0184), run(0x0300, 0x0304)];

/// The methods that set the state of an image from the CPU.
const STATE_IMAGE_FROM_CPU: &[Run] = &[one(0x0100), run(0x0180, 0x019C), run(0x02F8, 0x030C)];

/// The methods that set the state of a scaled image, except
/// [`NV3089_CLIP_SIZE`] and [`NV3089_IMAGE_OUT_SIZE`]. The channel keeps
/// those two sizes, because they decide whether a copy moves a pixel.
const STATE_SCALED_IMAGE: &[Run] = &[
    one(0x0100),
    run(0x0180, 0x0198),
    run(0x02FC, 0x0308),
    one(0x0310),
    run(0x0318, 0x031C),
    run(0x0400, 0x0408),
];

/// Whether `method` of an object of `class` with the argument `argument`
/// changes only the picture.
///
/// CellGov gives such a method no effect. On the console, a drawing or a
/// clear also writes its target, which a program can read. `argument` counts
/// only for a method in [`UNNAMED_3D_METHODS`].
pub fn changes_only_the_picture(class: GpuObjectClass, method: u16, argument: u32) -> bool {
    let holds = |runs: &[Run]| runs.iter().any(|run| run.holds(method));
    match class {
        GpuObjectClass::ThreeD => {
            holds(DRAWING_3D)
                || holds(STATE_3D)
                || holds(UNLISTED_3D)
                || UNNAMED_3D_METHODS.contains(&(method, argument))
        }
        GpuObjectClass::MemoryCopy => holds(STATE_MEMORY_COPY),
        GpuObjectClass::Surfaces2d => holds(STATE_SURFACES_2D),
        GpuObjectClass::SwizzledSurface => holds(STATE_SWIZZLED_SURFACE),
        GpuObjectClass::ImageFromCpu => holds(STATE_IMAGE_FROM_CPU),
        GpuObjectClass::ScaledImage => holds(STATE_SCALED_IMAGE),
        GpuObjectClass::Null | GpuObjectClass::Lv1 => false,
    }
}

/// What `method` of an object of `class` writes in memory that a program
/// can read, for the refusal of that method.
///
/// `None` means that the function knows no such write, or that the channel
/// models the write.
pub fn memory_method(class: GpuObjectClass, method: u16) -> Option<&'static str> {
    use GpuObjectClass as Class;
    match (class, method) {
        (Class::Null | Class::Lv1, _) => None,
        (_, 0x0104) => Some("a notifier"),
        (Class::ThreeD, 0x17C8) => Some("the reset of a report counter"),
        (Class::ThreeD, 0x1800) => Some("a report"),
        (Class::ThreeD, 0x1D74) => Some("a semaphore after the texture reads"),
        (Class::MemoryCopy, 0x0328) => Some("the bytes of a memory copy"),
        (Class::ImageFromCpu, 0x0400..) => Some("the pixels of an image from the commands"),
        (Class::ScaledImage, 0x040C) => Some("the pixels of a scaled image"),
        _ => None,
    }
}

/// The method that binds an object to its subchannel. The
/// `hw/fifo/puller` chapter of envytools describes it.
pub const BIND_OBJECT: u16 = 0;

/// The number of methods in the cache between the FIFO and the channel.
///
/// Facts: `lv1.gpu.channel_objects.setup_cache`.
pub const METHOD_CACHE: usize = 512;

/// The number of subchannels of a channel.
pub const SUBCHANNELS: usize = 8;

/// The methods whose argument is the handle of an object, in each class. The
/// channel looks the handle up, and an unknown one is an error. The
/// `hw/fifo/puller` chapter of envytools describes the rule.
pub const HANDLE_METHODS: core::ops::Range<u16> = 0x0180..0x0200;

/// The 3D method that selects the DMA object of its semaphores.
/// `rsx/nv40.h` names it `NV40TCL_DMA_FENCE`.
pub const NV4097_SET_CONTEXT_DMA_SEMAPHORE: u16 = 0x01A4;

/// The scaled image method that sets the clip size, with the width in the low
/// half and the height in the high half.
pub const NV3089_CLIP_SIZE: u16 = 0x030C;

/// The scaled image method that sets the output size, as
/// [`NV3089_CLIP_SIZE`] does.
pub const NV3089_IMAGE_OUT_SIZE: u16 = 0x0314;

/// The scaled image method that sets the first input pixel and starts the
/// copy.
pub const NV3089_IMAGE_IN: u16 = 0x040C;

/// Whether an image of the size word `size` holds no pixel.
pub const fn image_is_empty(size: u32) -> bool {
    size & 0xFFFF == 0 || size >> 16 == 0
}

#[cfg(test)]
#[path = "tests/rsx_method_tests.rs"]
mod tests;
