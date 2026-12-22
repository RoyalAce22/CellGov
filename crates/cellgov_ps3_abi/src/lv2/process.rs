//! Class ids and record layouts for `sys_process`.

/// Numeric class id passed to `sys_process_get_number_of_object`.
pub type ProcessObjectClassId = u32;

/// Pid CellGov gives the boot process.
// CellGov's choice: no capture reads it. A game the XMB launches gets
// a pid that depends on launch history -- the lv2_process_queries,
// lv2_process_stack_small and lv2_process_classes captures read
// 0x011D0200, 0x011F0200 and 0x01370200 -- and vsh's own pid, the
// parent each of them reports, is 0x01000300.
pub const BOOT_PROCESS_PID: u32 = 0x0100_0500;

/// Ppid the boot process reports: vsh's pid, as a game the XMB launched
/// reads it.
// The lv2_process_queries and lv2_process_classes captures read it from
// a process the XMB launched. It is the right parent for a game boot
// and not for a vsh boot, which has no captured parent.
pub const BOOT_PROCESS_PPID: u32 = 0x0100_0300;

/// `r11` at a process's primary entry.
///
/// Sources: `ppu_entry_state` and `ppu_entry_tls`.
pub const PRIMARY_ENTRY_R11: u64 = 0x80;

/// `CR` at a process's primary entry.
///
/// Sources: `ppu_entry_state` and `ppu_entry_tls`.
pub const PRIMARY_ENTRY_CR: u32 = 0x2200_0082;

/// Return value that marks a process as live.
///
/// Source: `lv2_process_queries`.
pub const SYS_PROCESS_STATUS_LIVE: u64 = 2;

/// Exclusive upper limit for `sys_process_param.primary_prio`.
/// At or above the limit, LV2 uses the default priority of 1001.
///
/// Sources: `lv2_process_prio_3071` and `lv2_process_prio_3072`.
pub const SYS_PROCESS_PARAM_PRIO_LIMIT: i32 = 3072;

/// `sys_event_port` objects.
pub const SYS_EVENT_PORT_OBJECT: ProcessObjectClassId = 0x0E;
/// `sys_timer` objects.
pub const SYS_TIMER_OBJECT: ProcessObjectClassId = 0x11;
/// File descriptors opened via `sys_fs_open` / `sys_fs_opendir`.
pub const SYS_FS_FD_OBJECT: ProcessObjectClassId = 0x73;
/// `sys_mutex` objects.
pub const SYS_MUTEX_OBJECT: ProcessObjectClassId = 0x85;
/// Heavy `sys_cond` objects (syscall 105 path).
pub const SYS_COND_OBJECT: ProcessObjectClassId = 0x86;
/// `sys_rwlock` objects.
pub const SYS_RWLOCK_OBJECT: ProcessObjectClassId = 0x88;
/// `sys_event_queue` objects.
pub const SYS_EVENT_QUEUE_OBJECT: ProcessObjectClassId = 0x8D;
/// `sys_lwmutex` objects.
pub const SYS_LWMUTEX_OBJECT: ProcessObjectClassId = 0x95;
/// `sys_semaphore` objects.
pub const SYS_SEMAPHORE_OBJECT: ProcessObjectClassId = 0x96;
/// Light-weight `sys_lwcond` objects.
pub const SYS_LWCOND_OBJECT: ProcessObjectClassId = 0x97;
/// `sys_event_flag` objects.
pub const SYS_EVENT_FLAG_OBJECT: ProcessObjectClassId = 0x98;

/// `sys_exit2_param`, the block `_sys_process_exit2` (26) carries.
///
/// liblv2.sprx's `sys_game_process_exitspawn` marshals the block
/// before it issues the syscall. The header size, the argv-array slot
/// and the data reservation come from that caller's layout:
///
/// - `tag@0`
/// - `this_size@8` -- the header size
/// - `next_size@0x10` -- the marshalled region past the header
/// - `prio@0x18`
/// - `flags@0x20`
/// - `args@0x28`
///
/// The effects of priority and flags across process exit and spawn are unestablished.
pub mod exit2_param {
    /// Bytes of header ahead of the marshalled strings.
    pub const HEADER_SIZE: u32 = 0x30;
    /// `args` -- guest pointer to the marshalled pointer array: argv
    /// strings, NULL, envp strings, NULL.
    pub const ARGV_ARRAY_OFFSET: u32 = 0x28;
    /// Size of the caller's opaque data blob, which the marshaller
    /// puts in the last bytes of the block.
    pub const DATA_BLOB_SIZE: u32 = 0x1000;
    /// An `arg_size` above this carries a [`DATA_BLOB_SIZE`] blob at
    /// the tail of the block. A block of exactly this size carries
    /// none.
    pub const DATA_BLOB_THRESHOLD: u32 = HEADER_SIZE + DATA_BLOB_SIZE;
}

/// The record `_sys_process_get_paramsfo` (30) writes.
///
/// Facts: `lv2.process.paramsfo_title_id`, `lv2.process.paramsfo_extra_fields`.
pub mod paramsfo {
    /// Bytes the call writes.
    pub const RECORD_LEN: usize = 64;
    /// The value of byte 0.
    pub const LEAD_BYTE: u8 = 0x01;
    /// Offset of the title id.
    pub const TITLE_ID_OFFSET: usize = 1;
    /// Bytes the title id field holds.
    pub const TITLE_ID_LEN: usize = 9;
    // The title id field lies inside the record, so a slice of it is total.
    const _: () = assert!(TITLE_ID_OFFSET + TITLE_ID_LEN <= RECORD_LEN);
}

/// Classes that `sys_process_get_number_of_object` counts, in numeric order.
/// The syscall returns `CELL_EINVAL` for any class outside this list.
///
/// Source: `lv2_process_classes`.
pub const COUNTED_PROCESS_OBJECT_CLASS_IDS: &[ProcessObjectClassId] = &[
    super::kernel_id::SHARED_MEMORY_CLASS,
    0x0A,
    0x0B,
    SYS_EVENT_PORT_OBJECT,
    SYS_TIMER_OBJECT,
    0x21,
    0x22,
    0x23,
    0x24,
    super::kernel_id::CONFIG_HANDLE_CLASS,
    super::kernel_id::CONFIG_LISTENER_CLASS,
    0x43,
    0x44,
    0x45,
    0x65,
    SYS_FS_FD_OBJECT,
    SYS_MUTEX_OBJECT,
    SYS_COND_OBJECT,
    SYS_RWLOCK_OBJECT,
    SYS_EVENT_QUEUE_OBJECT,
    SYS_LWMUTEX_OBJECT,
    SYS_SEMAPHORE_OBJECT,
    SYS_LWCOND_OBJECT,
    SYS_EVENT_FLAG_OBJECT,
];

/// The class ids CellGov counts, in numeric order.
pub const ALL_PROCESS_OBJECT_CLASS_IDS: &[ProcessObjectClassId] = &[
    SYS_EVENT_PORT_OBJECT,
    SYS_TIMER_OBJECT,
    SYS_FS_FD_OBJECT,
    SYS_MUTEX_OBJECT,
    SYS_COND_OBJECT,
    SYS_RWLOCK_OBJECT,
    SYS_EVENT_QUEUE_OBJECT,
    SYS_LWMUTEX_OBJECT,
    SYS_SEMAPHORE_OBJECT,
    SYS_LWCOND_OBJECT,
    SYS_EVENT_FLAG_OBJECT,
];

#[cfg(test)]
#[path = "tests/process_tests.rs"]
mod tests;
