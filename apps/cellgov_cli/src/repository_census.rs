//! Replaces one PUP's `repository_read.tsv` rows with reads from the kernel
//! that `kernel.tsv` names for the PUP.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cellgov_boot::kernel::{
    program_paths, run_kernel_narrated, CacheVolume, DeviceMmioAccess, DeviceMmioCause,
    DeviceOwnedAccess, DeviceOwnedCause, DiskVolume, DiskVolumeError, FlashVolume,
    FlashVolumeError, GpuAccess, GpuWindow, KernelPosition, KernelRun, KernelRunError,
    KernelRunStop, KernelServices, KernelStorageRequest, KernelWork, SegmentServiceUnavailable,
    SelfSegmentService, SpeAreaAccess, SpeAreaCause,
};
use cellgov_install::firmware_verify::{load_manifest, FirmwareVerifyError};
use cellgov_install::manifest::Sha256;
use cellgov_lv1::{
    HypercallRefusal, MissingSectors, RefusedSegment, SegmentRefusal, SegmentRequest,
};
use cellgov_lv1_archive::{self as lv1_archive, RepositoryReadRow, REPOSITORY_READ};
use cellgov_lv2_archive::{self as archive, ExtractionError};
use cellgov_ps3_abi::format::dev_flash::DEV_FLASH3_MOUNT;
use cellgov_ps3_abi::lv1::call as lv1_call;
use cellgov_ps3_abi::lv1::spe::{LOGICAL_SPE_PRIV2_OFFSET, LOGICAL_SPE_PROBLEM_OFFSET};
use cellgov_ps3_abi::lv2::syscall as lv2_syscall;

use crate::cli::exit::CommandError;
use crate::cli::keys::ProcessKeyVault;
use crate::cli::parse::RepositoryCensusArgs;
use crate::cli::self_load::{decrypt_ppu_self, load_file};
use crate::game::StderrSink;
use crate::guest_output::{GuestOutput, GuestOutputError};
use crate::lv2_tables::{check_committed_kernel, CommittedKernelError};

#[derive(Debug, thiserror::Error)]
enum RepositoryCensusError {
    #[error(transparent)]
    PupTable(#[from] crate::lv2_tables::CommittedPupError),
    #[error(transparent)]
    Extraction(#[from] ExtractionError),
    #[error(transparent)]
    Kernel(#[from] CommittedKernelError),
    #[error("boot kernel: {0}")]
    Boot(#[from] KernelRunError),
    #[error("/dev_flash volume: {0}")]
    DevFlash(#[from] FlashVolumeError),
    #[error("/dev_flash3 volume: {0}")]
    DevFlash3(#[source] FlashVolumeError),
    #[error("/dev_hdd0 volume: {0}")]
    DevHdd0(#[from] DiskVolumeError),
    #[error(transparent)]
    DevFlashManifest(#[from] FirmwareVerifyError),
    #[error("--dev-flash holds firmware {version} of PUP {found}, and --pup-sha256 is {expected}")]
    DevFlashFirmware {
        version: String,
        found: String,
        expected: String,
    },
    #[error(
        "the boot stopped after {steps} steps and {reads} repository reads, because a sector \
         source gave no bytes: {missing}"
    )]
    SectorSource {
        steps: usize,
        reads: usize,
        /// The region and the reason, boxed to keep the error small.
        missing: Box<MissingSectors>,
    },
    #[error(
        "the kernel's reads depend on this host's keys, so the boot of {steps} steps and {reads} \
         repository reads gives no rows: {refused}"
    )]
    SegmentKey {
        steps: usize,
        reads: usize,
        refused: RefusedSegment,
    },
    #[error(
        "this host has too little memory for the kernel's program segments, so the boot of {steps} \
         steps and {reads} repository reads gives no rows: {refused}"
    )]
    SegmentHostMemory {
        steps: usize,
        reads: usize,
        refused: RefusedSegment,
    },
    #[error(
        "the boot stopped after {steps} steps and {reads} repository reads at {what}, and this \
         host has no service for program segments: {unavailable}"
    )]
    NoSegmentService {
        steps: usize,
        reads: usize,
        /// What the hypervisor refused.
        what: &'static str,
        unavailable: SegmentServiceUnavailable,
    },
    #[error(
        "the boot reached the step cap of {max_steps} after {steps} steps and {reads} repository \
         reads, before CellGov's hypervisor stopped it; {}; {}; raise --max-steps",
        render_position(0, threads[0].as_ref()),
        render_position(1, threads[1].as_ref())
    )]
    StepCap {
        max_steps: usize,
        steps: usize,
        reads: usize,
        /// Where hardware threads 0 and 1 are, boxed to keep the error small.
        threads: Box<[Option<KernelPosition>; 2]>,
    },
    #[error("write stdout: {source}")]
    Stdout {
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    MixedRead(#[from] lv1_archive::MixedRepositoryRead),
    #[error("read existing {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("parse existing {}: {source}", REPOSITORY_READ.name)]
    Parse {
        #[source]
        source: cellgov_archive::ArchiveError,
    },
    #[error("render {}: {source}", REPOSITORY_READ.name)]
    Render {
        #[source]
        source: cellgov_archive::ArchiveError,
    },
    #[error("create output directory {}: {source}", path.display())]
    CreateOutput {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    GuestOutput(#[from] GuestOutputError),
}

/// Runs `cellgov dev repository-census`. `quiet` is the global `--quiet`,
/// which mutes the guest's text.
pub(crate) fn run(
    args: &RepositoryCensusArgs,
    vfs_flag: Option<&Path>,
    quiet: bool,
) -> Result<(), CommandError> {
    args.log.hold();
    let vfs_root = crate::cli::title::resolve_ps3_vfs_root(vfs_flag)?;
    let raw = load_file(&args.path.to_string_lossy())?;
    let elf = decrypt_ppu_self(&raw, &args.path.to_string_lossy(), &vfs_root)?;
    let failed =
        |error: RepositoryCensusError| CommandError::failed(format!("repository-census: {error}"));
    let mut out = std::io::stdout().lock();
    let guest = open_guest_output(args, quiet).map_err(|e| failed(e.into()))?;
    let subject = crate::boot_log::Subject {
        id: Some("lv2-kernel".to_string()),
        title: Some(format!("none, the LV2 kernel {}", args.path.display())),
        firmware: Some(args.fw.clone()),
        paths: Vec::new(),
    };
    let log = args.log.clone();
    let guest = guest.with_later_log(move || log.open(&vfs_root, &subject));
    let boot = emit(&StderrSink { guest }, args, &elf, &mut out).map_err(failed)?;
    crate::boot_log::stopped(crate::boot_log::Stop {
        outcome: "boot stopped",
        steps: boot.steps,
    });
    let end = format!(
        "firmware {} PUP {} -> {} reads of {} nodes in {} steps; stopped at {}; \
         {}; {} ({} under {})",
        args.fw,
        args.pup_sha256,
        boot.repository_reads.len(),
        boot.repository_reads
            .iter()
            .map(|read| read.key)
            .collect::<BTreeSet<_>>()
            .len(),
        boot.steps,
        end_text(&boot),
        render_position(0, boot.thread0.as_ref()),
        render_position(1, boot.thread1.as_ref()),
        REPOSITORY_READ.file(),
        args.output_dir.display()
    );
    write_line(out, &end).map_err(failed)
}

/// Opens the guest output of `args`. An emptied table would lose the rows of
/// every other PUP, so the raw file cannot be the table.
///
/// # Errors
///
/// Returns the errors of [`GuestOutput::open`].
pub(crate) fn open_guest_output(
    args: &RepositoryCensusArgs,
    quiet: bool,
) -> Result<GuestOutput, GuestOutputError> {
    let table = args.output_dir.join(REPOSITORY_READ.file());
    let others = [
        ("the kernel", args.path.clone()),
        ("the repository read table", table),
    ];
    GuestOutput::open(&args.guest_output, quiet, &others)
}

fn device_mmio_text(access: &DeviceMmioAccess) -> String {
    let region = &access.region;
    let at = match access.pc {
        Some(pc) => format!(" at pc 0x{pc:016x}"),
        None => String::new(),
    };
    let cause = mmio_cause_text(access.cause);
    format!(
        "an access to the MMIO of bus {} device {} region 0x{:x} (slot {}) at bus address \
         0x{:x}, real address 0x{:x} and EA 0x{:016x} by hardware thread {}{at}, {cause}",
        region.bus,
        region.device,
        region.address,
        region.slot,
        access.bus_address,
        access.real,
        access.ea,
        access.thread
    )
}

fn device_owned_text(access: &DeviceOwnedAccess) -> String {
    let owners = access
        .owners
        .iter()
        .map(|owner| {
            let region = &owner.region;
            format!(
                "bus {} device {} owns through its register file at bus address 0x{:x} in region \
                 0x{:x} (slot {})",
                region.bus, region.device, owner.bus_address, region.address, region.slot
            )
        })
        .collect::<Vec<_>>()
        .join(", and ");
    let at = match access.pc {
        Some(pc) => format!(" at pc 0x{pc:016x}"),
        None => String::new(),
    };
    let real = access.real;
    let reach = match access.cause {
        DeviceOwnedCause::Storage { ea } => {
            format!("an access to real address 0x{real:x} and EA 0x{ea:016x}")
        }
        DeviceOwnedCause::Table => format!("a page table search at real address 0x{real:x}"),
    };
    format!(
        "{reach} by hardware thread {}{at}, a byte that {owners}, so CellGov does not know its \
         value",
        access.thread
    )
}

fn gpu_text(access: &GpuAccess) -> String {
    let window = match access.window {
        GpuWindow::Registers => "registers",
        GpuWindow::LocalMemory => "local memory",
    };
    let at = match access.pc {
        Some(pc) => format!(" at pc 0x{pc:016x}"),
        None => String::new(),
    };
    format!(
        "an access to offset 0x{:x} of the GPU's {window}, real address 0x{:x} and EA 0x{:016x}, \
         by hardware thread {}{at}, {}",
        access.offset,
        access.real,
        access.ea,
        access.thread,
        mmio_cause_text(access.cause)
    )
}

fn mmio_cause_text(cause: DeviceMmioCause) -> &'static str {
    match cause {
        DeviceMmioCause::Unmodelled => "which CellGov does not model",
        DeviceMmioCause::Refused => "which the model of a register word refuses",
    }
}

fn spe_area_text(access: &SpeAreaAccess) -> String {
    let (part, base) = match access.offset {
        offset if offset >= LOGICAL_SPE_PRIV2_OFFSET => ("priv2 area", LOGICAL_SPE_PRIV2_OFFSET),
        offset if offset >= LOGICAL_SPE_PROBLEM_OFFSET => {
            ("problem state area", LOGICAL_SPE_PROBLEM_OFFSET)
        }
        _ => ("local store", 0),
    };
    let at = match access.pc {
        Some(pc) => format!(" at pc 0x{pc:016x}"),
        None => String::new(),
    };
    let ea = match access.ea {
        Some(ea) => format!(" and EA 0x{ea:016x}"),
        None => String::new(),
    };
    let why = match access.cause {
        SpeAreaCause::Unmodelled => "no register there is modelled".to_owned(),
        SpeAreaCause::Refused(refusal) => refusal.to_string(),
    };
    format!(
        "an access to offset 0x{:x} of the {part} of physical SPU {}, real address 0x{:x}{ea}, \
         by hardware thread {}{at}: {why}",
        access.offset - base,
        access.spu,
        access.real,
        access.thread
    )
}

/// The source of each storage region that `boot` could read, by its identity.
fn sources_text(boot: &KernelRun) -> String {
    if boot.sector_identities.is_empty() {
        return "no storage region has a sector source".to_string();
    }
    boot.sector_identities
        .iter()
        .map(|(device, region, identity)| {
            let identity = Sha256(*identity).to_hex();
            format!("region {region} of storage device {device} has the sector source {identity}")
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Where `boot` entered its first process, and its work up to there and up to its stop.
fn progress_text(boot: &KernelRun) -> String {
    let work = |work: &KernelWork| {
        format!(
            "{} instructions and {} guest ticks",
            work.instructions,
            work.ticks.raw()
        )
    };
    let first = match &boot.progress.first_process {
        Some(first) => {
            let from = match first.from {
                Some(pc) => format!(" from pc 0x{pc:016x}"),
                None => String::new(),
            };
            format!(
                "hardware thread {} entered the first process at 0x{:x}{from} in step {}, after {}",
                first.thread,
                first.entry,
                first.step,
                work(&first.work)
            )
        }
        None => "the kernel entered no process".to_string(),
    };
    format!(
        "{first}; the boot ran {} in {} steps",
        work(&boot.progress.at_stop),
        boot.steps
    )
}

/// Writes the report line `text` to `out`, the command's stdout, and copies it
/// to the boot log.
///
/// # Errors
///
/// Returns [`RepositoryCensusError::Stdout`] if `out` does not take the line, for example because
/// its reader closed the pipe.
fn write_line(mut out: impl std::io::Write, text: &str) -> Result<(), RepositoryCensusError> {
    let line = format!("repository-census: {text}");
    crate::boot_log::copy(crate::boot_log::Level::Info, &line);
    writeln!(out, "{line}").map_err(|source| RepositoryCensusError::Stdout { source })
}

/// Where `boot` stopped, with the storage region of a refused storage read or write.
fn end_text(boot: &KernelRun) -> String {
    let stop = stop_text(&boot.stop);
    match &boot.missing_sectors {
        Some(missing) => format!("{stop}: {missing}"),
        None => stop,
    }
}

fn stop_text(stop: &KernelRunStop) -> String {
    match stop {
        KernelRunStop::Refused(HypercallRefusal::RepositoryNode { key, pc, .. }) => {
            format!("a refused repository read of {key} at pc 0x{pc:016x}")
        }
        KernelRunStop::Refused(refusal) => format!("a refused hypercall: {refusal}"),
        KernelRunStop::HostWriteUnsettled(stop) => format!("a refused host write: {stop}"),
        KernelRunStop::SpuMfc(stop) => format!("a refused MFC command: {stop}"),
        KernelRunStop::GpuCommand(stop) => format!("a refused GPU FIFO: {stop}"),
        KernelRunStop::Fault {
            thread,
            fault,
            pc: Some(pc),
        } => {
            format!("a fault {fault:?} of hardware thread {thread} at pc 0x{pc:016x}")
        }
        KernelRunStop::Fault {
            thread,
            fault,
            pc: None,
        } => format!("a fault {fault:?} of hardware thread {thread}"),
        KernelRunStop::UnitFault { unit, fault, pc } => {
            let at = match pc {
                Some(pc) => format!(" at pc 0x{pc:016x}"),
                None => String::new(),
            };
            format!(
                "a fault {fault:?} of unit {}{at}, which is no hardware thread",
                unit.raw()
            )
        }
        KernelRunStop::DeviceMmio(access) => device_mmio_text(access),
        KernelRunStop::DeviceOwned(access) => device_owned_text(access),
        KernelRunStop::Gpu(access) => gpu_text(access),
        KernelRunStop::SpeArea(access) => spe_area_text(access),
        KernelRunStop::Unsourced {
            thread,
            pc,
            ea,
            real,
            origin,
        } => {
            let at = match pc {
                Some(pc) => format!(" at pc 0x{pc:016x}"),
                None => String::new(),
            };
            format!(
                "an access to real address 0x{real:x} and EA 0x{ea:016x} by hardware thread \
                 {thread}{at}, a byte whose value no source gives: {origin}"
            )
        }
        KernelRunStop::NoWake { paused } => {
            let threads = paused
                .iter()
                .map(|p| {
                    let wake = if p.decrementer_wakes {
                        "its decrementer wakes it"
                    } else {
                        "no decrementer wake"
                    };
                    format!("thread {} ({wake})", p.thread)
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "a pause of every hardware thread that no wake CellGov delivers ends: {threads}"
            )
        }
        KernelRunStop::StepCap => "the step cap".to_string(),
        KernelRunStop::Step(error) => format!("a step refusal: {error}"),
        KernelRunStop::Commit(error) => format!("a commit refusal: {error}"),
    }
}

fn render_position(thread: u8, kernel: Option<&KernelPosition>) -> String {
    let Some(kernel) = kernel else {
        return format!("the run gives no state for hardware thread {thread}");
    };
    let status = match kernel.status {
        Some(status) => format!("{status:?}"),
        None => "none".to_string(),
    };
    let call = match kernel.last_hypercall {
        Some(call) => format!(
            "its last hypercall was {}{} at pc 0x{:016x} in step {} with r3 to r10 {}",
            call.number,
            lv1_call::lookup(call.number).map_or(String::new(), |row| format!(" {}", row.name)),
            call.pc,
            call.step,
            call.args.map(|arg| format!("0x{arg:x}")).join(" ")
        ),
        None => "it made no hypercall".to_string(),
    };
    format!(
        "hardware thread {thread} is at pc 0x{:016x} with MSR 0x{:016x} and status {status}; \
         {call}; {}; {}",
        kernel.pc,
        kernel.msr,
        problem_state_text(kernel),
        recent_text(&kernel.recent_pcs)
    )
}

/// The last system call of the thread at `kernel`, and where it was last in problem state.
fn problem_state_text(kernel: &KernelPosition) -> String {
    let call = match kernel.last_system_call {
        Some(call) => format!(
            "its last system call was {}{} at pc 0x{:016x} in step {}",
            call.number,
            lv2_syscall::lookup(call.number)
                .and_then(|row| row.name)
                .map_or(String::new(), |name| format!(" {name}")),
            call.pc,
            call.step
        ),
        None => "it made no system call".to_string(),
    };
    match kernel.last_problem_pc {
        Some(pc) => format!("{call}; it was last in problem state at pc 0x{pc:016x}"),
        None => format!("{call}; it was never in problem state"),
    }
}

/// If the cap stops the boot before the thread takes a step, it has no recent PCs.
fn recent_text(recent: &[u64]) -> String {
    let pcs = recent
        .iter()
        .map(|pc| format!("0x{pc:016x}"))
        .collect::<Vec<_>>()
        .join(" ");
    match recent.len() {
        0 => "it took no step".to_string(),
        1 => format!("its last step ended at pc {pcs}"),
        n => format!("its last {n} steps ended at pc {pcs}"),
    }
}

/// The report line of a run with the empty `/dev_flash2` volume.
const EMPTY_DEV_FLASH2_TEXT: &str =
    "the volume of region 3 is empty, and CellGov declares it: no source gives the console's";

/// Boots `elf`, replaces the PUP's rows in the table, and writes these lines to `out`:
/// - the sector sources of the run;
/// - the identity of its program segment service, or why it has none;
/// - each program segment request in [`KernelRun::refused_segments`];
/// - where the run entered its first process, and how far it ran;
/// - the last program and the last PRX module that the run opened;
/// - each storage request of the run, if `args` asks for them;
/// - that the `/dev_flash2` volume is empty and declared, if the run has it.
fn emit(
    sink: &StderrSink,
    args: &RepositoryCensusArgs,
    elf: &[u8],
    mut out: impl std::io::Write,
) -> Result<KernelRun, RepositoryCensusError> {
    let pups = crate::lv2_tables::committed_pup_rows()?;
    archive::select_pup(&pups, &args.pup_sha256, &args.fw)?;
    if let Some(tree) = &args.dev_flash {
        check_dev_flash_pup(tree, &args.pup_sha256)?;
    }
    check_committed_kernel(&args.pup_sha256, elf)?;
    let mut services = volumes(args)?;
    let no_segments = match SelfSegmentService::new(&ProcessKeyVault) {
        Ok(service) => {
            services.segments = Some(Arc::new(service));
            None
        }
        Err(unavailable) => Some(unavailable),
    };
    // A refusal above starts no boot, so it must not remove an old run.
    sink.guest.start_log();
    let boot = run_kernel_narrated(elf, &args.fw, args.max_steps, &services, sink)?;
    let guest_output = sink.guest.finish();
    // A run that gives no rows also names its inputs.
    write_report(&mut out, args, &boot, no_segments.as_ref())?;
    check_segments(&boot, no_segments.as_ref())?;
    let fresh = census_rows(&args.pup_sha256, args.max_steps, &boot)?;
    let path = args.output_dir.join(REPOSITORY_READ.file());
    let mut rows = load_existing(&path)?;
    lv1_archive::replace_repository_reads(&mut rows, &args.pup_sha256, fresh);
    let text = lv1_archive::repository_read_tsv(&rows)
        .map_err(|source| RepositoryCensusError::Render { source })?;
    write(&path, &text)?;
    guest_output?;
    Ok(boot)
}

/// The volumes of the flash device and of the disk that `args` selects.
///
/// # Errors
///
/// - Returns [`RepositoryCensusError::DevFlash`] if the `--dev-flash` tree gives no volume.
/// - Returns [`RepositoryCensusError::DevFlash3`] if the tree beside it gives no volume.
/// - Returns [`RepositoryCensusError::DevHdd0`] if the `--dev-hdd0` tree gives no volume.
fn volumes(args: &RepositoryCensusArgs) -> Result<KernelServices, RepositoryCensusError> {
    let mut services = KernelServices::default();
    if let Some(tree) = &args.dev_flash {
        services.dev_flash = Some(Arc::new(FlashVolume::of_tree(tree)?));
        if args.dev_flash3 {
            // One install writes both trees, so the PUP of the first is also that of the second.
            let volume = FlashVolume::of_dev_flash3_tree(&dev_flash3_beside(tree))
                .map_err(RepositoryCensusError::DevFlash3)?;
            services.dev_flash3 = Some(Arc::new(volume));
        }
    }
    if args.empty_dev_flash2 {
        services.dev_flash2 = Some(Arc::new(FlashVolume::empty_dev_flash2()));
    }
    if let Some(tree) = &args.dev_hdd0 {
        services.dev_hdd0 = Some(Arc::new(DiskVolume::of_tree(tree)?));
        services.dev_hdd1 = Some(Arc::new(CacheVolume::empty()));
    }
    Ok(services)
}

/// The `dev_flash3` tree beside the `dev_flash` tree `tree`.
fn dev_flash3_beside(tree: &Path) -> PathBuf {
    match tree.file_name() {
        Some(_) => tree.with_file_name(DEV_FLASH3_MOUNT),
        // A path such as `.` ends with no name to replace.
        None => tree.join("..").join(DEV_FLASH3_MOUNT),
    }
}

/// Writes the lines of [`emit`] for `boot` to `out`. `no_segments` says why the boot has no
/// program segment service.
///
/// # Errors
///
/// Returns the error of [`write_line`].
fn write_report(
    mut out: impl std::io::Write,
    args: &RepositoryCensusArgs,
    boot: &KernelRun,
    no_segments: Option<&SegmentServiceUnavailable>,
) -> Result<(), RepositoryCensusError> {
    write_inputs(&mut out, boot, no_segments)?;
    write_guest_work(&mut out, args, boot)?;
    if args.empty_dev_flash2 {
        write_line(&mut out, EMPTY_DEV_FLASH2_TEXT)?;
    }
    Ok(())
}

/// Writes the lines of [`emit`] about the programs and the storage requests of `boot` to `out`.
///
/// # Errors
///
/// Returns the error of [`write_line`].
fn write_guest_work(
    mut out: impl std::io::Write,
    args: &RepositoryCensusArgs,
    boot: &KernelRun,
) -> Result<(), RepositoryCensusError> {
    for (kind, last) in [
        ("program", &boot.last_opened_program),
        ("module", &boot.last_opened_module),
    ] {
        write_line(&mut out, &opened_text(args, kind, last.as_ref()))?;
    }
    if args.list_storage_requests {
        for request in &boot.storage_requests {
            write_line(&mut out, &storage_request_text(request))?;
        }
    }
    Ok(())
}

fn storage_request_text(request: &KernelStorageRequest) -> String {
    let access = if request.write { "write" } else { "read" };
    // The id of the notification device is -1.
    let device = request.device.cast_signed();
    format!(
        "a storage {access} in step {}: device {device}, region {}, first sector 0x{:x}, {} sectors",
        request.step, request.region, request.sector, request.count
    )
}

/// The last `kind` that a boot opened, by its path in the guest. `last` is the request for one of
/// its segments, which the segment service accepted. The service can still refuse the bytes of the
/// segment.
///
/// The kernel gives the hypervisor the header of the file and no path. So the text names each
/// file with that header in the trees that `args` serves, and each tree whose search failed.
fn opened_text(args: &RepositoryCensusArgs, kind: &str, last: Option<&SegmentRequest>) -> String {
    let Some(request) = last else {
        return format!("the boot opened no {kind}");
    };
    let flash = args.dev_flash.as_deref();
    let flash3 = flash.filter(|_| args.dev_flash3).map(dev_flash3_beside);
    let trees = [
        ("dev_flash", flash),
        (DEV_FLASH3_MOUNT, flash3.as_deref()),
        ("dev_hdd0", args.dev_hdd0.as_deref()),
    ];
    let mut paths = Vec::new();
    let mut failures = String::new();
    for (mount, tree) in trees {
        let Some(tree) = tree else { continue };
        match program_paths(tree, request.header()) {
            Ok(found) => paths.extend(found.iter().map(|path| format!("/{mount}/{path}"))),
            Err(error) => failures += &format!("; the search of /{mount} failed: {error}"),
        }
    }
    if !paths.is_empty() {
        return format!("the last {kind} opened is {}{failures}", paths.join(" or "));
    }
    if failures.is_empty() {
        // The guest can also open a file that it wrote to a volume in this run.
        failures += ": no file of the trees that the run serves has its header";
    }
    format!("the run does not know the path of the last {kind} opened{failures}")
}

/// Writes the lines of [`emit`] for `boot` to `out`, without the line about the `/dev_flash2`
/// volume. `no_segments` says why the boot has no program segment service.
///
/// # Errors
///
/// Returns the error of [`write_line`].
fn write_inputs(
    mut out: impl std::io::Write,
    boot: &KernelRun,
    no_segments: Option<&SegmentServiceUnavailable>,
) -> Result<(), RepositoryCensusError> {
    write_line(&mut out, &sources_text(boot))?;
    if let Some(identity) = boot.segment_service {
        let identity = Sha256(identity).to_hex();
        write_line(
            &mut out,
            &format!("the program segment service is {identity}"),
        )?;
    }
    if let Some(unavailable) = no_segments {
        write_line(&mut out, &unavailable.to_string())?;
    }
    for refused in &boot.refused_segments {
        write_line(&mut out, &refused.to_string())?;
    }
    write_line(&mut out, &progress_text(boot))
}

/// Checks that the reads of `boot` do not depend on the keys or the memory of this host.
///
/// The kernel takes another path after a failed authentication. A boot with no service stops at its
/// first program segment request, and a boot on a host with too little memory stops at a large
/// segment. The rows of such a boot must not replace rows in the table.
///
/// # Errors
///
/// - Returns [`RepositoryCensusError::SegmentKey`] if the service had no key for a program.
/// - Returns [`RepositoryCensusError::SegmentHostMemory`] if the host had no memory for a segment.
/// - Returns [`RepositoryCensusError::NoSegmentService`] if the boot stopped at a program segment
///   request and `no_segments` says why it has no service.
fn check_segments(
    boot: &KernelRun,
    no_segments: Option<&SegmentServiceUnavailable>,
) -> Result<(), RepositoryCensusError> {
    let (steps, reads) = (boot.steps, boot.repository_reads.len());
    for &refused in &boot.refused_segments {
        match refused.reason {
            SegmentRefusal::NoKey => {
                return Err(RepositoryCensusError::SegmentKey {
                    steps,
                    reads,
                    refused,
                })
            }
            SegmentRefusal::NoHostMemory => {
                return Err(RepositoryCensusError::SegmentHostMemory {
                    steps,
                    reads,
                    refused,
                })
            }
            // Each other reason is the same on each host.
            SegmentRefusal::Damaged { .. } | SegmentRefusal::Unsupported { .. } => {}
        }
    }
    match (&boot.stop, no_segments) {
        (
            KernelRunStop::Refused(HypercallRefusal::UnmodelledInput {
                number: lv1_call::AUTHENTICATE_PROGRAM_SEGMENT,
                what,
                ..
            }),
            Some(unavailable),
        ) => Err(RepositoryCensusError::NoSegmentService {
            steps,
            reads,
            what,
            unavailable: unavailable.clone(),
        }),
        _ => Ok(()),
    }
}

/// Checks that the installed `dev_flash` tree `tree` comes from the PUP
/// `pup_sha256`, which the census rows name.
///
/// # Errors
///
/// - Returns [`RepositoryCensusError::DevFlashManifest`] if the tree has no manifest that CellGov
///   can read.
/// - Returns [`RepositoryCensusError::DevFlashFirmware`] if the manifest names another PUP.
fn check_dev_flash_pup(tree: &Path, pup_sha256: &str) -> Result<(), RepositoryCensusError> {
    let firmware = load_manifest(tree)?.firmware;
    let found = firmware.pup_sha256.to_hex();
    if found != pup_sha256 {
        return Err(RepositoryCensusError::DevFlashFirmware {
            version: firmware.version,
            found,
            expected: pup_sha256.to_string(),
        });
    }
    Ok(())
}

/// Converts one kernel boot's repository reads into rows for `pup_sha256`.
///
/// A capped boot stops where the cap falls, and a boot whose sector source fails stops where the
/// host did not give a file. The rows of such a boot must not replace rows in the table.
///
/// # Errors
///
/// - Returns [`RepositoryCensusError::StepCap`] if the boot reached its step cap.
/// - Returns [`RepositoryCensusError::SectorSource`] if the boot stopped because a sector source
///   gave no bytes. A boot with no source for the region is a census end.
/// - Returns [`RepositoryCensusError::MixedRead`] if
///   [`lv1_archive::repository_read_rows_of`] refuses the reads.
fn census_rows(
    pup_sha256: &str,
    max_steps: usize,
    boot: &KernelRun,
) -> Result<Vec<RepositoryReadRow>, RepositoryCensusError> {
    if matches!(boot.stop, KernelRunStop::StepCap) {
        return Err(RepositoryCensusError::StepCap {
            max_steps,
            steps: boot.steps,
            reads: boot.repository_reads.len(),
            threads: Box::new([boot.thread0.clone(), boot.thread1.clone()]),
        });
    }
    match &boot.missing_sectors {
        Some(missing @ MissingSectors::Source { .. }) => {
            return Err(RepositoryCensusError::SectorSource {
                steps: boot.steps,
                reads: boot.repository_reads.len(),
                missing: Box::new(missing.clone()),
            });
        }
        // Each other reason is the same on each host, so the boot is a census end.
        Some(
            MissingSectors::NoSource { .. }
            | MissingSectors::FlagClear { .. }
            | MissingSectors::FlagSet { .. },
        )
        | None => {}
    }
    lv1_archive::repository_read_rows_of(pup_sha256, &boot.repository_reads)
        .map_err(RepositoryCensusError::from)
}

/// The rows of the table at `path`, or none when no table is there.
fn load_existing(path: &Path) -> Result<Vec<RepositoryReadRow>, RepositoryCensusError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(RepositoryCensusError::Read {
                path: path.to_path_buf(),
                source,
            })
        }
    };
    cellgov_archive::parse(&REPOSITORY_READ, &text)
        .and_then(|table| lv1_archive::repository_read_rows(&table))
        .map_err(|source| RepositoryCensusError::Parse { source })
}

fn write(path: &Path, text: &str) -> Result<(), RepositoryCensusError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|source| RepositoryCensusError::CreateOutput {
        path: parent.to_path_buf(),
        source,
    })?;
    std::fs::write(path, text).map_err(|source| RepositoryCensusError::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
#[path = "tests/repository_census_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/repository_census_position_tests.rs"]
mod position_tests;

#[cfg(test)]
#[path = "tests/repository_census_segment_tests.rs"]
mod segment_tests;

#[cfg(test)]
#[path = "tests/repository_census_stop_tests.rs"]
mod stop_tests;

#[cfg(test)]
#[path = "tests/repository_census_device_stop_tests.rs"]
mod device_stop_tests;

#[cfg(test)]
#[path = "tests/repository_census_owned_stop_tests.rs"]
mod owned_stop_tests;

#[cfg(test)]
#[path = "tests/repository_census_owned_overlap_tests.rs"]
mod owned_overlap_tests;

#[cfg(test)]
#[path = "tests/repository_census_gpu_stop_tests.rs"]
mod gpu_stop_tests;

#[cfg(test)]
#[path = "tests/repository_census_spe_stop_tests.rs"]
mod spe_stop_tests;
