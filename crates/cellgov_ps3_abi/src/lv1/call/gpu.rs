//! The numbers of the GPU hypercalls.

/// `gpu_open`: one input and no output.
/// - r3 is the input, which lv1 keeps in its GPU object.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x20E908] reads the input in this
/// form; see [`crate::lv1::gpu`].
pub const GPU_OPEN: u64 = 210;

/// `gpu_device_map`: map a device of the GPU in the partition.
/// - r3 is the number of the device.
///
/// On success, the outputs:
/// - r4 is the logical partition address of the device's region.
/// - r5 is the size of the region in bytes.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x20DB58] reads the input in this
/// form; see [`crate::lv1::gpu::gpu_device_bytes`].
pub const GPU_DEVICE_MAP: u64 = 212;

/// `gpu_device_unmap`: remove the region of a GPU device from the
/// partition.
/// - r3 is the number of the device.
///
/// The call has no output. The lv1 handler [OFW-4.93 lv1 a:0x20D774] reads
/// the input in this form; see [`crate::lv1::gpu::GPU_DEVICE_UNMAP_R3`].
pub const GPU_DEVICE_UNMAP: u64 = 213;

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

/// `gpu_memory_free`: free GPU local memory of the partition.
/// - r3 is the handle of an allocation of [`GPU_MEMORY_ALLOCATE`].
///
/// The call has no output. The lv1 handler [OFW-4.93 lv1 a:0x20F174] reads
/// the input in this form; see [`crate::lv1::gpu::GPU_MEMORY_FREE_R3`].
pub const GPU_MEMORY_FREE: u64 = 216;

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

/// `gpu_context_free`: free a GPU context.
/// - r3 is a context handle of [`GPU_CONTEXT_ALLOCATE`].
///
/// The call has no output. The lv1 handler [OFW-4.93 lv1 a:0x20FD78] reads
/// the input in this form; see [`crate::lv1::gpu::GPU_CONTEXT_FREE_R3`].
pub const GPU_CONTEXT_FREE: u64 = 218;

/// `gpu_context_iomap`: map memory of the partition in the I/O window of
/// a GPU context, or clear mappings there.
///
/// The inputs:
/// - r3 is a context handle of [`GPU_CONTEXT_ALLOCATE`].
/// - r4 is the offset in the I/O window.
/// - r5 is the logical partition address of the memory.
/// - r6 is the size in bytes.
/// - r7 is the IOPTE flags. The value 0 asks for
///   [`crate::lv1::gpu::GPU_CONTEXT_IOMAP_DEFAULT_FLAGS`]. Other flags with
///   no page protection bit clear the mappings.
///
/// The call has no output. The lv1 handler [OFW-4.93 lv1 a:0x20D060] reads
/// the inputs in this form; see [`crate::lv1::gpu::GpuIoWindow`].
pub const GPU_CONTEXT_IOMAP: u64 = 221;

/// `gpu_context_attribute`: run one operation on a GPU context, or on the
/// GPU state that the contexts share.
///
/// The inputs:
/// - r3 is a context handle of [`GPU_CONTEXT_ALLOCATE`].
/// - r4 is the operation. lv1 reads its low word.
/// - r5 to r8 are the arguments of the operation.
///
/// The call has no output. The lv1 handler [OFW-4.93 lv1 a:0x210ACC] reads
/// the inputs in this form; see
/// [`crate::lv1::gpu::GPU_ATTRIBUTE_FIFO_SETUP`] and the operations after
/// it.
pub const GPU_CONTEXT_ATTRIBUTE: u64 = 225;

/// `gpu_context_intr`: get the interrupt causes of a GPU context and clear
/// them.
/// - r3 is a context handle of [`GPU_CONTEXT_ALLOCATE`].
///
/// On success, r4 holds the causes, one bit for each cause. The lv1
/// handler [OFW-4.93 lv1 a:0x20CB08] reads the input in this form; see
/// [`crate::lv1::gpu::GPU_CONTEXT_INTR_R3`].
pub const GPU_CONTEXT_INTR: u64 = 227;

/// `gpu_attribute`: run one operation on the GPU, with no context.
///
/// The inputs:
/// - r3 is the operation.
/// - r4 to r7 are the arguments of the operation.
///
/// The call has no output, but the operations 0x202, 0x401 and 0x403 return
/// a value in r3 [OFW-4.93 lv1 a:0x210834-0x210844]
/// [OFW-4.93 lv1 a:0x210A18-0x210A3C] [OFW-4.93 lv1 a:0x21074C-0x210760].
/// The lv1 handler [OFW-4.93 lv1 a:0x21027C] reads the inputs in this form;
/// see [`crate::lv1::gpu::GPU_DISPLAY_OUTPUT`] and the operations after it.
pub const GPU_ATTRIBUTE: u64 = 228;

/// `gpu_get_info`: get four values that describe the GPU.
/// - r3 is the mode. lv1 reads its low word.
///
/// On success, r4 to r7 hold the values. The lv1 handler
/// [OFW-4.93 lv1 a:0x20E394] reads the input in this form; see
/// [`crate::lv1::gpu::GPU_INFO_CLOCKS_AND_UNITS`] and the modes before it.
pub const GPU_GET_INFO: u64 = 230;
