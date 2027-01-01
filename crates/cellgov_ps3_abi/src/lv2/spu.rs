//! Layouts, limits and event codes for LV2 SPU syscalls.

/// Maximum bytes that `sys_spu_image_open` scans for a NUL.
/// The syscall returns `CELL_ENOENT` if the scan finds no NUL.
// Source: `spu_image_segments`.
pub const IMAGE_PATH_MAX: usize = 1024;

/// Maximum bytes per path component.
/// `sys_spu_image_open` returns `CELL_ENAMETOOLONG` for a longer component.
// Source: `spu_image_segments`.
pub const IMAGE_PATH_NAME_MAX: usize = 255;

/// The bits of an SPU thread's signal configuration: bit 0 puts
/// signal-notification register 1 in OR mode, bit 1 register 2.
/// `sys_spu_thread_set_spu_cfg` refuses a value with any other bit set,
/// as the `spu_signal_mbox_edges` capture shows for 4.
///
/// [CBEA p:239 s:16.4] each signal-notification register either overwrites its contents or ORs the data written into them.
pub const SPU_CFG_SIGNAL_MODE_BITS: u64 = 0b11;

/// Local-store size in bytes at the width of the kernel's 32-bit image
/// fields; it bounds segment placement.
///
/// [CBE-Handbook p:64 s:3.1.1] each SPE local store is 256 KB.
pub const LS_SIZE: u32 = crate::hw::spu::SPU_LS_SIZE as u32;

/// Effective-address window for the threads of an SPU thread group.
/// Slot `n` takes `STRIDE` bytes from `BASE + n * STRIDE`.
/// The local store starts at offset zero and the problem-state area starts at `PROBLEM_STATE`.
///
/// Facts: `lv2.spu.thread_window_local_store`, `lv2.spu.thread_window_signal`.
pub mod thread_window {
    /// The window's first effective address.
    pub const BASE: u64 = 0xF000_0000;
    /// The bytes each thread slot takes.
    pub const STRIDE: u64 = 0x10_0000;
    /// The offset of a slot's problem-state area; its local store is at
    /// offset 0.
    pub const PROBLEM_STATE: u64 = 0x4_0000;
}

/// Effective-address window for Raw SPUs.
/// Raw SPU `id` takes `STRIDE` bytes from `BASE + id * STRIDE`.
/// The local store starts at offset zero and the problem-state area starts at `PROBLEM_STATE`.
///
/// Source: `spu_raw_status`.
pub mod raw_window {
    /// The window's first effective address.
    pub const BASE: u64 = 0xE000_0000;
    /// The bytes each Raw SPU takes.
    pub const STRIDE: u64 = 0x10_0000;
    /// The offset of a Raw SPU's problem-state area; its local store is
    /// at offset 0.
    pub const PROBLEM_STATE: u64 = 0x4_0000;
}

/// The arguments the Raw SPU calls (150-154, 160, 161, 163, 196, 197,
/// 199) take and the values they hand back.
// The console capture of tests/micro/spu/spu_raw_lifecycle shows each one.
pub mod raw_spu {
    /// An interrupt class whose tag, mask and status a process may
    /// reach: class 0, the error interrupts.
    ///
    /// [CBEA p:274 s:21.7.1] class 0 holds the SPU error, DMA command and DMA alignment interrupts.
    pub const CLASS_ERROR: u32 = 0;
    /// The other class a process may reach: class 2, the application
    /// interrupts. Class 1 belongs to the kernel, and a call naming it
    /// answers `CELL_EINVAL`.
    ///
    /// [CBEA p:275 s:21.7.2] class 1 holds the MFC translation and address-compare interrupts.
    /// [CBEA p:276 s:21.7.3] class 2 holds the mailbox, stop-and-signal and tag-group interrupts.
    pub const CLASS_APPLICATION: u32 = 2;
    /// The `SPU_Cfg` bits `sys_raw_spu_set_spu_cfg` keeps; the console
    /// reads back 0 after a write of 4.
    ///
    /// [CBEA p:239 s:16.4] bits 62 and 63 of SPU_Cfg, its two lowest bits, set the two signal-notification modes.
    pub const CFG_MASK: u32 = 0x3;
    /// The class 2 status bit B, the SPU mailbox threshold interrupt.
    /// The console reads it set on a Raw SPU that never ran, and set
    /// again straight after a write that clears every bit.
    ///
    /// [CBEA p:276 s:21.7.3] bit 59, B, is the SPU mailbox threshold interrupt status.
    pub const INT_STAT_MAILBOX_THRESHOLD: u64 = 0x10;
    /// The class 2 status bit S, set when the SPU stops at a
    /// stop-and-signal instruction.
    ///
    /// [CBEA p:276 s:21.7.3] bit 62, S, is the SPU stop-and-signal instruction trap status.
    pub const INT_STAT_STOP_AND_SIGNAL: u64 = 0x2;
    /// The class 2 status bit M, set by a write to the SPU's outbound
    /// interrupt mailbox.
    ///
    /// [CBEA p:276 s:21.7.3] bit 63, M, is the mailbox interrupt status.
    pub const INT_STAT_MAILBOX: u64 = 0x1;
    /// The class 0 status bit SE, set when the SPU stops at an invalid
    /// instruction or an illegal channel access. The console latches it
    /// with the class 0 mask at 0.
    ///
    /// [CBEA p:274 s:21.7.1] bit 61, SE, is the SPU error interrupt status.
    /// [CBEA p:264 s:21.5.1] an illegal channel access and an invalid instruction each set SE.
    pub const INT_STAT_SPU_ERROR: u64 = 0x4;
    /// The top byte of every interrupt tag the console hands back.
    pub const INTERRUPT_TAG_KIND: u32 = 0x0A00_0000;
    /// The distance between two interrupt tags created in turn.
    pub const INTERRUPT_TAG_STEP: u32 = 0x100;
}

/// The `sys_spu_thread_attribute` record: the address of the name, `nsize`,
/// then `option`, each a big-endian 32-bit word.
pub mod thread_attr {
    /// Offset of the `option` word.
    pub const OPTION_OFFSET: u32 = 8;
}

/// The 16-byte `sys_spu_image` record `sys_spu_thread_initialize`
/// reads: `type`, `entry_point`, `segs`, `nsegs`, each a big-endian
/// 32-bit word.
// The console capture of tests/micro/spu/spu_image_segments shows the user
// record: a record built word by word at these offsets runs. The
// kernel accepts an entry of ENTRY_MAX and answers CELL_EINVAL for
// ENTRY_MAX + 4. No capture shows a kernel record: the retail kernel
// refuses to open an unsigned SPU ELF, so no probe holds one.
pub mod image {
    /// Byte length of the record.
    pub const LEN: u32 = 16;
    /// Offset of the `type` word.
    pub const TYPE_OFFSET: u32 = 0;
    /// Offset of `entry_point`; for a kernel image it carries the
    /// kernel's image id instead of an LS address.
    pub const ENTRY_OFFSET: u32 = 4;
    /// Offset of the `segs` pointer.
    pub const SEGS_OFFSET: u32 = 8;
    /// Offset of the signed `nsegs` count.
    pub const NSEGS_OFFSET: u32 = 12;

    /// `SYS_SPU_IMAGE_TYPE_USER`: the record describes segments the
    /// caller laid out itself.
    pub const TYPE_USER: u32 = 0;
    /// `SYS_SPU_IMAGE_TYPE_KERNEL`: the record names an image the
    /// kernel holds.
    pub const TYPE_KERNEL: u32 = 1;

    /// Highest `entry_point` a user image may declare: the last
    /// word-aligned address inside the local store.
    pub const ENTRY_MAX: u32 = 0x3fffc;
    /// Largest `nsegs` a user image may declare; zero and negative
    /// counts are refused as well. The `spu_group_init_limits` capture
    /// accepts 0x20 segments and refuses 0 and 0x21 with `CELL_EINVAL`;
    /// `spu_image_nsegs_negative` refuses -1 the same way.
    pub const NSEGS_MAX: i32 = 0x20;
}

/// The 24-byte `sys_spu_segment` record: `type`, `ls`, `size` as
/// big-endian 32-bit words followed by a 64-bit-aligned source union.
///
/// Facts: `lv2.spu.segment_copy_source`.
pub mod segment {
    /// Byte length of the record.
    pub const LEN: u32 = 0x18;
    /// Offset of the `type` word.
    pub const TYPE_OFFSET: u32 = 0;
    /// Offset of the LS destination.
    pub const LS_OFFSET: u32 = 4;
    /// Offset of the byte size.
    pub const SIZE_OFFSET: u32 = 8;
    /// Offset of the copy source address, and of the fill value the
    /// console does not apply.
    pub const ADDR_OFFSET: u32 = 0x10;

    /// `SYS_SPU_SEGMENT_TYPE_COPY`: `size` bytes copied from `addr`.
    pub const TYPE_COPY: u32 = 1;
    /// `SYS_SPU_SEGMENT_TYPE_FILL`: `size` bytes that read zero when
    /// the thread runs, whatever the `value` word holds.
    ///
    /// Facts: `lv2.spu.fill_reads_zero`.
    pub const TYPE_FILL: u32 = 2;
    /// `SYS_SPU_SEGMENT_TYPE_INFO`: metadata, never loaded.
    pub const TYPE_INFO: u32 = 4;

    /// Largest `size` an INFO segment may declare. The
    /// `spu_group_init_limits` capture accepts 256 bytes and refuses
    /// 257 with `CELL_EINVAL`.
    pub const INFO_SIZE_MAX: u32 = 256;
    /// Alignment `ls` and `size` of a loadable segment must satisfy.
    /// The kernel applies this flat check; a caller that builds an
    /// image meets a coarser alignment than the kernel enforces.
    pub const LOAD_ALIGN: u32 = 0x10;
}

/// Group event types, per-thread ports and queue bindings.
///
/// Sources: `sys/spu.h` and the captures cited on the exception fields.
/// The system-module type and the queue binding count are unestablished.
pub mod event {
    /// `SYS_SPU_THREAD_GROUP_EVENT_RUN`: the group's threads started or
    /// stopped.
    pub const GROUP_RUN: u32 = 1;
    /// `SYS_SPU_THREAD_GROUP_EVENT_EXCEPTION`: a thread of the group took
    /// an exception.
    ///
    /// The `spu_list_bad_size` and `spu_list_bad_ea` console captures
    /// connect a queue with this type and receive the exception event of
    /// an MFC DMA alignment interrupt through it.
    pub const GROUP_EXCEPTION: u32 = 2;
    /// The source of a group's exception event, as those captures read it.
    pub const GROUP_EXCEPTION_KEY: u64 = 0xFFFF_FFFF_5350_5503;
    /// The cause an exception event reports for an MFC DMA alignment
    /// interrupt, in the low word of its second data word, as those
    /// captures read it. The high word is the thread's SPU_NPC.
    pub const EXCEPTION_DMA_ALIGNMENT: u32 = 0x1;
    /// The cause an exception event reports for an MFC data-segment
    /// interrupt, whose third data word holds MFC_DAR. The `spu_ea_bound`
    /// console capture reads it for a get and a getllar at addresses the
    /// process maps nothing at.
    pub const EXCEPTION_MFC_SEGMENT: u32 = 0x10;
    /// The cause an exception event reports for an MFC data-storage
    /// interrupt, whose third data word holds MFC_DAR. The
    /// `spu_rsx_label_atomic` console capture reads it for a getllar and
    /// a putllc on an RSX label word, which is caching-inhibited.
    pub const EXCEPTION_MFC_STORAGE: u32 = 0x20;
    /// `SYS_SPU_THREAD_GROUP_EVENT_SYSTEM_MODULE`: a system-module event
    /// for a group created to cooperate with the system.
    pub const GROUP_SYSTEM_MODULE: u32 = 4;
    /// `SYS_SPU_THREAD_EVENT_USER`: the one event type a per-thread port
    /// connect accepts.
    pub const THREAD_USER: u32 = 0x1;
    /// The source of the user event an SPU thread sends through its
    /// outbound interrupt mailbox. The `spu_intr_mbox_to_event_queue`
    /// console capture reads it on both a send and a throw.
    pub const THREAD_USER_KEY: u64 = 0xFFFF_FFFF_5350_5501;
    /// Event ports per SPU thread; a port number `spup` is below it.
    pub const PORT_COUNT: u32 = 64;
    /// Queue bindings per SPU thread.
    pub const QUEUE_BINDING_COUNT: usize = 32;
}

/// Mailbox word that requests an LV2 user event on an SPU event port.
/// The SPU writes the last data word to `SPU_WrOutMbox` before it writes the request to `SPU_WrOutIntrMbox`.
/// For a send, the SPU reads LV2's reply from `SPU_RdInMbox`.
///
/// Source: `spu_intr_mbox_to_event_queue`.
pub mod user_event {
    /// The shift of the event port in the word.
    pub const PORT_SHIFT: u32 = 24;
    /// The event port's bits, after the shift.
    pub const PORT_MASK: u32 = 0x3F;
    /// The bits of data0 the event carries.
    pub const DATA0_MASK: u32 = 0x00FF_FFFF;
    /// Set for a throw: LV2 writes no answer, and drops an event it
    /// cannot deliver.
    pub const THROW: u32 = 0x4000_0000;
    /// Set for a service other than a user event. The SPU thread library
    /// of the open PS3 toolchain never sets it.
    pub const OTHER_SERVICE: u32 = 0x8000_0000;
}

/// The physical SPUs LV2 hands to a process, which `sys_spu_initialize`
/// splits between SPU threads and Raw SPUs. The kernel ignores the
/// caller's `max_usable_spu` and always uses this count; the reference
/// console's `spu_group_limits` capture shows it.
pub mod pool {
    /// The physical SPUs a process may use.
    pub const USABLE_SPUS: u32 = 6;
    /// The most `max_raw_spu` may be: one SPU stays with SPU threads.
    pub const RAW_SPU_MAX: u32 = 5;
}

/// The `type` word of a `sys_spu_thread_group_attribute`, which decides
/// how a group occupies the SPU pool. The reference console's
/// `spu_group_limits` capture shows each type's accounting.
pub mod group_type {
    /// A regular group, which the scheduler context-switches.
    pub const NORMAL: u32 = 0x00;
    /// The group's memory comes from a container the attribute names.
    pub const MEMORY_FROM_CONTAINER: u32 = 0x04;
    /// The group has no scheduler context.
    pub const NON_CONTEXT: u32 = 0x08;
    /// A group without a context that occupies its SPUs while it lives.
    pub const EXCLUSIVE_NON_CONTEXT: u32 = 0x18;
    /// A group that shares one SPU with the system.
    pub const COOPERATE_WITH_SYSTEM: u32 = 0x20;

    /// The types a process without root permission may create; the
    /// kernel answers `CELL_EINVAL` for any other.
    // The capture shows NORMAL, EXCLUSIVE_NON_CONTEXT and
    // COOPERATE_WITH_SYSTEM accepted and 0x01 refused. The
    // tests/micro/spu/spu_pool_edges capture shows both MEMORY_FROM_CONTAINER
    // forms reaching the container lookup. Those probes run with root
    // permission. The tests/micro/spu/spu_group_priority_user capture, from a
    // process without it (control_flags1 0, as a retail title is signed),
    // shows NORMAL, EXCLUSIVE_NON_CONTEXT and COOPERATE_WITH_SYSTEM
    // accepted; no capture asks such a process for the
    // MEMORY_FROM_CONTAINER forms.
    pub const USER_TYPES: [u32; 5] = [
        NORMAL,
        MEMORY_FROM_CONTAINER,
        EXCLUSIVE_NON_CONTEXT,
        COOPERATE_WITH_SYSTEM,
        COOPERATE_WITH_SYSTEM | MEMORY_FROM_CONTAINER,
    ];

    /// The further types only a process with root permission may create.
    /// vsh creates 0x20A.
    // The console capture of tests/micro/spu/spu_group_root_types, from a
    // process with root permission, shows 0x002, 0x00A, 0x022 and 0x102
    // accepted, 0x30A refused, and 0x20A held to one thread. The first
    // 0x20A group answers CELL_EBUSY there: the running system already
    // holds what that type takes. The tests/micro/spu/spu_group_root_types_user
    // capture, from a process without root permission, refuses 0x20A,
    // 0x002, 0x00A, 0x022 and 0x102 with CELL_EINVAL. The other entries are
    // unprobed.
    pub const ROOT_TYPES: [u32; 17] = [
        0x002,
        0x006,
        0x00A,
        0x102,
        0x106,
        0x10A,
        0x202,
        0x206,
        0x20A,
        0x902,
        0x906,
        0xA02,
        0xA06,
        0xC02,
        0xC06,
        COOPERATE_WITH_SYSTEM | 0x2,
        COOPERATE_WITH_SYSTEM | 0x6,
    ];

    /// A root type with any of these bits set holds exactly one thread.
    pub const SINGLE_THREAD_MASK: u32 = 0x700;

    /// A type with any of these bits set takes no suspend or resume, and
    /// a yield of it does nothing.
    // Unprobed: only root types carry these bits, and the probes created
    // none of them for suspend; the mask follows the oracle's model.
    pub const NO_RUN_CONTROL_MASK: u32 = 0xF00;
}

/// The priorities of an SPU thread group with a scheduler context. A
/// group without one takes any priority at create and reads back 0.
// The console capture of tests/micro/spu/spu_group_priority shows the root
// range: a root process creates and sets 15, and 256 and -1 answer
// CELL_EINVAL. It shows a cooperating group reading back COOPERATING
// whatever it was created with. The tests/micro/spu/spu_group_priority_user
// capture, from a process without root permission, shows the user floor:
// create and set with 15 answer CELL_EINVAL, and 16 is accepted.
pub mod group_priority {
    /// The lowest priority a process without root permission may give.
    pub const MIN_USER: i32 = 16;
    /// The lowest priority a process with root permission may give.
    pub const MIN_ROOT: i32 = 0;
    /// The highest priority.
    pub const MAX: i32 = 255;
    /// The priority a group that shares an SPU with the system reads
    /// back.
    pub const COOPERATING: i32 = 15;
}

/// The 16-byte `sys_spu_thread_group_attribute` record:
/// `nsize`, `name`, `type`, then the `option` union, each a big-endian
/// 32-bit word.
pub mod group_attr {
    /// Offset of the `type` word.
    pub const TYPE_OFFSET: u32 = 8;
    /// Offset of the `option` word, which names the memory container for
    /// a type with `group_type::MEMORY_FROM_CONTAINER` set.
    pub const CONTAINER_OFFSET: u32 = 12;
}

/// The memory an SPU thread group with a scheduler context takes for
/// each of its threads: the save area of one local store. A group that
/// shares an SPU with the system takes one in all.
///
/// Facts: `lv2.spu.group_container_release`, `lv2.spu.group_container_cooperative`.
pub const GROUP_MEMORY_PER_THREAD: u64 = 0x4_0000;

/// Values that `sys_spu_thread_group_join` returns in `cause`.
///
/// Facts: `topic:lv2_spu_group_join`.
pub mod group_join_cause {
    /// `SYS_SPU_THREAD_GROUP_JOIN_GROUP_EXIT`: a thread of the group
    /// called `sys_spu_thread_group_exit`, which ended every thread.
    pub const GROUP_EXIT: u32 = 0x0001;
    /// `SYS_SPU_THREAD_GROUP_JOIN_ALL_THREADS_EXIT`: every thread of the
    /// group reached `sys_spu_thread_exit`.
    pub const ALL_THREADS_EXIT: u32 = 0x0002;
    /// `SYS_SPU_THREAD_GROUP_JOIN_TERMINATED`:
    /// `sys_spu_thread_group_terminate` ended the group.
    pub const TERMINATED: u32 = 0x0004;
}

/// The stop-and-signal codes an SPU thread stops with to ask LV2 for a
/// service. The SPU puts the service's argument in `SPU_WrOutMbox`
/// first.
///
/// Facts: `topic:lv2_spu_stop_service`.
///
/// [CBEA p:94 s:8.5.2] a stop-and-signal copies its 14-bit code into bits 2 through 15 of SPU_Status.
pub mod stop_code {
    /// `spu_thread_group_yield`: the thread group gives up its SPUs and
    /// resumes.
    pub const YIELD: u16 = 0x0100;
    /// `sys_spu_thread_group_exit`: end every thread of the group, with
    /// the status in `SPU_WrOutMbox`.
    pub const GROUP_EXIT: u16 = 0x0101;
    /// `sys_spu_thread_exit`: end this thread, with the status in
    /// `SPU_WrOutMbox`.
    pub const THREAD_EXIT: u16 = 0x0102;
    /// `sys_spu_thread_receive_event`: wait on the event queue named in
    /// `SPU_WrOutMbox`.
    pub const RECEIVE_EVENT: u16 = 0x0110;
    /// `sys_spu_thread_tryreceive_event`: poll the event queue named in
    /// `SPU_WrOutMbox`.
    pub const TRY_RECEIVE_EVENT: u16 = 0x0111;
}
