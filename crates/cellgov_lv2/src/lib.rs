//! LV2 host model: image registry, thread group table, sync primitives, and syscall dispatch.

#![cfg_attr(test, allow(clippy::unwrap_used))]
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]

pub mod dispatch;
mod dispatch_lanes;
pub mod fs_store;
pub mod host;
pub mod image;
pub mod ppu_thread;
pub mod prx_registry;
pub mod raw_spu;
pub mod request;
pub mod spu_stop;
pub mod sync_primitives;
pub mod syscall_classification;
pub mod thread_group;

pub use dispatch::{
    event_registers, CondMutexKind, ExpiredWait, Lv2Answer, Lv2BlockReason, Lv2Dispatch,
    PendingResponse, PpuThreadInitState, SpuInitState, SpuLoadImage,
};
pub use fs_store::{
    FileStat, FsError, FsMount, FsMountTable, FsStore, HostDirEntry, HostEntryKind, MountFiles,
    NoMountFiles, SeekWhence,
};
pub use host::{
    FirstInvariantBreak, InvariantBreak, InvariantBreakReason, Lv2Host, Lv2Observability,
    Lv2Runtime, ProcessEntry, ProcessTable, SystemStateSeed,
};
pub use image::{ContentStore, LsSegment, SpuImageHandle, SpuImageRecord, UserSpuImage};
pub use ppu_thread::{
    AddJoinWaiter, EventFlagWaitMode, GuestBlockReason, PpuThread, PpuThreadAttrs, PpuThreadId,
    PpuThreadIdAllocator, PpuThreadState, PpuThreadTable, ThreadStack,
};
pub use prx_registry::{LoadedPrxEntry, LoadedPrxRegistry};
pub use request::Lv2Request;
pub use spu_stop::{SpuThreadError, SpuThreadStop};
pub use sync_primitives::{
    CondEntry, CondTable, DuplicateEnqueue, EventFlagCreateError, EventFlagEnqueueError,
    EventFlagEntry, EventFlagTable, EventFlagWait, EventFlagWaiter, EventFlagWaiterType,
    EventFlagWake, EventFlagWakeOrder, EventPayload, EventQueueEnqueueError, EventQueueEntry,
    EventQueueReceive, EventQueueSend, EventQueueTable, EventQueueWaiter, LwMutexAcquire,
    LwMutexAcquireOrEnqueue, LwMutexEnqueueError, LwMutexEntry, LwMutexRelease, LwMutexTable,
    MutexAcquire, MutexAcquireOrEnqueue, MutexAttrs, MutexCreateError, MutexEnqueueError,
    MutexEntry, MutexRelease, MutexTable, SemaphoreCreateError, SemaphoreEnqueueError,
    SemaphoreEntry, SemaphorePostN, SemaphoreTable, SemaphoreWait, WaiterList,
};
pub use syscall_classification::{classify as classify_syscall, SyscallClassification};
pub use thread_group::{GroupState, ThreadGroup, ThreadGroupTable};
