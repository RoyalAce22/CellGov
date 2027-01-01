//! CellGov's hypervisor answers the LV1 hypercalls that a thread in
//! supervisor state makes. It answers them in lv1's place, and does not
//! run or emulate lv1.
//!
//! The runtime in `cellgov_core` sends it each hypercall and each
//! mediated external interrupt that a thread takes. The answers come
//! from the `cellgov_ps3_abi::lv1` facts.
//!
//! Each hypercall group registers a handler for each number it answers,
//! in the group's own module. A handler is a pure function of these
//! inputs:
//! - the [`HypercallRequest`];
//! - the firmware version the [`Hypervisor`] answers for;
//! - the [`GroupStates`] the [`Hypervisor`] holds;
//! - the caller's real address space, which holds the page table;
//! - whether the caller takes a page table load;
//! - the registers of the calling thread, when it gives them;
//! - the device lines and the console identity of the [`Hypervisor`].
//!
//! It returns a [`HypercallDisposition`]:
//! - an answer, which the runtime applies as effects:
//!   - r3;
//!   - r4 to r10, where lv1's return loads them;
//!   - r0, r11, r12 and CR, as lv1's return leaves them;
//!   - memory writes;
//!   - the page table registers of the caller;
//! - a typed refusal, which stops the run.
//!
//! [`HypercallDisposition::outcome`] gives the outcome of the call for the
//! log.
//!
//! No handler writes guest state. An answer carries a list of
//! [`StateChange`]s, each a change to one group's state, and
//! [`Hypervisor`] applies them.
//!
//! [`answer()`] gives the order of the answers: lv1's own `sc` vector,
//! then the handler, then the null backend. [`Hypervisor`] keeps a
//! witness of each number with no handler.
//!
//! [`Hypervisor`] also adds to each answer the external interrupt of each
//! return that the call causes. It tests a thread's take of a mediated
//! external interrupt as lv1's handler tests it.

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

mod answer;
mod cost;
mod decrementer_wake;
mod device_interrupt;
mod device_line;
mod external;
mod group;
mod handlers;
mod identity;
mod interprocessor;
mod mediated;
mod request;
mod return_path;
mod sector_source;
mod state;
mod vector;

pub use answer::{
    ConsoleWrite, HypercallAnswer, HypercallDisposition, HypercallRefusal, OutputRegisters,
    PageTableLoad, ReturnPath, ThreadInterrupt, ThreadResume, UnsourcedWrite,
};
pub use cost::cost;
pub use decrementer_wake::DecrementerWake;
pub use device_interrupt::{DeviceInterrupt, DeviceInterruptAnswer};
pub use device_line::{DeviceLines, GPU_AUDIO_INTERRUPT, GPU_AUDIO_LINE_BASE};
pub use group::device_bus::{
    DeviceBusChange, DeviceBusState, DmaMapping, DmaRegion, IoPage, IoPageTableEntry, IoSegment,
    MmioMapping, OpenDevice, StorageBusOpen, StorageDeviceOpen, StorageDevicePort,
};
pub use group::gpu::channel_memory::{gpu_semaphores_real, GpuIoError};
pub use group::gpu::{
    install_gpu_memory, DisplayEvent, GpuChange, GpuContext, GpuContextControl, GpuCursor,
    GpuDevice, GpuDeviceRegion, GpuDisplay, GpuDisplayBuffer, GpuDisplayFrequency, GpuEventSource,
    GpuFifoSetup, GpuFlipRecord, GpuFlips, GpuHead, GpuHeadFlip, GpuMemoryAllocation,
    GpuMemoryShare, GpuModeRegisters, GpuOpen, GpuQueuedFlip, GpuRegions, GpuSoftwareMethod,
    GpuSoftwareMethodError, GpuState, GpuTile, GPU_LV1_AREA_BASE,
};
pub use group::interrupt::bitmap::{
    IrqStateBitmapKey, IrqStateBitmapRegistration, IrqStateBitmapState, IrqStateBitmapStorage,
    StatusShadowWrite, SHADOW_DOUBLEWORDS,
};
pub use group::interrupt::event_port::{EventReceivePort, EventReceivePortState};
pub use group::interrupt::io_irq_outlet::{IoIrqBinding, IoIrqBindingState};
pub use group::interrupt::mask_history::{MaskHistory, MaskStore};
pub use group::interrupt::pause::{PausedThread, PausedThreadState};
pub use group::interrupt::{InterruptChange, InterruptGroupState};
pub use group::memory::address_space::{AddressSpace, AddressSpaceChange, AddressSpaceState};
pub use group::memory::page_table::{
    page_table_storage, PAGE_TABLE_STORAGE_BASE, PAGE_TABLE_STORAGE_BYTES,
};
pub use group::memory::region::{real_mode_size, MemoryRegion, MemoryState};
pub use group::memory::storage::{
    allocated_storage, ALLOCATED_STORAGE_BASE, ALLOCATED_STORAGE_BYTES,
};
pub use group::memory::{MemoryChange, MemoryGroupState};
pub use group::network::{AddressListChange, NetworkChange, NetworkState, WakeAddresses};
pub use group::partition::repository::{ReadBasis, RepositoryRead};
pub use group::partition::{ClockRead, DabrSetting, DabrState, PartitionChange, PartitionState};
pub use group::spe::spu_interrupt::SpuInterrupt;
pub use group::spe::{
    shadow_storage, EnabledSpe, EnabledSpeState, HeldBytes, InterruptMask, InterruptMaskState,
    LogicalSpe, LogicalSpeState, RefusedSegment, RunTimeout, RunTimeoutState, SegmentChange,
    SegmentEvent, SegmentLoad, SegmentLoadState, SegmentRefusal, SegmentRequest, SegmentService,
    SegmentStart, SegmentStep, SentInterruptState, SpeChange, SpeInterruptClass, SpePage,
    SpePageError, SpeRequest, SpeRequestState, SpeSlbEntry, SpeSlbState, SpeState, SpeTables,
    SpeTranslator, TransitionNotifier, TransitionNotifierState, SHADOW_STORAGE_BASE,
    SHADOW_STORAGE_PAGES,
};
pub use group::state::{GroupStates, StateChange};
pub use group::storage::{
    DeviceCommand, NotifyRequest, SectorPlace, StorageChange, StorageCompletion, StorageRequest,
    StorageRequestKind, StorageState, WaitingRead,
};
pub use group::uart::{
    EepromWrite, PendingRequest, ReceivedBytes, UartChange, UartState, VirtualUartIrq,
    VirtualUartPortParams, VirtualUartShadowWrite, UART_SHADOW_DOUBLEWORDS,
};
pub use handlers::{answer, answered_numbers, answers};
pub use identity::{ConsoleIdentity, SYNTHETIC_CONSOLE_IDENTITY};
pub use interprocessor::{RunningThread, RunningThreads};
pub use mediated::{MediatedEntry, MediatedTake};
pub use request::{CallerTranslation, HypercallRequest};
pub use return_path::{
    Compare, ExternalDelivery, ExternalRaise, ReturnCtr, ReturnPair, ReturnRegisters, SavedMsrs,
};
#[cfg(any(test, feature = "test-support"))]
pub use sector_source::SectorBytes;
pub use sector_source::{MissingSectors, SectorSource, SectorSourceError, SectorSources};
pub use state::{HypercallWitness, Hypervisor};

pub use group::gpu::GpuZcull;
