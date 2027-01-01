//! Maps the fidelity of LV2 dispatch arms for `cellgov_lv2_archive`.
//! Only dispatch arms have tags. The archive renders this map into
//! `docs/reference/lv2/tables/arm.tsv`.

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

/// Lists the dedicated arms for [`super::Lv2Request::Unsupported`].
///
/// Each row must match an `Unsupported` arm in `host/dispatch_route/dispatch.rs`.
///
/// The arm identifier keys `arm.tsv`. The syscall number identifies its
/// `lv2_syscalls!` entry in [`cellgov_ps3_abi::lv2::syscall`].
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
            Lv2RequestKind::NoSuchSyscall
            | Lv2RequestKind::Unsupported
            | Lv2RequestKind::Hypercall
            | Lv2RequestKind::UnresolvedImport
            | Lv2RequestKind::Malformed => return None,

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
            // CellGov starts the mailbox register at zero. The first read in
            // the console capture returned a nonzero word before the SPU ran.
            // See `RawSpuTable::puint_mb`.
            | Lv2RequestKind::RawSpuReadPuintMb => Modeled,
            // CellGov models these Raw SPU interrupt status bits:
            // - Class 2 S for stop-and-signal.
            // - Class 2 M for an interrupt mailbox write.
            // - Class 0 SE for an invalid instruction or channel access.
            // - Class 2 B, which always reads as set.
            // CellGov raises no halt, tag-group, DMA command or DMA alignment interrupt.
            Lv2RequestKind::RawSpuSetIntStat | Lv2RequestKind::RawSpuGetIntStat => PartialState,
            // CellGov's scheduler does not use group priority. This is CellGov's own choice.
            Lv2RequestKind::SpuThreadGroupSetPriority
            | Lv2RequestKind::SpuThreadGroupGetPriority => Modeled,
            // Yield leaves the runnable units unchanged.
            Lv2RequestKind::SpuThreadGroupSuspend
            | Lv2RequestKind::SpuThreadGroupResume
            | Lv2RequestKind::SpuThreadGroupYield => Modeled,
            // The connect arm refuses system-module events for every group.
            // The bind arm accepts both PPU and SPU queues.
            Lv2RequestKind::SpuThreadGroupConnectEvent | Lv2RequestKind::SpuThreadBindQueue => {
                PartialState
            }
            // CellGov checks the group state. It has no check for all threads waiting in the kernel.
            // In that state, the console refuses termination with `CELL_ESTAT`.
            Lv2RequestKind::SpuThreadGroupTerminate => PartialState,

            // Deterministic guest time is the model.
            Lv2RequestKind::TimeGetCurrentTime | Lv2RequestKind::TimeGetTimebaseFrequency => {
                Modeled
            }
            // CellGov returns zero for both timezone outputs.
            Lv2RequestKind::TimeGetTimezone => AbiOnly,

            // Retail LV2 reports the requested byte count for TTY writes.
            // Only instrumentation retains the bytes.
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

            // The AV manager uses a fixed monitor fixture.
            // It acknowledges valid audio and video packets without producing output.
            Lv2RequestKind::UartInitialize | Lv2RequestKind::UartGetParams => Modeled,
            Lv2RequestKind::UartReceive | Lv2RequestKind::UartSend => PartialState,

            // The USB host model has an empty device list.
            // Finalize wakes callers that wait for USB events.
            Lv2RequestKind::UsbdFinalize => Modeled,
            // The empty event stream is CellGov's simplification. The first handle matches the
            // console's, and a second live handle takes the slot below the console's.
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
            // CellGov tracks product strings without a connected device.
            Lv2RequestKind::UsbdRegisterLdd | Lv2RequestKind::UsbdUnregisterLdd => PartialState,
            // The console refuses this with `CELL_ENOSYS` (`lv2_usbd_config_hid`).
            Lv2RequestKind::UsbdDetectEvent => Modeled,

            // Config store: handle and listener lifecycle on the
            // event-queue send path.
            Lv2RequestKind::ConfigOpen
            | Lv2RequestKind::ConfigClose
            | Lv2RequestKind::ConfigRemoveServiceListener
            | Lv2RequestKind::ConfigUnregisterService => Modeled,
            // The console reads the pad-manager descriptor from its device.
            // CellGov supplies a synthetic descriptor.
            Lv2RequestKind::ConfigGetServiceEvent
            | Lv2RequestKind::ConfigAddServiceListener
            | Lv2RequestKind::ConfigRegisterService => PartialState,

            // The placement of container blocks and of 64 KiB-page blocks is CellGov's own.
            // If such an allocation does not fit at the aligned cursor, CellGov searches for a gap.
            Lv2RequestKind::MemoryAllocate | Lv2RequestKind::MemoryAllocateFromContainer => {
                PartialState
            }
            Lv2RequestKind::MemoryFree => Modeled,
            // Total memory is the game-mode cap minus the size of live containers.
            // Available memory is total memory minus live allocations outside containers.
            // CellGov does not subtract the loaded image.
            Lv2RequestKind::MemoryGetUserMemorySize => PartialState,
            // CellGov starts the container serial at 1.
            // The console shares the serial counter across processes.
            Lv2RequestKind::MemoryContainerCreate => PartialState,

            Lv2RequestKind::ProcessExit
            | Lv2RequestKind::ProcessGetPid
            | Lv2RequestKind::ProcessGetPpid
            | Lv2RequestKind::ProcessGetSdkVersion
            | Lv2RequestKind::ProcessIsStack => Modeled,
            // CellGov does not derive a separate SELF-header identity for the child.
            // Dispatch reports the trailing arguments without applying them.
            Lv2RequestKind::ProcessSpawn => PartialState,
            // For a nonempty argv, CellGov records the exitspawn request and skips the re-spawn.
            // The process exits in both cases.
            Lv2RequestKind::ProcessExit2 => PartialState,
            // Firmware callers poll again after status 1 or 2.
            // CellGov returns 2 for a live process or the boot process's parent.
            // It returns `CELL_ESRCH` for an exited child or an unknown process.
            Lv2RequestKind::ProcessGetStatus => PartialState,
            // Real counts for modeled classes only.
            Lv2RequestKind::ProcessGetNumberOfObject => PartialState,
            // The console result is unestablished for these inputs:
            // - A missing title ID.
            // - A title ID longer than nine bytes.
            Lv2RequestKind::ProcessGetParamsfo => PartialState,
            Lv2RequestKind::ProcessGetPpuGuid => AbiOnly,
            // Unmodeled address nibbles answer CELL_EINVAL where real
            // LV2 consults sys_vm / mmapper state.
            Lv2RequestKind::ProcessIsSpuLockLineReservationAddress => PartialState,

            // Id-mint stubs with no backing object.
            Lv2RequestKind::TimerCreate
            | Lv2RequestKind::TimerDestroy
            | Lv2RequestKind::RwlockCreate
            | Lv2RequestKind::RwlockDestroy => AbiOnly,

            // The port keeps its type, its name and its queue.
            Lv2RequestKind::EventPortCreate | Lv2RequestKind::EventPortDestroy => Modeled,

            Lv2RequestKind::PpuThreadYield
            | Lv2RequestKind::PpuThreadExit
            | Lv2RequestKind::PpuThreadJoin
            | Lv2RequestKind::PpuThreadStart => Modeled,
            // Dispatch refuses `JOINABLE` combined with `INTERRUPT`.
            // With `INTERRUPT` set and `JOINABLE` clear, dispatch logs the flags and uses the default mode.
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
