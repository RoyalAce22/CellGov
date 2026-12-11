//! Per-arm fidelity of the LV2 dispatch surface.
//!
//! Tags how faithful each modeled dispatch arm is. Routing itself
//! carries no tag: unhandled numbers hit the null backend and return
//! `CELL_ENOSYS`.
//!
//! [`Lv2RequestKind::fidelity`] is an exhaustive match, so a new
//! request variant fails to compile until it declares a tag.
//! `cellgov_lv2_archive` renders this map into `docs/reference/lv2/tables/arm.tsv`;
//! its `lv2_archive` integration test fails when the committed table
//! drifts.

use super::Lv2RequestKind;

/// How much of the real LV2 behavior a dispatch arm reproduces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmFidelity {
    /// Full modeled state and ABI, faithful to the oracle.
    Modeled,
    /// ABI (return codes, out-writes) faithful; some kernel-visible
    /// state simplified or omitted, documented on the arm.
    PartialState,
    /// Plausible return value with little or no backing state; a
    /// read-back or cross-check against real LV2 would diverge.
    AbiOnly,
    /// Honest refusal: `CELL_ENOSYS`-class response with a logged
    /// diagnostic, no result fabricated.
    NullBackend,
}

impl ArmFidelity {
    /// Every tag, in the order the archive document lists them.
    pub const ALL: &[ArmFidelity] = &[
        ArmFidelity::Modeled,
        ArmFidelity::PartialState,
        ArmFidelity::AbiOnly,
        ArmFidelity::NullBackend,
    ];

    /// The stable lowercase label the rendered tables carry.
    pub fn label(self) -> &'static str {
        match self {
            ArmFidelity::Modeled => "modeled",
            ArmFidelity::PartialState => "partial-state",
            ArmFidelity::AbiOnly => "abi-only",
            ArmFidelity::NullBackend => "null-backend",
        }
    }

    /// One-line meaning of the tag, as the archive document states it.
    pub fn meaning(self) -> &'static str {
        match self {
            ArmFidelity::Modeled => "Full modeled state and ABI.",
            ArmFidelity::PartialState => {
                "ABI faithful; some kernel-visible state simplified or omitted."
            }
            ArmFidelity::AbiOnly => "Plausible return value with little or no backing state.",
            ArmFidelity::NullBackend => {
                "Honest `CELL_ENOSYS`-class refusal with a logged diagnostic."
            }
        }
    }
}

/// Syscalls routed inside [`super::Lv2Request::Unsupported`] to a
/// dedicated arm: `(number, arm, fidelity)`. Numbers absent from this
/// table dispatch to the null backend.
///
/// The arm identifier keys the row in `arm.tsv`. It has the form of an
/// [`Lv2RequestKind`] variant name and equals none of them. The LV2
/// name lives on the number's `lv2_syscalls!` entry in
/// [`cellgov_ps3_abi::lv2::syscall`].
///
/// # Cross-module contract
///
/// Rows mirror the `Unsupported { number: syscall::X }` match arms in
/// `host/dispatch_route/dispatch.rs`. The
/// `routed_unsupported_fidelity_table_matches_dispatch_exactly` probe
/// dispatches every slot and fails when the two sets diverge.
pub const ROUTED_UNSUPPORTED_ARMS: &[(u64, &str, ArmFidelity)] = {
    use cellgov_ps3_abi::lv2::syscall;
    &[
        (
            syscall::PPU_THREAD_SET_PRIORITY,
            "PpuThreadSetPriority",
            ArmFidelity::PartialState,
        ),
        (
            syscall::PPU_THREAD_GET_PRIORITY,
            "PpuThreadGetPriority",
            ArmFidelity::Modeled,
        ),
        (
            syscall::EVENT_PORT_CONNECT_LOCAL,
            "EventPortConnectLocal",
            ArmFidelity::Modeled,
        ),
        (
            syscall::EVENT_PORT_DISCONNECT,
            "EventPortDisconnect",
            ArmFidelity::Modeled,
        ),
        (
            syscall::EVENT_PORT_CONNECT_IPC,
            "EventPortConnectIpc",
            ArmFidelity::Modeled,
        ),
        (
            syscall::MEMORY_CONTAINER_DESTROY,
            "MemoryContainerDestroy",
            ArmFidelity::Modeled,
        ),
        (
            syscall::MEMORY_CONTAINER_CREATE_324,
            "MemoryContainerCreate324",
            ArmFidelity::PartialState,
        ),
        (
            syscall::MMAPPER_FREE_SHARED_MEMORY,
            "MmapperFreeSharedMemory",
            ArmFidelity::PartialState,
        ),
        (
            syscall::MMAPPER_ALLOCATE_ADDRESS,
            "MmapperAllocateAddress",
            ArmFidelity::PartialState,
        ),
        (
            syscall::SPU_IMAGE_CLOSE,
            "SpuImageClose",
            ArmFidelity::Modeled,
        ),
        (
            syscall::MMAPPER_FREE_ADDRESS,
            "MmapperFreeAddress",
            ArmFidelity::PartialState,
        ),
        (
            syscall::MMAPPER_ALLOCATE_SHARED_MEMORY,
            "MmapperAllocateSharedMemory",
            ArmFidelity::PartialState,
        ),
        (
            syscall::MMAPPER_MAP_SHARED_MEMORY,
            "MmapperMapSharedMemory",
            ArmFidelity::PartialState,
        ),
        (
            syscall::MMAPPER_UNMAP_SHARED_MEMORY,
            "MmapperUnmapSharedMemory",
            ArmFidelity::PartialState,
        ),
        (
            syscall::MMAPPER_SEARCH_AND_MAP,
            "MmapperSearchAndMap",
            ArmFidelity::PartialState,
        ),
        (
            syscall::MMAPPER_ALLOCATE_SHARED_MEMORY_FROM_CONTAINER,
            "MmapperAllocateSharedMemoryFromContainer",
            ArmFidelity::PartialState,
        ),
        (
            syscall::MMAPPER_ALLOCATE_SHARED_MEMORY_EXT,
            "MmapperAllocateSharedMemoryExt",
            ArmFidelity::PartialState,
        ),
        (syscall::TTY_READ, "TtyRead", ArmFidelity::Modeled),
        (syscall::UNS_FUNC_462, "UnsFunc462", ArmFidelity::Modeled),
        (
            syscall::SYS_PRX_LOAD_MODULE,
            "PrxLoadModule",
            ArmFidelity::PartialState,
        ),
        (
            syscall::SYS_PRX_START_MODULE,
            "PrxStartModule",
            ArmFidelity::PartialState,
        ),
        (
            syscall::SYS_PRX_STOP_MODULE,
            "PrxStopModule",
            ArmFidelity::PartialState,
        ),
        (
            syscall::SYS_PRX_UNLOAD_MODULE,
            "PrxUnloadModule",
            ArmFidelity::PartialState,
        ),
        (
            syscall::SYS_PRX_REGISTER_MODULE,
            "PrxRegisterModule",
            ArmFidelity::Modeled,
        ),
        (
            syscall::SYS_PRX_REGISTER_LIBRARY,
            "PrxRegisterLibrary",
            ArmFidelity::PartialState,
        ),
        (
            syscall::SYS_PRX_GET_MODULE_LIST,
            "PrxGetModuleList",
            ArmFidelity::PartialState,
        ),
        (
            syscall::SYS_PRX_GET_MODULE_ID_BY_NAME,
            "PrxGetModuleIdByName",
            ArmFidelity::Modeled,
        ),
        (
            syscall::SYS_PRX_LOAD_MODULE_ON_MEMCONTAINER,
            "PrxLoadModuleOnMemcontainer",
            ArmFidelity::PartialState,
        ),
        (syscall::HID_IS_ROOT, "HidIsRoot", ArmFidelity::Modeled),
        (
            syscall::GAMEPAD_YCON_IF,
            "GamepadYconIf",
            ArmFidelity::AbiOnly,
        ),
        (syscall::RSX_ATTRIBUTE, "RsxAttribute", ArmFidelity::AbiOnly),
    ]
};

/// Fidelity of the arm a routed `Unsupported { number }` reaches.
/// Numbers outside [`ROUTED_UNSUPPORTED_ARMS`] hit the null backend.
pub fn unsupported_arm_fidelity(number: u64) -> ArmFidelity {
    ROUTED_UNSUPPORTED_ARMS
        .iter()
        .find(|(n, _, _)| *n == number)
        .map(|(_, _, f)| *f)
        .unwrap_or(ArmFidelity::NullBackend)
}

impl Lv2RequestKind {
    /// Returns the arm fidelity, or `None` for a routing variant.
    ///
    /// Use [`unsupported_arm_fidelity`] for an `Unsupported` request.
    pub fn fidelity(self) -> Option<ArmFidelity> {
        use ArmFidelity::{AbiOnly, Modeled, PartialState};
        Some(match self {
            // Routing layer: not arms.
            Lv2RequestKind::NoSuchSyscall
            | Lv2RequestKind::Unsupported
            | Lv2RequestKind::Hypercall
            | Lv2RequestKind::UnresolvedImport
            | Lv2RequestKind::Malformed => return None,

            // SPU lifecycle.
            Lv2RequestKind::SpuImageOpen
            | Lv2RequestKind::SpuImageImport
            | Lv2RequestKind::SpuThreadGroupCreate
            | Lv2RequestKind::SpuThreadInitialize
            | Lv2RequestKind::SpuThreadGroupStart
            | Lv2RequestKind::SpuThreadGroupDestroy
            | Lv2RequestKind::SpuThreadGroupJoin
            | Lv2RequestKind::SpuThreadGetExitStatus
            | Lv2RequestKind::SpuThreadSetArgument
            | Lv2RequestKind::SpuThreadWriteLs
            | Lv2RequestKind::SpuThreadReadLs
            | Lv2RequestKind::SpuThreadWriteMb
            | Lv2RequestKind::SpuThreadWriteSnr
            | Lv2RequestKind::SpuThreadSetSpuCfg
            | Lv2RequestKind::SpuThreadGetSpuCfg
            | Lv2RequestKind::SpuThreadGroupDisconnectEvent
            | Lv2RequestKind::SpuThreadConnectEvent
            | Lv2RequestKind::SpuThreadDisconnectEvent
            | Lv2RequestKind::SpuThreadUnbindQueue
            | Lv2RequestKind::SpuThreadGroupConnectEventAllThreads
            | Lv2RequestKind::SpuThreadGroupDisconnectEventAllThreads
            | Lv2RequestKind::SpuInitialize => Modeled,
            Lv2RequestKind::RawSpuCreate
            | Lv2RequestKind::RawSpuDestroy
            | Lv2RequestKind::RawSpuCreateInterruptTag
            | Lv2RequestKind::RawSpuSetIntMask
            | Lv2RequestKind::RawSpuGetIntMask
            | Lv2RequestKind::RawSpuRecoverPageFault
            | Lv2RequestKind::RawSpuSetSpuCfg
            | Lv2RequestKind::RawSpuGetSpuCfg
            // Declared divergence: an untouched PU interrupt mailbox
            // register reads 0; the console reads the physical SPU's last word.
            | Lv2RequestKind::RawSpuReadPuintMb => Modeled,
            // A Raw SPU latches class 2 S at a stop-and-signal and M at
            // an interrupt mailbox write, and class 0 SE at an invalid
            // instruction or channel access. B always reads set. CellGov
            // raises no halt, tag-group, DMA command or DMA alignment
            // interrupt.
            Lv2RequestKind::RawSpuSetIntStat | Lv2RequestKind::RawSpuGetIntStat => PartialState,
            // Declared divergence: the priority is validated, stored and
            // served, and decides nothing. On the console it picks which
            // scheduler-context groups get SPUs when they want more than
            // exist; CellGov runs every SPU thread as its own unit, so
            // that contest never arises.
            Lv2RequestKind::SpuThreadGroupSetPriority
            | Lv2RequestKind::SpuThreadGroupGetPriority => Modeled,
            // A suspend holds the group's units out of the runnable set
            // until the resume. A yield changes nothing: every SPU thread
            // runs as its own unit, so no group waits for the SPUs it
            // would give up.
            Lv2RequestKind::SpuThreadGroupSuspend
            | Lv2RequestKind::SpuThreadGroupResume
            | Lv2RequestKind::SpuThreadGroupYield => Modeled,
            // The connect arm does not read the group type: it refuses a
            // system-module connect for every group. The queue type is
            // not modeled: the bind arm binds a PPU-type queue like an
            // SPU queue.
            Lv2RequestKind::SpuThreadGroupConnectEvent | Lv2RequestKind::SpuThreadBindQueue => {
                PartialState
            }
            // The group has no waiting state: a group whose threads all
            // wait in the kernel terminates, where the console answers
            // ESTAT.
            Lv2RequestKind::SpuThreadGroupTerminate => PartialState,

            // Deterministic guest time is the model.
            Lv2RequestKind::TimeGetCurrentTime | Lv2RequestKind::TimeGetTimebaseFrequency => {
                Modeled
            }
            // Fixed UTC zeros; console timezone config not modeled.
            Lv2RequestKind::TimeGetTimezone => AbiOnly,

            // Retail LV2 discards TTY output and reports len written;
            // the tty_log capture is instrument-side.
            Lv2RequestKind::TtyWrite => Modeled,

            // Sync primitives on the shared WaiterList protocol.
            Lv2RequestKind::MutexCreate
            | Lv2RequestKind::MutexDestroy
            | Lv2RequestKind::MutexLock
            | Lv2RequestKind::MutexUnlock
            | Lv2RequestKind::MutexTryLock
            | Lv2RequestKind::SemaphoreCreate
            | Lv2RequestKind::SemaphoreDestroy
            | Lv2RequestKind::SemaphoreWait
            | Lv2RequestKind::SemaphorePost
            | Lv2RequestKind::SemaphoreTryWait
            | Lv2RequestKind::SemaphoreGetValue
            | Lv2RequestKind::EventQueueCreate
            | Lv2RequestKind::EventQueueDestroy
            | Lv2RequestKind::EventQueueReceive
            | Lv2RequestKind::EventQueueTryReceive
            | Lv2RequestKind::EventPortSend
            | Lv2RequestKind::EventFlagCreate
            | Lv2RequestKind::EventFlagDestroy
            | Lv2RequestKind::EventFlagWait
            | Lv2RequestKind::EventFlagSet
            | Lv2RequestKind::EventFlagClear
            | Lv2RequestKind::EventFlagTryWait
            | Lv2RequestKind::EventFlagCancel
            | Lv2RequestKind::EventFlagGet
            | Lv2RequestKind::CondCreate
            | Lv2RequestKind::CondDestroy
            | Lv2RequestKind::CondWait
            | Lv2RequestKind::CondSignal
            | Lv2RequestKind::CondSignalAll
            | Lv2RequestKind::CondSignalTo
            | Lv2RequestKind::LwCondCreate
            | Lv2RequestKind::LwCondDestroy
            | Lv2RequestKind::LwCondQueueWait
            | Lv2RequestKind::LwCondSignal
            | Lv2RequestKind::LwCondSignalAll
            | Lv2RequestKind::LwMutexCreate
            | Lv2RequestKind::LwMutexDestroy
            | Lv2RequestKind::LwMutexLock
            | Lv2RequestKind::LwMutexUnlock
            | Lv2RequestKind::LwMutexTryLock => Modeled,

            // Virtual UART: the AV manager answers from a fixed monitor
            // fixture; audio and video packets are validated and
            // acknowledged but drive no output.
            Lv2RequestKind::UartInitialize | Lv2RequestKind::UartGetParams => Modeled,
            Lv2RequestKind::UartReceive | Lv2RequestKind::UartSend => PartialState,

            // USB host driver with no device ever attached: handles
            // and the finalize-terminates-readers contract are
            // modeled; the handle value and the empty event stream
            // are the simplifications.
            Lv2RequestKind::UsbdFinalize => Modeled,
            Lv2RequestKind::UsbdInitialize
            | Lv2RequestKind::UsbdGetDeviceList
            | Lv2RequestKind::UsbdReceiveEvent => PartialState,
            // Device- and pipe-scoped arms answer the no-such-device
            // refusal an empty bus gives.
            Lv2RequestKind::UsbdGetDescriptorSize
            | Lv2RequestKind::UsbdGetDescriptor
            | Lv2RequestKind::UsbdOpenPipe
            | Lv2RequestKind::UsbdOpenDefaultPipe
            | Lv2RequestKind::UsbdClosePipe => PartialState,
            // The product table is kept; no device ever matches it.
            Lv2RequestKind::UsbdRegisterLdd | Lv2RequestKind::UsbdUnregisterLdd => PartialState,
            // The oracle acknowledges this without state.
            Lv2RequestKind::UsbdDetectEvent => AbiOnly,

            // Config store: handle and listener lifecycle on the
            // event-queue send path.
            Lv2RequestKind::ConfigOpen
            | Lv2RequestKind::ConfigClose
            | Lv2RequestKind::ConfigRemoveServiceListener
            | Lv2RequestKind::ConfigUnregisterService => Modeled,
            // The pad-manager descriptor is synthetic: a console reads
            // it from the attached device, so a title reading past its
            // first byte gets invented bytes.
            Lv2RequestKind::ConfigGetServiceEvent
            | Lv2RequestKind::ConfigAddServiceListener
            | Lv2RequestKind::ConfigRegisterService => PartialState,

            // Memory: the placement is CellGov's own, and a freed base is
            // reused only once the region past the cursor is full.
            Lv2RequestKind::MemoryAllocate | Lv2RequestKind::MemoryAllocateFromContainer => {
                PartialState
            }
            Lv2RequestKind::MemoryFree => Modeled,
            // Available counts live blocks and containers but not the
            // loaded image; total is the game-mode cap constant.
            Lv2RequestKind::MemoryGetUserMemorySize => PartialState,
            // Container ids carry the console's base, but their serial
            // counts from 1 where the console's counter spans processes.
            Lv2RequestKind::MemoryContainerCreate => PartialState,

            // Process.
            Lv2RequestKind::ProcessExit
            | Lv2RequestKind::ProcessGetPid
            | Lv2RequestKind::ProcessGetPpid
            | Lv2RequestKind::ProcessGetSdkVersion
            | Lv2RequestKind::ProcessIsStack => Modeled,
            // Spawn loads the SELF and runs the child; SELF-header
            // identity (authority id, ctrl flags) is not derived per
            // child yet, and the trailing args (sc 21 r8/r9, sc 27
            // r9/r10 config/pair blocks) are reported at dispatch,
            // not consumed.
            Lv2RequestKind::ProcessSpawn => PartialState,
            // Exitspawn re-spawn (non-empty argv) is witnessed, not
            // performed; the empty-argv path is a full process exit.
            Lv2RequestKind::ProcessExit2 => PartialState,
            // Firmware re-polls while the status reads 1 or 2; CellGov
            // answers 0 or CELL_ESRCH, so a wait loop leaves on the
            // first poll.
            Lv2RequestKind::ProcessGetStatus => PartialState,
            // Real counts for modeled classes only.
            Lv2RequestKind::ProcessGetNumberOfObject => PartialState,
            // Writes the console record for the title. No capture
            // settles a title id longer than nine bytes, or a PARAM.SFO
            // with no title id.
            Lv2RequestKind::ProcessGetParamsfo => PartialState,
            Lv2RequestKind::ProcessGetPpuGuid => AbiOnly,
            // Unmodeled address nibbles answer CELL_EINVAL where real
            // LV2 consults sys_vm / mmapper state.
            Lv2RequestKind::ProcessIsSpuLockLineReservationAddress => PartialState,

            // Id-mint stubs with no backing object.
            Lv2RequestKind::TimerCreate
            | Lv2RequestKind::TimerDestroy
            | Lv2RequestKind::RwlockCreate
            | Lv2RequestKind::RwlockDestroy
            | Lv2RequestKind::EventPortCreate
            | Lv2RequestKind::EventPortDestroy => AbiOnly,

            // PPU threads.
            Lv2RequestKind::PpuThreadYield
            | Lv2RequestKind::PpuThreadExit
            | Lv2RequestKind::PpuThreadJoin
            | Lv2RequestKind::PpuThreadStart => Modeled,
            // The INTERRUPT flag is logged, not modeled.
            Lv2RequestKind::PpuThreadCreate => PartialState,

            // Read-only VFS.
            Lv2RequestKind::FsOpen
            | Lv2RequestKind::FsClose
            | Lv2RequestKind::FsRead
            | Lv2RequestKind::FsLseek
            | Lv2RequestKind::FsFstat
            | Lv2RequestKind::FsStat
            | Lv2RequestKind::FsOpendir
            | Lv2RequestKind::FsReaddir
            | Lv2RequestKind::FsClosedir => Modeled,
            // Real LV2 has writable mounts; the model refuses.
            Lv2RequestKind::FsWrite => PartialState,

            // RSX CPU-side model.
            Lv2RequestKind::SysRsxContextIomap => Modeled,
            Lv2RequestKind::SysRsxMemoryAllocate
            | Lv2RequestKind::SysRsxContextAllocate
            | Lv2RequestKind::SysRsxDeviceMap
            | Lv2RequestKind::SysRsxContextAttribute => PartialState,
            Lv2RequestKind::SysRsxMemoryFree | Lv2RequestKind::SysRsxContextFree => AbiOnly,

            Lv2RequestKind::SsAccessControlEngine => Modeled,
        })
    }
}

#[cfg(test)]
#[path = "tests/fidelity_tests.rs"]
mod tests;
