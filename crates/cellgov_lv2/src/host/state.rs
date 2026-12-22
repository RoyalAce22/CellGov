//! [`Lv2State`]: the hashed partition of [`super::Lv2Host`].

use crate::fs_store::FsStore;
use crate::image::ContentStore;
use crate::ppu_thread::{PpuThreadId, PpuThreadTable};
use crate::prx_registry::LoadedPrxRegistry;
use crate::raw_spu::RawSpuTable;
use crate::sync_primitives::{
    CondTable, EventFlagTable, EventPortTable, EventQueueTable, LwMutexTable, MutexTable,
    SemaphoreTable,
};
use crate::thread_group::ThreadGroupTable;

use super::config::ConfigTable;
use super::kernel_ids::KernelIdTable;
use super::lv2_host::FirmwareIdentity;
use super::mmapper::MmapperHandleTable;
use super::process;
use super::rsx::SysRsxContext;
use super::uart::UartState;
use super::usbd::UsbdState;

/// Guest-visible LV2 state; every field enters the host's sync partial
/// per the exhaustive destructure in `Lv2State::sync_partial`.
#[derive(Debug, Clone)]
pub(in crate::host) struct Lv2State {
    pub(in crate::host) content: ContentStore,
    pub(in crate::host) groups: ThreadGroupTable,
    /// Raw SPUs. The group table holds the limit set by `sys_spu_initialize`.
    pub(in crate::host) raw_spus: RawSpuTable,
    /// PPU threads. Their stacks form the child-stack allocator's live set.
    pub(in crate::host) ppu_threads: PpuThreadTable,
    pub(in crate::host) kernel_ids: KernelIdTable,
    /// The serial the next memory container id carries.
    pub(in crate::host) next_container_serial: u32,
    pub(in crate::host) mem_alloc_ptr: u32,
    pub(in crate::host) rsx_mem_alloc_ptr: u32,
    pub(in crate::host) rsx_mem_handle_counter: u32,
    pub(in crate::host) rsx_context: SysRsxContext,
    pub(in crate::host) mmapper_handles: MmapperHandleTable,
    /// Process-shared memory IDs by IPC key. A repeat allocation with that key reuses the ID.
    pub(in crate::host) mmapper_ipc: cellgov_mem::lanes::LaneMap<u64, u32>,
    /// Kernel SPU image IDs mapped to content handles. Zero marks a closed image and causes `CELL_ESRCH`.
    pub(in crate::host) spu_image_ids: cellgov_mem::lanes::LaneMap<u32, u32>,
    /// Reserved address areas by owner and base. Shared segments map inside these areas.
    pub(in crate::host) mmapper_areas:
        cellgov_mem::lanes::LaneMap<(u32, u32), super::mmapper::MmapperArea>,
    /// Mapped windows by owner and base. A live window prevents freeing its segment or reserved area.
    pub(in crate::host) mmapper_windows:
        cellgov_mem::lanes::LaneMap<(u32, u32), super::mmapper::MmapperWindow>,
    /// Configuration services, listeners, and unread listener events.
    pub(in crate::host) config: ConfigTable,
    /// AV manager UART replies, parked readers, and HDMI state.
    pub(in crate::host) uart: UartState,
    /// USB host driver handles and parked event readers.
    pub(in crate::host) usbd: UsbdState,
    /// Memory containers by ID, including memory charged to SPU groups and allocations.
    pub(in crate::host) memory_containers:
        cellgov_mem::lanes::LaneMap<u32, super::memory::MemoryContainer>,
    /// Live memory blocks by base address. Blocks outside containers reduce available user memory.
    pub(in crate::host) memory_blocks: cellgov_mem::lanes::LaneMap<u32, super::memory::MemoryBlock>,
    /// Per-process base of the 256 MiB region for 1 MiB pages. It persists after all blocks in it are freed.
    pub(in crate::host) large_page_areas: cellgov_mem::lanes::LaneMap<u32, u32>,
    pub(in crate::host) lwmutexes: LwMutexTable,
    pub(in crate::host) mutexes: MutexTable,
    pub(in crate::host) semaphores: SemaphoreTable,
    pub(in crate::host) event_queues: EventQueueTable,
    pub(in crate::host) event_ports: EventPortTable,
    pub(in crate::host) event_flags: EventFlagTable,
    pub(in crate::host) conds: CondTable,
    pub(in crate::host) lwconds: crate::sync_primitives::LwCondTable,
    /// Distinct lwmutexes each thread holds. Recursive acquires leave the count unchanged.
    pub(in crate::host) lwmutex_holds: cellgov_mem::lanes::LaneMap<PpuThreadId, u32>,
    pub(in crate::host) fs_store: FsStore,
    /// Loaded firmware modules. Syscall 480 can add stubs for missing entries.
    pub(in crate::host) prx_registry: LoadedPrxRegistry,
    pub(in crate::host) firmware_identity: Option<FirmwareIdentity>,
    /// Process identities. For a raw ELF, the boot entry uses the retail-application fallback.
    pub(in crate::host) processes: process::ProcessTable,
    /// Feeds `sys_process_get_number_of_object`.
    pub(in crate::host) process_counts: process::ProcessCounts,
}
