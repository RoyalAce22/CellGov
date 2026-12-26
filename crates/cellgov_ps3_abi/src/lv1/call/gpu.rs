//! The numbers of the GPU hypercalls.

/// `gpu_open`: one input and no output.
/// - r3 is the input, which lv1 keeps in its GPU object.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x20E908] reads the input in this
/// form; see [`crate::lv1::gpu`].
pub const GPU_OPEN: u64 = 210;

/// `gpu_memory_allocate`: allocate GPU local memory for the partition.
///
/// The inputs:
/// - r3 is the size in bytes, a multiple of 1 MB. The value 0 asks for
///   all the memory that a partition can allocate.
/// - r4 to r7 are the amounts of four other GPU resources.
///
/// On success, r4 holds the memory handle and r5 the logical partition
/// address of the memory. The lv1 handler [OFW-4.93 lv1 a:0x20EC9C] reads
/// the inputs in this form; see [`crate::lv1::gpu::GPU_MEMORY_RESOURCES`].
pub const GPU_MEMORY_ALLOCATE: u64 = 214;

/// `gpu_context_allocate`: allocate a GPU context for the partition.
///
/// The inputs:
/// - r3 is the handle of an allocation of [`GPU_MEMORY_ALLOCATE`].
/// - r4 is the system mode.
///
/// On success, the outputs:
/// - r4 is the context handle.
/// - r5 is the logical partition address of the channel's control
///   registers.
/// - r6 is the logical partition address of the driver info block.
/// - r7 is the logical partition address of the reports.
/// - r8 is the size of the reports in bytes.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x20F5BC] reads the inputs in this
/// form; see [`crate::lv1::gpu::GPU_CONTEXT_SLOTS`].
pub const GPU_CONTEXT_ALLOCATE: u64 = 217;
