//! A kernel run from its entry under CellGov's hypervisor, with no title,
//! until the first thing CellGov does not model.
//!
//! The run gives the evidence a hypervisor table is built from: the
//! repository reads the kernel makes, in order, and where it stops.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use cellgov_core::{
    CallEvent, CallNumber, CommitError, RefusedGpuCommand, RefusedSpuMfc, Runtime, RuntimeMode,
    SpuAreaError, StepError, UnsettledHostWrite,
};
use cellgov_diag::Thread;
use cellgov_effects::FaultKind;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, UnitStatus};
use cellgov_lv1::{
    allocated_storage, install_gpu_memory, page_table_storage, real_mode_size, shadow_storage,
    HypercallRefusal, MissingSectors, PausedThread, RefusedSegment, RepositoryRead, SectorSource,
    SegmentService, ALLOCATED_STORAGE_BASE, GPU_AUDIO_INTERRUPT, GPU_AUDIO_LINE_BASE,
    PAGE_TABLE_STORAGE_BASE, SHADOW_STORAGE_BASE,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, MemError, PageSize, Region, UnsourcedOrigin};
use cellgov_ppu::loader::checked_pt_loads;
use cellgov_ppu::mmu::{Partition, PartitionRefusal};
use cellgov_ppu::supervisor::SupervisorState;
use cellgov_ppu::{PpuExecutionUnit, FAULT_UNSOURCED_STORAGE};
use cellgov_ps3_abi::hw::ppu_interrupt::{VECTOR_SYSTEM_CALL, VECTOR_SYSTEM_RESET_THREAD1};
use cellgov_ps3_abi::hw::ppu_mmu::{rmls_of_limit, REAL_MODE_IGNORED_EA};
use cellgov_ps3_abi::hw::ppu_spr::{
    CTRL_CT_THREAD0, CTRL_CT_THREAD1, CTRL_TE_THREAD0, CTRL_TE_THREAD1,
};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_PR, MSR_SF};
use cellgov_ps3_abi::lv1::call::{STORAGE_READ, STORAGE_WRITE};
use cellgov_ps3_abi::lv1::disk_region::{DEV_HDD0_REGION, DEV_HDD1_REGION};
use cellgov_ps3_abi::lv1::flash_region::{DEV_FLASH2_REGION, DEV_FLASH3_REGION};
use cellgov_ps3_abi::lv1::partition::LPAR_ID_GAME_OS;
use cellgov_ps3_abi::lv1::repository::{field, first_field, lookup, RepositoryKey};
use cellgov_ps3_abi::lv1::storage_device_read::{
    DEV_FLASH_REGION, DISK_DEVICE_ID, FLASH_DEVICE_ID,
};
use cellgov_time::Budget;
use cellgov_trace::{TraceLevel, TraceWriter};

use super::device_mmio::{
    declare_device_mmio, device_access, device_interrupt_routes, device_owned, DeviceMmioAccess,
    DeviceMmioError, DeviceOwnedAccess,
};
use super::gpu_access::{gpu_access, GpuAccess};
use super::map::{map_kernel, KernelMapError};
use super::progress::{problem_state_pc, FirstProcess, KernelProgress, KernelWork};
use super::spe_area::{
    declare_spe_areas, open_spe_areas, refused_spe_area_access, spe_area_access, spe_area_regions,
    SpeAreaAccess,
};
use super::system_calls::SystemCallLog;
use crate::call_log::{note_pc, report_calls, report_gaps, report_pending_breaks};
use crate::stage::{enter_stage, Stage};
use crate::{now, BootSink, GuestStream, NullSink};

/// The budget of one step of either unit.
const STEP_BUDGET: u64 = 256;

/// The real address of the lowest storage window of CellGov's hypervisor:
/// its page table storage, its shadow storage or its allocated storage.
const HYPERVISOR_STORAGE_FLOOR: u64 = {
    let mut floor = PAGE_TABLE_STORAGE_BASE;
    if SHADOW_STORAGE_BASE < floor {
        floor = SHADOW_STORAGE_BASE;
    }
    if ALLOCATED_STORAGE_BASE < floor {
        floor = ALLOCATED_STORAGE_BASE;
    }
    floor
};

/// How many step-end pcs of each hardware thread a run keeps.
pub const RECENT_PCS: usize = 8;

/// The CTRL enable bits that CellGov sets at boot.
///
/// Thread 1 waits until thread 0 releases the kernel's claim word.
///
/// Facts: `topic:hw.ppu.enabled_threads`.
const ENABLED_THREADS: u32 = CTRL_TE_THREAD0 | CTRL_TE_THREAD1;

/// The CTRL value that hardware thread `thread` reads while its sibling
/// runs: its own thread in CT and [`ENABLED_THREADS`] in TE.
///
/// [CBE-Handbook p:307 s:10.4.4] CT names the thread that reads CTRL, and TE holds the enabled threads.
fn ctrl_of(thread: u8) -> u32 {
    let current = match thread {
        0 => CTRL_CT_THREAD0,
        _ => CTRL_CT_THREAD1,
    };
    current | ENABLED_THREADS
}

/// Why a kernel run from its entry stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelRunStop {
    /// CellGov's hypervisor refused a hypercall.
    Refused(HypercallRefusal),
    /// A host write changed a DMA window that a register file cannot
    /// settle, so the write landed nothing.
    HostWriteUnsettled(UnsettledHostWrite),
    /// CellGov stops at the MFC of a physical SPU.
    SpuMfc(RefusedSpuMfc),
    /// CellGov stops at the FIFO of a GPU context: at a command, or at a
    /// guest store to the FIFO words.
    GpuCommand(RefusedGpuCommand),
    /// A hardware thread faulted.
    Fault {
        /// The PPE hardware thread that faulted.
        thread: u8,
        /// The fault.
        fault: FaultKind,
        /// The PPU state that CellGov does not model, when it is the cause.
        unmodelled_state: Option<&'static str>,
        /// The address of the faulting instruction, when the unit named it.
        pc: Option<u64>,
    },
    /// A unit that is no hardware thread faulted, such as the unit of a
    /// physical SPU.
    UnitFault {
        /// The unit that faulted.
        unit: UnitId,
        /// The fault.
        fault: FaultKind,
        /// The address of the faulting instruction, when the unit named it.
        /// For an SPU, it is a local store address.
        pc: Option<u64>,
    },
    /// A hardware thread accessed the MMIO of a device. The console
    /// performs the access, and no word that CellGov models answers it.
    DeviceMmio(DeviceMmioAccess),
    /// A hardware thread reached a byte of guest memory that a device
    /// owns, so CellGov does not know the byte's value.
    DeviceOwned(DeviceOwnedAccess),
    /// A hardware thread accessed a byte of the GPU's registers or local
    /// memory. The console performs the access. CellGov does not hold the
    /// byte, or the model of a register word refuses the access.
    Gpu(GpuAccess),
    /// A hardware thread accessed the area of a physical SPU. The console
    /// performs the access, and CellGov does not model it.
    SpeArea(SpeAreaAccess),
    /// A hardware thread accessed or fetched a byte of guest memory whose
    /// value no source gives. The console performs the access.
    Unsourced {
        /// The PPE hardware thread.
        thread: u8,
        /// The address of the instruction, when the unit named it.
        pc: Option<u64>,
        /// The effective address of the first such byte of the access.
        ea: u64,
        /// The real address of that byte.
        real: u64,
        /// The write that left the byte.
        origin: UnsourcedOrigin,
    },
    /// lv1 paused every hardware thread, and no wake can come.
    ///
    /// On the console, one of these wakes a paused thread:
    /// - an interrupt on an unmasked plug, which the runtime delivers: the
    ///   thread runs again and returns from `pause`;
    /// - in mode 0, the thread's decrementer. The runtime moves guest time
    ///   to the earliest decrementer deadline, and the thread returns from
    ///   `pause` there.
    ///
    /// With both threads paused, no thread runs to raise a plug. So the run
    /// stops here only when no thread holds a mode 0 pause.
    NoWake {
        /// The paused threads, in thread order.
        paused: Vec<PausedThread>,
    },
    /// The run reached its step cap.
    StepCap,
    /// The runtime refused a step for another reason.
    Step(StepError),
    /// The runtime refused to commit a step.
    Commit {
        /// The unit that made the step.
        unit: UnitId,
        /// The address of the step's last instruction, when the unit named it.
        pc: Option<u64>,
        /// The effect that the runtime refused, and why.
        error: CommitError,
    },
}

/// What a kernel run from its entry produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelRun {
    /// The steps the runtime took, both units together.
    pub steps: usize,
    /// Why the run stopped.
    pub stop: KernelRunStop,
    /// The storage region whose sectors CellGov could not give, and why,
    /// when [`Self::stop`] is the refusal of the completion of a storage read
    /// or write for that reason.
    pub missing_sectors: Option<MissingSectors>,
    /// The sources of the run's storage sectors, from
    /// [`SectorSources::identities`](cellgov_lv1::SectorSources::identities).
    ///
    /// No state hash covers a source. Two runs whose lists differ had
    /// different inputs, also when their state hashes agree.
    pub sector_identities: Vec<(u64, u64, [u8; 32])>,
    /// The identity of the run's program segment service, or `None` when
    /// the run has none. No state hash covers the service.
    pub segment_service: Option<[u8; 32]>,
    /// Each program segment request that ended with a failed authentication
    /// for the kernel, in order. The last one can be a request that gave the
    /// kernel no value; see [`cellgov_lv1::Hypervisor::refused_segments`].
    pub refused_segments: Vec<RefusedSegment>,
    /// The last request for a segment of a program that the service accepted;
    /// see [`cellgov_lv1::Hypervisor::last_opened_program`]. Its header tells
    /// which program the kernel opened last.
    pub last_opened_program: Option<cellgov_lv1::SegmentRequest>,
    /// The last request for a segment of a PRX module, as for
    /// [`Self::last_opened_program`].
    pub last_opened_module: Option<cellgov_lv1::SegmentRequest>,
    /// Each read and write of storage sectors that the kernel asked for and
    /// the hypervisor got, in order. The hypervisor can refuse the last one. A
    /// call from problem state is not among them, because lv1 gives it to no
    /// storage handler.
    pub storage_requests: Vec<KernelStorageRequest>,
    /// Every repository read the kernel made, in order.
    pub repository_reads: Vec<RepositoryRead>,
    /// Every byte the kernel wrote to the logical console.
    pub console: Vec<u8>,
    /// Where hardware thread 0 is when the run stops. It is `None` when
    /// the runtime holds no PPU unit with supervisor registers under its id.
    pub thread0: Option<KernelPosition>,
    /// Where hardware thread 1 is when the run stops, as for
    /// [`Self::thread0`].
    pub thread1: Option<KernelPosition>,
    /// Each distinct hypercall site of each hardware thread, by thread
    /// number, for the calls that the hypervisor got. A run keeps each pair of
    /// pc and number once, and keeps the call that the hypervisor refuses.
    pub hypercall_sites: [BTreeSet<KernelHypercallSite>; 2],
    /// The first process of the run, and the run's instructions and guest
    /// ticks.
    pub progress: KernelProgress,
}

/// What a traced kernel run from its entry produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TracedKernelRun {
    /// The run.
    pub run: KernelRun,
    /// The run's trace stream. Its header gives only the trace format. The
    /// run's scheduling records follow it, in order. Among them are each
    /// hypercall with its answer, and each interrupt that a hardware thread
    /// took. A [`TraceReader`](cellgov_trace::TraceReader) decodes them.
    pub records: Vec<u8>,
    /// The hash of the committed memory when the run stopped.
    pub memory_hash: u64,
    /// The [`Runtime::sync_state_hash`] when the run stopped. Neither hash
    /// covers the registers or the private memory of a unit.
    pub sync_hash: u64,
}

/// One hardware thread's unit when a run from its entry stops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelPosition {
    /// The address where the hardware thread stops.
    /// An unanswered hypercall leaves the PC at its `sc` instruction.
    pub pc: u64,
    /// The unit's machine state register.
    pub msr: u64,
    /// The unit's scheduling status, or `None` when the runtime gives none.
    pub status: Option<UnitStatus>,
    /// The unit's last hypercall that the hypervisor got, or `None`.
    pub last_hypercall: Option<KernelHypercall>,
    /// The unit's last system call, or `None` when it made none.
    pub last_system_call: Option<KernelSystemCall>,
    /// Where the unit last was in problem state, or `None` when it never
    /// was. It is the address of the next problem-state instruction at the
    /// end of a step. After a step that ends in a hypercall from problem
    /// state, it is the address of the `sc`. Only the steps that
    /// [`Self::recent_pcs`] counts set it.
    pub last_problem_pc: Option<u64>,
    /// The unit's pc at the end of each of its last committed steps that
    /// did not fault, oldest first. The run keeps at most [`RECENT_PCS`]
    /// of them. A step that faults is not among them: the PPU discards
    /// its batch and the pc stays where the step began (cellgov_ppu
    /// `unit/fault.rs` `fault_yield`). A step whose commit the runtime
    /// refuses is not among them either.
    pub recent_pcs: Vec<u64>,
}

/// One hypercall of a hardware thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelHypercall {
    /// The hypercall number from r11.
    pub number: u64,
    /// The values of r3 to r10 at the `sc`. A call can read fewer registers.
    pub args: [u64; 8],
    /// The address of the `sc` that made the call.
    pub pc: u64,
    /// The runtime step that made the call, counted from 1 over all units.
    pub step: usize,
}

/// One system call of a hardware thread to the kernel that runs on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelSystemCall {
    /// The system call number from r11.
    pub number: u64,
    /// The address of the `sc` that made the call.
    pub pc: u64,
    /// The runtime step that made the call, counted from 1 over all units.
    pub step: usize,
}

/// One read or write of storage sectors that the kernel asked for with
/// `storage_read` or `storage_write`. A read of the notification device,
/// whose id is -1, asks for its events and also counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelStorageRequest {
    /// Whether the request writes the sectors.
    pub write: bool,
    /// The id of the storage device, from r3.
    pub device: u64,
    /// The id of the device's region, from r4.
    pub region: u64,
    /// The first sector, from r5.
    pub sector: u64,
    /// The number of sectors, from r6.
    pub count: u64,
    /// The runtime step of the call, as [`KernelHypercall::step`].
    pub step: usize,
}

impl KernelStorageRequest {
    /// The request that `call` makes, or `None` when it is another call.
    fn of_call(call: &KernelHypercall) -> Option<Self> {
        let write = match call.number {
            STORAGE_READ => false,
            STORAGE_WRITE => true,
            _ => return None,
        };
        let [device, region, sector, count, ..] = call.args;
        Some(Self {
            write,
            device,
            region,
            sector,
            count,
            step: call.step,
        })
    }
}

/// One hypercall number that a hardware thread gave at one `sc`.
///
/// The order is by pc, then by number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct KernelHypercallSite {
    /// The address of the `sc`, as the unit's pc gives it.
    pub pc: u64,
    /// The hypercall number from r11.
    pub number: u64,
}

/// What a run records about one hardware thread's unit as it steps.
#[derive(Debug, Default)]
struct KernelTrail {
    last_hypercall: Option<KernelHypercall>,
    last_system_call: Option<KernelSystemCall>,
    last_problem_pc: Option<u64>,
    hypercall_sites: BTreeSet<KernelHypercallSite>,
    storage_requests: Vec<KernelStorageRequest>,
    recent_pcs: VecDeque<u64>,
}

impl KernelTrail {
    /// Keeps `call` as the last hypercall and as one of the sites. Keeps it
    /// also as a storage request if it is one and the kernel made it.
    ///
    /// `problem_state` tells whether a program made the call. lv1 answers a
    /// storage call from problem state itself, with no handler.
    ///
    /// Facts: `topic:lv1.dispatch.problem_state_refusal`.
    fn push_hypercall(&mut self, call: KernelHypercall, problem_state: bool) {
        self.hypercall_sites.insert(KernelHypercallSite {
            pc: call.pc,
            number: call.number,
        });
        if !problem_state {
            self.storage_requests
                .extend(KernelStorageRequest::of_call(&call));
        }
        self.last_hypercall = Some(call);
    }

    /// Keeps `pc` as the newest step-end pc and drops the oldest one past
    /// [`RECENT_PCS`].
    fn push_pc(&mut self, pc: u64) {
        if self.recent_pcs.len() == RECENT_PCS {
            self.recent_pcs.pop_front();
        }
        self.recent_pcs.push_back(pc);
    }
}

/// Gives the text of a run's logical console to a sink as it grows.
struct ConsoleFeed<'a> {
    sink: &'a dyn BootSink,
    /// How many bytes of the text the sink has.
    sent: usize,
}

impl ConsoleFeed<'_> {
    /// Sends the text that `rt` added since the last call.
    fn send_new(&mut self, rt: &Runtime) {
        let text = rt.hypervisor().console_text();
        debug_assert!(
            text.len() >= self.sent,
            "the console text shrank: a restore or a cap makes the feed skip text"
        );
        if text.len() > self.sent {
            self.sink
                .guest_text(GuestStream::LogicalConsole, &text[self.sent..]);
            self.sent = text.len();
        }
    }
}

/// Who gets what a run gives while it steps.
pub(super) struct RunOutput<'a> {
    console: ConsoleFeed<'a>,
    system_calls: SystemCallLog<'a>,
    /// See [`run_kernel_watched`].
    watch: &'a mut dyn FnMut(&Runtime, UnitId),
}

impl<'a> RunOutput<'a> {
    pub(super) fn new(
        sink: &'a dyn BootSink,
        firmware: &'a str,
        watch: &'a mut dyn FnMut(&Runtime, UnitId),
    ) -> Self {
        Self {
            console: ConsoleFeed { sink, sent: 0 },
            system_calls: SystemCallLog::new(sink, firmware),
            watch,
        }
    }
}

/// The units of the two hardware threads, by thread.
#[derive(Debug, Clone, Copy)]
pub(super) struct Threads([UnitId; 2]);

impl Threads {
    /// The hardware thread whose unit is `unit`, or `None` for another
    /// unit.
    fn thread_of(&self, unit: UnitId) -> Option<u8> {
        (0u8..)
            .zip(self.0)
            .find(|&(_, id)| id == unit)
            .map(|(t, _)| t)
    }

    /// The work of `rt` so far.
    fn work(&self, rt: &Runtime) -> KernelWork {
        KernelWork::of(rt, self.0.iter().filter_map(|&unit| ppu_unit(rt, unit)))
    }
}

/// Why a kernel run from its entry did not start.
#[derive(Debug, thiserror::Error)]
pub enum KernelRunError {
    /// The ELF does not map at its link address.
    #[error(transparent)]
    Map(#[from] KernelMapError),
    /// The real-mode address space refused a region, a segment or the area
    /// of a physical SPU.
    #[error("real-mode kernel address space: {source}")]
    RealMode {
        /// The address space's own account of the refusal.
        source: MemError,
    },
    /// The run did not declare the MMIO of the devices.
    #[error("device MMIO: {source}")]
    DeviceMmio {
        /// Why the run did not declare it.
        source: DeviceMmioError,
    },
    /// The runtime did not open the area of a physical SPU.
    #[error("SPU area: {source}")]
    SpuArea {
        /// The runtime's account of the refusal.
        source: SpuAreaError,
    },
    /// A segment's end passes the top of the address space.
    #[error("kernel segment at real address 0x{at:016x} with 0x{len:x} bytes overflows")]
    Overflow {
        /// The segment's real address.
        at: u64,
        /// Its file size.
        len: u64,
    },
    /// A segment, its zero fill included, reaches past the region.
    #[error(
        "kernel segment at real address 0x{at:016x} with 0x{len:x} bytes reaches past \
         real address 0x{end:x}, where the real-mode kernel region ends"
    )]
    OutsideRegion {
        /// The segment's real address.
        at: u64,
        /// Its memory size.
        len: u64,
        /// The real address where the region ends: the partition's real
        /// mode size.
        end: u64,
    },
    /// No repository row gives the partition's real mode size at the
    /// firmware.
    #[error("no repository row gives the real mode size at firmware {firmware}")]
    NoRealModeSize {
        /// The firmware version.
        firmware: String,
    },
    /// The partition's real mode size is a limit that no LPCR\[RMLS\]
    /// value selects.
    #[error("real mode size 0x{size:x} at firmware {firmware} is a limit no RMLS value selects")]
    RealModeSize {
        /// The firmware version.
        firmware: String,
        /// The size that the repository row gives.
        size: u64,
    },
    /// The partition's real mode size reaches past the lowest storage
    /// window of CellGov's hypervisor, so a real mode store would write
    /// hypervisor state.
    #[error(
        "real mode size 0x{size:x} at firmware {firmware} reaches the hypervisor storage \
         at real address 0x{storage:x}"
    )]
    RealModeOverStorage {
        /// The firmware version.
        firmware: String,
        /// The size that the repository row gives.
        size: u64,
        /// The real address of the lowest storage window of the hypervisor.
        storage: u64,
    },
    /// No repository row gives the partition address of the real mode
    /// region at the firmware.
    #[error("no repository row gives the real mode address at firmware {firmware}")]
    NoRealModeAddress {
        /// The firmware version.
        firmware: String,
    },
    /// The real mode region starts at a partition address other than 0.
    /// CellGov takes a real address as a partition address, so it models
    /// only the real mode offset 0.
    #[error(
        "real mode address 0x{addr:x} at firmware {firmware} is not 0, the only real mode \
         offset CellGov models"
    )]
    RealModeAddress {
        /// The firmware version.
        firmware: String,
        /// The address that the repository row gives.
        addr: u64,
    },
    /// The PPU refused the partition's resources.
    #[error("kernel partition: {source}")]
    Partition {
        /// The PPU's account of the refusal.
        source: PartitionRefusal,
    },
}

/// Runs the kernel ELF `elf` of the firmware version `firmware` from its
/// entry, on both PPE hardware threads, for at most `step_cap` steps.
///
/// Each kernel segment lies at its real address. CellGov answers repository reads with firmware-specific values.
/// [`KernelRunStop`] gives the reason the run stops.
///
/// Each thread starts in supervisor state with 64-bit mode on, MSR\[SF\],
/// and with every other register at 0:
/// - thread 0 at the ELF's entry;
/// - thread 1 at its system reset vector, [`VECTOR_SYSTEM_RESET_THREAD1`].
///
/// The MSR of thread 0 is the start MSR that lv1 gives the logical PPE
/// of a partition [OFW-4.93 lv1 a:0x2E0EA0].
///
/// Both threads use the partition from [`kernel_partition`].
/// A real-mode access at or beyond the partition limit takes a storage interrupt.
///
/// Each thread reads its own thread in CTRL CT, and both enabled threads
/// in TE. While lv1 holds the other thread paused, TE holds only the
/// reader's own thread.
///
/// # Errors
///
/// Returns a [`KernelRunError`] in these cases:
/// - the ELF does not map into the real-mode address space;
/// - a device MMIO region of `firmware` has no real address;
/// - no repository node gives the interrupt id of a companion controller
///   at `firmware`;
/// - the real-mode address space refuses a device MMIO span or word of
///   `firmware`;
/// - no partition comes from the repository rows of `firmware`;
/// - the runtime does not open the area of a physical SPU of `firmware`.
pub fn run_kernel_from_entry(
    elf: &[u8],
    firmware: &str,
    step_cap: usize,
) -> Result<KernelRun, KernelRunError> {
    run_kernel_with_services(elf, firmware, step_cap, &KernelServices::default())
}

/// What a host gives to a kernel run besides the kernel.
///
/// Each part is optional. The run stops by name at the first request that
/// needs a part that is not there.
#[derive(Clone, Default)]
pub struct KernelServices {
    /// The sectors of the region that the kernel mounts as `/dev_flash`.
    pub dev_flash: Option<Arc<dyn SectorSource>>,
    /// The sectors of the region for `/dev_flash2`.
    pub dev_flash2: Option<Arc<dyn SectorSource>>,
    /// The sectors of the region for `/dev_flash3`.
    pub dev_flash3: Option<Arc<dyn SectorSource>>,
    /// The sectors of the region of the disk for `/dev_hdd0`.
    pub dev_hdd0: Option<Arc<dyn SectorSource>>,
    /// The sectors of the region of the disk for `/dev_hdd1`.
    pub dev_hdd1: Option<Arc<dyn SectorSource>>,
    /// The service for the program segments that the kernel requests.
    pub segments: Option<Arc<dyn SegmentService>>,
}

impl KernelServices {
    /// Gives each part to `rt`, which has no step yet.
    pub(super) fn install(&self, rt: &mut Runtime) {
        let volumes = [
            (FLASH_DEVICE_ID, DEV_FLASH_REGION, &self.dev_flash),
            (FLASH_DEVICE_ID, DEV_FLASH2_REGION, &self.dev_flash2),
            (FLASH_DEVICE_ID, DEV_FLASH3_REGION, &self.dev_flash3),
            (DISK_DEVICE_ID, DEV_HDD0_REGION, &self.dev_hdd0),
            (DISK_DEVICE_ID, DEV_HDD1_REGION, &self.dev_hdd1),
        ];
        for (device, region, volume) in volumes {
            if let Some(volume) = volume {
                rt.set_sector_source(device, region, Arc::clone(volume));
            }
        }
        if let Some(segments) = &self.segments {
            rt.set_segment_service(Arc::clone(segments));
        }
    }
}

/// The run of [`run_kernel_from_entry`] with what `services` gives.
///
/// # Errors
///
/// Returns the errors of [`run_kernel_from_entry`].
pub fn run_kernel_with_services(
    elf: &[u8],
    firmware: &str,
    step_cap: usize,
    services: &KernelServices,
) -> Result<KernelRun, KernelRunError> {
    run_kernel_narrated(elf, firmware, step_cap, services, &NullSink)
}

/// The run of [`run_kernel_with_services`], which gives each byte of
/// [`KernelRun::console`] to `sink` while it runs.
///
/// The bytes go to [`BootSink::guest_text`] with
/// [`GuestStream::LogicalConsole`]. The sink also gets:
/// - the text that a program gives to `sys_tty_write`, as [`GuestStream::Tty`];
/// - a record of each hypercall that the hypervisor got;
/// - a record of what the kernel returns for each system call of a program;
/// - the gaps that the run met.
///
/// The sink changes no result of the run.
///
/// # Errors
///
/// Returns the errors of [`run_kernel_from_entry`].
pub fn run_kernel_narrated(
    elf: &[u8],
    firmware: &str,
    step_cap: usize,
    services: &KernelServices,
    sink: &dyn BootSink,
) -> Result<KernelRun, KernelRunError> {
    run_kernel_watched(elf, firmware, step_cap, services, sink, &mut |_, _| {})
}

/// The run of [`run_kernel_narrated`], which gives the runtime to `watch`
/// after each committed step of a hardware thread that does not fault, with
/// the unit of the thread. The step's records and text go to `sink` first.
///
/// # Errors
///
/// Returns the errors of [`run_kernel_from_entry`].
pub fn run_kernel_watched(
    elf: &[u8],
    firmware: &str,
    step_cap: usize,
    services: &KernelServices,
    sink: &dyn BootSink,
    watch: &mut dyn FnMut(&Runtime, UnitId),
) -> Result<KernelRun, KernelRunError> {
    let (mut rt, threads) = start_kernel(elf, firmware, step_cap)?;
    services.install(&mut rt);
    let output = RunOutput::new(sink, firmware, watch);
    Ok(run_started_kernel_to(&mut rt, firmware, threads, output))
}

/// The run of [`run_kernel_with_services`], with its records and the hashes
/// of its last state.
///
/// The runtime hashes the committed state after each step, so this run is
/// slower than [`run_kernel_with_services`].
///
/// # Errors
///
/// Returns the errors of [`run_kernel_from_entry`].
pub fn run_kernel_traced(
    elf: &[u8],
    firmware: &str,
    step_cap: usize,
    services: &KernelServices,
) -> Result<TracedKernelRun, KernelRunError> {
    // The PPU gives a hash record for each instruction, so the run keeps none.
    let mut trace = TraceWriter::with_levels(&[TraceLevel::Scheduling]);
    // A stream with no header reads as format 1. The ELF names no install.
    trace.record_header(&cellgov_compare::RunIdentity::default().trace_header());
    let (mut rt, threads) = start_kernel_with_trace(elf, firmware, step_cap, trace)?;
    rt.set_mode(RuntimeMode::DeterminismCheck);
    services.install(&mut rt);
    let run = run_started_kernel(&mut rt, firmware, threads);
    Ok(TracedKernelRun {
        run,
        records: rt.trace().bytes().to_vec(),
        memory_hash: rt.committed_memory_hash(),
        sync_hash: rt.sync_state_hash(),
    })
}

/// The runtime of [`run_kernel_from_entry`] before its first step, with
/// its two hardware threads. Its trace keeps the records of every level.
pub(super) fn start_kernel(
    elf: &[u8],
    firmware: &str,
    step_cap: usize,
) -> Result<(Runtime, Threads), KernelRunError> {
    start_kernel_with_trace(elf, firmware, step_cap, TraceWriter::new())
}

/// The runtime of [`start_kernel`], whose records go to `trace`.
fn start_kernel_with_trace(
    elf: &[u8],
    firmware: &str,
    step_cap: usize,
    trace: TraceWriter,
) -> Result<(Runtime, Threads), KernelRunError> {
    let entry = map_kernel(elf)?.entry;
    let partition = kernel_partition(firmware)?;
    let mem = real_mode_image(elf, partition.rm_limit(), firmware)?;
    let mut rt = Runtime::with_trace_writer(mem, Budget::new(STEP_BUDGET), step_cap, trace);
    rt.set_mode(RuntimeMode::FaultDriven);
    rt.set_hypervisor_firmware(firmware);
    rt.set_spe_translator(super::spe_translation::translate);
    route_device_lines(&mut rt, firmware)?;
    let threads = Threads([
        register_thread(&mut rt, 0, entry, partition),
        register_thread(&mut rt, 1, VECTOR_SYSTEM_RESET_THREAD1, partition),
    ]);
    open_spe_areas(&mut rt, firmware).map_err(|source| KernelRunError::SpuArea { source })?;
    Ok((rt, threads))
}

/// Runs `threads` in `rt` until the run stops.
pub(super) fn run_started_kernel(rt: &mut Runtime, firmware: &str, threads: Threads) -> KernelRun {
    let watch = &mut |_: &Runtime, _| {};
    let output = RunOutput::new(&NullSink, firmware, watch);
    run_started_kernel_to(rt, firmware, threads, output)
}

/// The run of [`run_started_kernel`], which goes to `output`.
pub(super) fn run_started_kernel_to(
    rt: &mut Runtime,
    firmware: &str,
    threads: Threads,
    mut output: RunOutput<'_>,
) -> KernelRun {
    let mut trails = [KernelTrail::default(), KernelTrail::default()];
    let mut first_process = None;
    if let Some(unit) = ppu_unit(rt, threads.0[0]) {
        let entry = Stage::Kernel(unit.state().pc);
        enter_stage(output.console.sink, now(rt), entry);
    }
    let stop = drive(
        rt,
        firmware,
        threads,
        &mut trails,
        &mut first_process,
        &mut output,
    );
    output.system_calls.finish(rt.steps_taken());
    report_pending_breaks(rt, output.console.sink);
    report_gaps(rt, output.console.sink);
    let hypercall_sites = trails
        .each_mut()
        .map(|t| std::mem::take(&mut t.hypercall_sites));
    let mut storage_requests = trails
        .each_mut()
        .map(|t| std::mem::take(&mut t.storage_requests))
        .concat();
    storage_requests.sort_by_key(|request| request.step);
    let [trail0, trail1] = trails;
    KernelRun {
        steps: rt.steps_taken(),
        stop,
        missing_sectors: rt.hypervisor().missing_sectors().cloned(),
        sector_identities: rt.hypervisor().sector_sources().identities().collect(),
        segment_service: rt.hypervisor().segment_service_identity(),
        refused_segments: rt.hypervisor().refused_segments().to_vec(),
        last_opened_program: rt.hypervisor().last_opened_program().cloned(),
        last_opened_module: rt.hypervisor().last_opened_module().cloned(),
        storage_requests,
        repository_reads: rt.hypervisor().repository_reads().to_vec(),
        console: rt.hypervisor().console_text().to_vec(),
        thread0: position(rt, threads.0[0], trail0),
        thread1: position(rt, threads.0[1], trail1),
        hypercall_sites,
        progress: KernelProgress {
            first_process,
            at_stop: threads.work(rt),
        },
    }
}

/// Routes the request line of each companion controller's register file at
/// `firmware` to its device interrupt id in `rt`; see
/// [`device_interrupt_routes`]. It also routes the line of the GPU's audio
/// device, when the memory of `rt` holds the registers of the device.
fn route_device_lines(rt: &mut Runtime, firmware: &str) -> Result<(), KernelRunError> {
    let routes = device_interrupt_routes(firmware)
        .map_err(|source| KernelRunError::DeviceMmio { source })?;
    for (base, interrupt) in routes {
        rt.route_register_line(base, interrupt);
    }
    if rt.memory().register_word(GPU_AUDIO_LINE_BASE).is_some() {
        rt.route_register_line(GPU_AUDIO_LINE_BASE, GPU_AUDIO_INTERRUPT);
    }
    Ok(())
}

/// The partition that the kernel's threads hold at entry at `firmware`.
///
/// - The real mode limit is `bi.pu.1.rm_size` from the repository rows.
/// - The real mode offset is the partition address of the region,
///   `bi.pu.1.rm_addr` from the repository rows. A CellGov real address
///   is a partition address, so CellGov models only the offset 0.
/// - HID6\[LB\] is that of [`Partition::INITIAL`].
/// - The partition has no page table. A page-table search before the kernel selects an address space stops the run.
///
/// [CBE-Handbook p:336 s:11.2] LPCR\[RMLS\] selects the real mode limit, from the sizes of Table 11-1.
///
/// # Errors
///
/// Returns a [`KernelRunError`] in these cases:
/// - no repository row gives the real mode size at `firmware`;
/// - no RMLS value selects that size;
/// - that size reaches past the lowest storage window of the hypervisor;
/// - no repository row gives the real mode address at `firmware`;
/// - that address is not 0;
/// - the PPU refuses the resources.
///
/// Facts: `topic:hw.ppu.kernel_partition`.
pub fn kernel_partition(firmware: &str) -> Result<Partition, KernelRunError> {
    let size = real_mode_size(firmware).ok_or_else(|| KernelRunError::NoRealModeSize {
        firmware: firmware.to_owned(),
    })?;
    let offset = real_mode_offset(firmware, real_mode_address(firmware))?;
    real_mode_partition(firmware, size, offset)
}

/// The GameOS partition's `bi.pu.<id>.rm_addr` at `firmware`, with `<id>`
/// from `bi.pu`, or `None` when no repository row gives either value.
fn real_mode_address(firmware: &str) -> Option<u64> {
    let node = |n3: u64, n4: u64| {
        let key = RepositoryKey {
            lpar: LPAR_ID_GAME_OS,
            n1: first_field(b"bi", 0),
            n2: field(b"pu", 0),
            n3,
            n4,
        };
        lookup(&key, firmware).map(|node| node.v1)
    };
    let pu = node(0, 0)?;
    node(pu, field(b"rm_addr", 0))
}

/// The real mode offset at `firmware` when the region starts at the
/// partition address `addr`.
///
/// # Errors
///
/// Returns [`KernelRunError::NoRealModeAddress`] when `addr` is `None`,
/// and [`KernelRunError::RealModeAddress`] when `addr` is not 0.
pub(super) fn real_mode_offset(firmware: &str, addr: Option<u64>) -> Result<u64, KernelRunError> {
    match addr {
        None => Err(KernelRunError::NoRealModeAddress {
            firmware: firmware.to_owned(),
        }),
        Some(0) => Ok(0),
        Some(addr) => Err(KernelRunError::RealModeAddress {
            firmware: firmware.to_owned(),
            addr,
        }),
    }
}

/// The partition of [`kernel_partition`] with the real mode size `size`
/// and the real mode offset `offset` at `firmware`.
///
/// The region at real address 0 ends at `size`. A size past
/// [`HYPERVISOR_STORAGE_FLOOR`] would let a real mode store write the
/// hypervisor's own storage, outside the effects path.
///
/// # Errors
///
/// - [`KernelRunError::RealModeSize`] if no RMLS value selects the limit.
/// - [`KernelRunError::RealModeOverStorage`] if `size` extends into hypervisor storage.
/// - [`KernelRunError::Partition`] if the PPU refuses the resources.
pub(super) fn real_mode_partition(
    firmware: &str,
    size: u64,
    offset: u64,
) -> Result<Partition, KernelRunError> {
    if rmls_of_limit(size).is_none() {
        return Err(KernelRunError::RealModeSize {
            firmware: firmware.to_owned(),
            size,
        });
    }
    if size > HYPERVISOR_STORAGE_FLOOR {
        return Err(KernelRunError::RealModeOverStorage {
            firmware: firmware.to_owned(),
            size,
            storage: HYPERVISOR_STORAGE_FLOOR,
        });
    }
    Partition::without_page_table(size, offset, Partition::INITIAL.lb())
        .map_err(|source| KernelRunError::Partition { source })
}

/// Registers the unit of hardware thread `thread` in `rt`, at `pc`, with
/// the resources of `partition`.
fn register_thread(rt: &mut Runtime, thread: u8, pc: u64, partition: Partition) -> UnitId {
    rt.register_unit_with(|id| {
        let mut unit = PpuExecutionUnit::new(id);
        let mut supervisor = SupervisorState::new(MSR_SF);
        supervisor.partition = partition;
        unit.state_mut().set_supervisor(Some(supervisor));
        unit.state_mut().pc = pc;
        unit.fix_ctrl(ctrl_of(thread));
        unit
    })
}

/// The unit `unit` of `rt`, with what `trail` recorded about it.
fn position(rt: &Runtime, unit: UnitId, trail: KernelTrail) -> Option<KernelPosition> {
    let state = ppu_unit(rt, unit)?.state();
    Some(KernelPosition {
        pc: state.pc,
        msr: state.supervisor()?.msr,
        status: rt.registry().effective_status(unit),
        last_hypercall: trail.last_hypercall,
        last_system_call: trail.last_system_call,
        last_problem_pc: trail.last_problem_pc,
        recent_pcs: trail.recent_pcs.into(),
    })
}

/// The PPU unit `id` of `rt`, or `None` when `id` is not a PPU unit.
fn ppu_unit(rt: &Runtime, id: UnitId) -> Option<&PpuExecutionUnit> {
    rt.registry()
        .get(id)?
        .as_any()
        .downcast_ref::<PpuExecutionUnit>()
}

/// Steps `rt` until it stops, and says why. Each step of the unit of
/// hardware thread `t` goes into `trails[t]`. A fault of any unit stops the
/// run:
/// - [`fault_stop`] gives the stop for a hardware thread;
/// - [`KernelRunStop::UnitFault`] is the stop for another unit.
///
/// `first_process` gets the kernel's entry into its first process, which
/// does not stop the run. `output` gets the text and the system calls of each
/// step.
///
/// The loop has no bound of its own: the runtime's step cap ends it.
fn drive(
    rt: &mut Runtime,
    firmware: &str,
    threads: Threads,
    trails: &mut [KernelTrail; 2],
    first_process: &mut Option<FirstProcess>,
    output: &mut RunOutput<'_>,
) -> KernelRunStop {
    loop {
        let mut step = match rt.step() {
            Ok(step) => step,
            Err(error) => {
                take_hypercalls(rt, threads, trails, output);
                output.console.send_new(rt);
                return step_refusal(rt, error);
            }
        };
        let thread = threads.thread_of(step.unit);
        let step_pc = step.result.local_diagnostics.pc;
        let runs_on = thread.map_or(Thread::Unit(step.unit), Thread::Hardware);
        note_pc(rt, output.console.sink, runs_on, step_pc);
        let fault = step.result.fault.map(|fault| match thread {
            Some(thread) => fault_stop(rt, firmware, thread, fault, &step.result),
            None => KernelRunStop::UnitFault {
                unit: step.unit,
                fault,
                pc: step_pc,
            },
        });
        // The run stops before the commit, so no refused store lands.
        if let Some(access) =
            thread.and_then(|thread| refused_spe_area_access(rt, firmware, thread, &step))
        {
            take_hypercalls(rt, threads, trails, output);
            output.console.send_new(rt);
            return KernelRunStop::SpeArea(access);
        }
        let committed = rt.commit_step(&mut step);
        take_hypercalls(rt, threads, trails, output);
        output.console.send_new(rt);
        if let Err(error) = committed {
            return KernelRunStop::Commit {
                unit: step.unit,
                pc: step_pc,
                error,
            };
        }
        if let Some(stop) = fault {
            return stop;
        }
        let (Some(thread), Some(unit)) = (thread, ppu_unit(rt, step.unit)) else {
            continue;
        };
        let system_call = system_call_of(&step.result, unit, rt.steps_taken());
        let (at, memory) = (rt.steps_taken(), rt.memory());
        output
            .system_calls
            .take_step(thread, unit, &step.result, system_call, at, memory);
        if let Some(trail) = trails.get_mut(usize::from(thread)) {
            trail.push_pc(unit.state().pc);
            if let Some(call) = system_call {
                trail.last_system_call = Some(call);
            }
            if let Some(pc) = last_problem_pc(&step.result, unit) {
                trail.last_problem_pc = Some(pc);
            }
        }
        if let (None, Some(entry)) = (&first_process, problem_state_pc(unit)) {
            *first_process = Some(FirstProcess {
                thread,
                from: step_pc,
                entry,
                step: rt.steps_taken(),
                work: threads.work(rt),
            });
            enter_stage(output.console.sink, now(rt), Stage::FirstProcess(entry));
        }
        (output.watch)(rt, step.unit);
    }
}

/// The stop for the fault `fault` of hardware thread `thread` in the
/// uncommitted step `result` of `rt`, a run of the kernel at `firmware`.
///
/// The stop is one of these:
/// - [`KernelRunStop::DeviceMmio`] for an access to the MMIO of a device;
/// - [`KernelRunStop::DeviceOwned`] for an access to a byte that a device
///   owns in `rt`'s memory;
/// - [`KernelRunStop::Gpu`] for an access to a byte of the GPU that
///   CellGov does not hold, or that a register word of the GPU refuses;
/// - [`KernelRunStop::SpeArea`] for an access to the area of a physical
///   SPU;
/// - [`KernelRunStop::Unsourced`] for an access or a fetch that reaches a
///   byte whose value no source gives;
/// - [`KernelRunStop::Fault`] for any other fault.
pub(super) fn fault_stop(
    rt: &Runtime,
    firmware: &str,
    thread: u8,
    fault: FaultKind,
    result: &ExecutionStepResult,
) -> KernelRunStop {
    if let Some(access) = device_access(firmware, thread, fault, result) {
        return KernelRunStop::DeviceMmio(access);
    }
    if let Some(access) = device_owned(firmware, thread, fault, result, rt.memory()) {
        return KernelRunStop::DeviceOwned(access);
    }
    if let Some(access) = gpu_access(firmware, thread, fault, result) {
        return KernelRunStop::Gpu(access);
    }
    if let Some(access) = spe_area_access(firmware, thread, fault, result) {
        return KernelRunStop::SpeArea(access);
    }
    let pc = result.local_diagnostics.pc;
    if let Some((ea, real, origin)) = unsourced_access(rt, fault, result) {
        return KernelRunStop::Unsourced {
            thread,
            pc,
            ea,
            real,
            origin,
        };
    }
    KernelRunStop::Fault {
        thread,
        fault,
        unmodelled_state: result.local_diagnostics.unmodelled_state,
        pc,
    }
}

/// The effective and the real address of the unsourced byte that the fault
/// `fault` of `result` names, and the write that left it. `None` for any
/// other fault, or when the memory of `rt` has a value for the byte.
fn unsourced_access(
    rt: &Runtime,
    fault: FaultKind,
    result: &ExecutionStepResult,
) -> Option<(u64, u64, UnsourcedOrigin)> {
    if fault != FaultKind::Guest(FAULT_UNSOURCED_STORAGE) {
        return None;
    }
    let diag = &result.local_diagnostics;
    let (ea, real) = (diag.faulting_ea?, diag.faulting_ra?);
    let (_, origin) = rt.memory().unsourced_byte(real, 1)?;
    Some((ea, real, origin))
}

/// The stop for the step refusal `error` of `rt`.
///
/// A run whose units are all parked, with a thread that lv1 paused,
/// stops at [`KernelRunStop::NoWake`].
fn step_refusal(rt: &Runtime, error: StepError) -> KernelRunStop {
    match error {
        StepError::HypercallRefused => match rt.hypervisor().refusal() {
            Some(refusal) => KernelRunStop::Refused(refusal),
            None => KernelRunStop::Step(StepError::HypercallRefused),
        },
        StepError::HostWriteUnsettled => match rt.unsettled_host_write() {
            Some(stop) => KernelRunStop::HostWriteUnsettled(stop),
            None => KernelRunStop::Step(StepError::HostWriteUnsettled),
        },
        StepError::SpuMfcRefused => match rt.refused_spu_mfc() {
            Some(stop) => KernelRunStop::SpuMfc(stop),
            None => KernelRunStop::Step(StepError::SpuMfcRefused),
        },
        StepError::GpuCommandRefused => match rt.refused_gpu_command() {
            Some(stop) => KernelRunStop::GpuCommand(stop),
            None => KernelRunStop::Step(StepError::GpuCommandRefused),
        },
        StepError::MaxStepsExceeded => KernelRunStop::StepCap,
        StepError::AllBlocked => {
            let paused: Vec<PausedThread> = rt
                .hypervisor()
                .groups()
                .interrupt()
                .paused()
                .threads()
                .collect();
            if paused.is_empty() {
                KernelRunStop::Step(StepError::AllBlocked)
            } else {
                KernelRunStop::NoWake { paused }
            }
        }
        error => KernelRunStop::Step(error),
    }
}

/// Takes the hypercalls that the hypervisor got in the last step of `rt` into
/// the trail of their thread, and reports what the step recorded.
fn take_hypercalls(
    rt: &Runtime,
    threads: Threads,
    trails: &mut [KernelTrail; 2],
    output: &RunOutput<'_>,
) {
    for event in &rt.observations().calls {
        let CallEvent::Made(made) = event else {
            continue;
        };
        let (CallNumber::Hypercall(number), Some(pc)) = (made.number, made.pc) else {
            continue;
        };
        let call = KernelHypercall {
            number,
            args: made.args,
            pc,
            step: made.step as usize,
        };
        let thread = threads.thread_of(made.unit);
        if let Some(trail) = thread.and_then(|t| trails.get_mut(usize::from(t))) {
            trail.push_hypercall(call, made.problem_state);
        }
    }
    report_calls(rt, output.console.sink);
}

/// The system call that `unit` made in the runtime step `step` with the
/// result `result`, or `None` when it made none.
///
/// The interrupt of the call changes no general register
/// [PPC-Book3 p:73 s:5.5.13]. It ends the step at the vector, so r11 still
/// holds the number.
fn system_call_of(
    result: &ExecutionStepResult,
    unit: &PpuExecutionUnit,
    step: usize,
) -> Option<KernelSystemCall> {
    let interrupt = result.local_diagnostics.interrupt?;
    if interrupt.vector != VECTOR_SYSTEM_CALL {
        return None;
    }
    Some(KernelSystemCall {
        number: unit.state().gpr[11],
        pc: result.local_diagnostics.pc?,
        step,
    })
}

/// The address of the next problem-state instruction of `unit` after its
/// step `result`, or `None` when the step was in supervisor state only.
///
/// An interrupt from problem state leaves that address in SRR0. For a system
/// call, it is the instruction after the `sc` [PPC-Book3 p:73 s:5.5.13]. A
/// hypercall leaves the pc at its `sc` until the next step.
fn last_problem_pc(result: &ExecutionStepResult, unit: &PpuExecutionUnit) -> Option<u64> {
    problem_state_pc(unit).or_else(|| {
        let interrupt = result.local_diagnostics.interrupt?;
        (interrupt.srr1 & MSR_PR != 0).then_some(interrupt.srr0)
    })
}

/// The real address space of [`real_mode_memory`], with each segment of
/// the kernel ELF `elf` at its real address in the region at real
/// address 0.
///
/// The caller has mapped `elf` with `map_kernel`, which checks the
/// segments and bounds their span by
/// [`KERNEL_SPAN_LIMIT`](super::map::KERNEL_SPAN_LIMIT). That span
/// starts at the lowest segment, so this function checks that each
/// segment ends inside the region.
fn real_mode_image(
    elf: &[u8],
    rm_size: u64,
    firmware: &str,
) -> Result<GuestMemory, KernelRunError> {
    let segments = checked_pt_loads(elf).map_err(|source| KernelMapError::Elf { source })?;
    let mut mem = real_mode_memory(rm_size, firmware)?;
    for s in segments.iter().filter(|s| s.memsz != 0) {
        // [PPC-Book3 p:29 s:4.2.6] Real addressing ignores EA bit 1, and EA bit 0 picks the mechanism that forms the real address.
        let real = s.vaddr & !REAL_MODE_IGNORED_EA;
        // A segment past the region would lose its zero fill unreported.
        if real.checked_add(s.memsz).is_none_or(|end| end > rm_size) {
            return Err(KernelRunError::OutsideRegion {
                at: real,
                len: s.memsz,
                end: rm_size,
            });
        }
        if s.filesz > 0 {
            let from = s.file_offset as usize;
            commit(&mut mem, real, &elf[from..from + s.filesz as usize])?;
        }
        if s.executable {
            mem.declare_code(real, s.memsz);
        }
    }
    Ok(mem)
}

/// The real address space of a kernel run, before the kernel's segments:
/// - one zeroed region at real address 0, `rm_size` bytes long;
/// - the storage of CellGov's hypervisor for its page table;
/// - the GPU's memory at `firmware`, as [`install_gpu_memory`] gives it;
/// - the storage of CellGov's hypervisor for the shadow pages of the
///   logical SPEs;
/// - the storage of CellGov's hypervisor for the pages of the regions
///   that `allocate_memory` creates;
/// - an unmodelled span over each MMIO region of the devices at
///   `firmware`;
/// - a reserved region at each window of the area of each physical SPU at
///   `firmware`, and an unmodelled span over the rest of the area;
/// - a reserved region at each window of the privilege 1 area of the same
///   SPUs.
///
/// `rm_size` is the partition's real mode size, so each real-mode access
/// that the partition admits finds memory.
fn real_mode_memory(rm_size: u64, firmware: &str) -> Result<GuestMemory, KernelRunError> {
    let mut regions = vec![
        Region::new(0, rm_size as usize, "lv2 real", PageSize::Page64K),
        page_table_storage(),
        shadow_storage(),
        allocated_storage(),
    ];
    regions.extend(spe_area_regions(firmware));
    let mut mem =
        GuestMemory::from_regions(regions).map_err(|source| KernelRunError::RealMode { source })?;
    declare_device_mmio(&mut mem, firmware)
        .map_err(|source| KernelRunError::DeviceMmio { source })?;
    declare_spe_areas(&mut mem, firmware).map_err(|source| KernelRunError::RealMode { source })?;
    install_gpu_memory(&mut mem, firmware).map_err(|source| KernelRunError::RealMode { source })?;
    Ok(mem)
}

/// Writes `bytes` at real address `at`.
fn commit(mem: &mut GuestMemory, at: u64, bytes: &[u8]) -> Result<(), KernelRunError> {
    let len = bytes.len() as u64;
    let range =
        ByteRange::new(GuestAddr::new(at), len).ok_or(KernelRunError::Overflow { at, len })?;
    mem.apply_commit(range, bytes)
        .map_err(|source| KernelRunError::RealMode { source })
}

#[cfg(test)]
#[path = "tests/from_entry/from_entry_gpu_tests.rs"]
mod gpu_tests;

#[cfg(test)]
#[path = "tests/from_entry/from_entry_route_tests.rs"]
mod route_tests;

#[cfg(test)]
#[path = "tests/from_entry/from_entry_storage_tests.rs"]
mod storage_tests;
