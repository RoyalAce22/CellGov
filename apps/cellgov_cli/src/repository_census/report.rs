//! The records that say how a census boot ran and where it stopped.
//!
//! Each record says one thing. The stop is one short record, and each detail
//! behind it is a record at [`Level::Debug`].

use cellgov_boot::kernel::{
    DeviceMmioCause, DeviceOwnedCause, GpuWindow, KernelPosition, KernelRun, KernelRunStop,
    KernelStorageRequest, KernelWork, SpeAreaAccess, SpeAreaCause,
};
use cellgov_install::manifest::Sha256;
use cellgov_lv1::{HypercallRefusal, MissingSectors};
use cellgov_ps3_abi::lv1::call as lv1_call;
use cellgov_ps3_abi::lv1::disk_region::{DEV_HDD0_REGION, DEV_HDD1_REGION};
use cellgov_ps3_abi::lv1::flash_region::{DEV_FLASH2_REGION, DEV_FLASH3_REGION};
use cellgov_ps3_abi::lv1::spe::{LOGICAL_SPE_PRIV2_OFFSET, LOGICAL_SPE_PROBLEM_OFFSET};
use cellgov_ps3_abi::lv1::storage_device_read::{
    DEV_FLASH_REGION, DISK_DEVICE_ID, FLASH_DEVICE_ID,
};
use cellgov_ps3_abi::lv2::syscall as lv2_syscall;

use crate::boot_log::Level;

/// One line of the report, which is also one record of the boot log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record {
    pub(super) level: Level,
    /// The part of the machine or of CellGov that the text is about, and the
    /// text.
    pub(super) line: String,
}

impl Record {
    pub(super) fn new(level: Level, source: &str, text: impl std::fmt::Display) -> Self {
        Self {
            level,
            line: format!("{source}: {text}"),
        }
    }

    /// The warning that the boot goes on without `thing`.
    pub(super) fn not_modelled(source: &str, thing: &str) -> Self {
        Self::new(Level::Warn, source, format_args!("Not modelled: {thing}"))
    }
}

/// Why a boot stopped.
struct Stop {
    level: Level,
    source: &'static str,
    /// The reason, in one short text.
    problem: String,
    /// Where the boot met the reason.
    places: Vec<String>,
}

impl Stop {
    fn bare(source: &'static str, problem: String) -> Self {
        Self {
            level: Level::Error,
            source,
            problem,
            places: Vec::new(),
        }
    }

    fn error(source: &'static str, problem: String, place: String) -> Self {
        Self {
            places: vec![place],
            ..Self::bare(source, problem)
        }
    }
}

/// The record of the stop of `boot`, and one record for each place of it.
/// Missing sectors that are not the stop have a warning of their own.
/// `max_steps` is the step cap of the boot.
pub(super) fn stop_records(boot: &KernelRun, max_steps: usize) -> Vec<Record> {
    let mut stop = stop_of(&boot.stop, max_steps);
    let mut also = None;
    if let Some(missing) = boot.missing_sectors.as_ref().map(missing_text) {
        if matches!(boot.stop, KernelRunStop::Refused(_)) {
            stop.problem = missing;
            stop.source = "storage";
        } else {
            // The commit of a step that faults can also complete a storage
            // request. The fault is then the stop.
            also = Some(Record::new(Level::Warn, "storage", missing));
        }
    }
    let text = format!("Stopped: {}", stop.problem);
    let mut records = vec![Record::new(stop.level, stop.source, text)];
    let places = stop.places.iter();
    records.extend(places.map(|place| Record::new(Level::Debug, stop.source, place)));
    records.extend(also);
    records
}

/// The option that gives `region` of the storage device `device` an image.
fn image_option(device: u64, region: u64) -> Option<&'static str> {
    match (device, region) {
        (FLASH_DEVICE_ID, DEV_FLASH_REGION) => Some("--dev-flash"),
        (FLASH_DEVICE_ID, DEV_FLASH2_REGION) => Some("--empty-dev-flash2"),
        (FLASH_DEVICE_ID, DEV_FLASH3_REGION) => Some("--dev-flash3"),
        (DISK_DEVICE_ID, DEV_HDD0_REGION | DEV_HDD1_REGION) => Some("--dev-hdd0"),
        _ => None,
    }
}

fn missing_text(missing: &MissingSectors) -> String {
    match *missing {
        MissingSectors::NoSource { device, region } => match image_option(device, region) {
            Some(option) => format!("{missing} ({option})"),
            // No option of the command gives this region.
            None => format!("not modelled: region {region} of storage device {device}"),
        },
        _ => missing.to_string(),
    }
}

/// ` at pc 0x...`, or nothing for an access with no known PC.
fn at_pc(pc: Option<u64>) -> String {
    pc.map_or(String::new(), |pc| format!(" at pc 0x{pc:016x}"))
}

/// `problem` as a case that CellGov does not model, unless `cause` says that the
/// model of a register refused the access.
fn access_problem(cause: DeviceMmioCause, thing: &str) -> String {
    match cause {
        DeviceMmioCause::Unmodelled => format!("not modelled: {thing}"),
        DeviceMmioCause::Refused => format!("not modelled: this form of access to {thing}"),
    }
}

/// The problem of a hypercall or a processor access that reaches the byte at
/// `real`, which a device owns.
fn owned_byte_problem(real: u64) -> String {
    format!("not modelled: the value of a byte that a device owns, at real address 0x{real:x}")
}

fn stop_of(stop: &KernelRunStop, max_steps: usize) -> Stop {
    match stop {
        KernelRunStop::Refused(refusal @ HypercallRefusal::DeviceOwnedByte { addr, .. }) => {
            Stop::error("lv1", owned_byte_problem(*addr), refusal.to_string())
        }
        KernelRunStop::Refused(refusal) => {
            let level = match refusal {
                HypercallRefusal::PartitionShutdown { .. } => Level::Info,
                _ => Level::Error,
            };
            Stop {
                level,
                ..Stop::error("lv1", refusal.problem(), refusal.place())
            }
        }
        KernelRunStop::HostWriteUnsettled(stop) => {
            Stop::bare("boot", format!("a refused host write: {stop}"))
        }
        KernelRunStop::SpuMfc(stop) => Stop::bare("spu", format!("a refused MFC command: {stop}")),
        KernelRunStop::GpuCommand(stop) => Stop::bare("gpu", format!("a refused GPU FIFO: {stop}")),
        KernelRunStop::Fault { thread, fault, pc } => Stop::error(
            "ppu",
            format!("a fault of hardware thread {thread}{}", at_pc(*pc)),
            format!("{fault:?}"),
        ),
        KernelRunStop::UnitFault { unit, fault, pc } => Stop::error(
            "boot",
            format!(
                "a fault of unit {}{}, which is no hardware thread",
                unit.raw(),
                at_pc(*pc)
            ),
            format!("{fault:?}"),
        ),
        KernelRunStop::DeviceMmio(access) => {
            let region = &access.region;
            Stop::error(
                "mmio",
                access_problem(
                    access.cause,
                    &format!(
                        "bus address 0x{:x} of bus {} device {}",
                        access.bus_address, region.bus, region.device
                    ),
                ),
                format!(
                    "hardware thread {}{}, region 0x{:x} (slot {}), real address 0x{:x}, EA \
                     0x{:016x}",
                    access.thread,
                    at_pc(access.pc),
                    region.address,
                    region.slot,
                    access.real,
                    access.ea
                ),
            )
        }
        KernelRunStop::DeviceOwned(access) => {
            let reach = match access.cause {
                DeviceOwnedCause::Storage { ea } => format!("an access at EA 0x{ea:016x}"),
                DeviceOwnedCause::Table => "a page table search".to_string(),
            };
            let mut stop = Stop::error(
                "memory",
                owned_byte_problem(access.real),
                format!(
                    "{reach} by hardware thread {}{}",
                    access.thread,
                    at_pc(access.pc)
                ),
            );
            stop.places.extend(access.owners.iter().map(|owner| {
                let region = &owner.region;
                format!(
                    "the owner is bus {} device {}, bus address 0x{:x} in region 0x{:x} (slot {})",
                    region.bus, region.device, owner.bus_address, region.address, region.slot
                )
            }));
            stop
        }
        KernelRunStop::Gpu(access) => {
            let window = match access.window {
                GpuWindow::Registers => "registers",
                GpuWindow::LocalMemory => "local memory",
            };
            Stop::error(
                "gpu",
                access_problem(
                    access.cause,
                    &format!("offset 0x{:x} of the GPU's {window}", access.offset),
                ),
                format!(
                    "hardware thread {}{}, real address 0x{:x}, EA 0x{:016x}",
                    access.thread,
                    at_pc(access.pc),
                    access.real,
                    access.ea
                ),
            )
        }
        KernelRunStop::SpeArea(access) => spe_area_stop(access),
        KernelRunStop::Unsourced {
            thread,
            pc,
            ea,
            real,
            origin,
        } => Stop::error(
            "memory",
            format!("not modelled: the value of the byte at real address 0x{real:x}"),
            format!(
                "hardware thread {thread}{}, EA 0x{ea:016x}: {origin}",
                at_pc(*pc)
            ),
        ),
        KernelRunStop::NoWake { paused } => Stop {
            level: Level::Error,
            source: "boot",
            problem: "each hardware thread is paused, and CellGov delivers no wake".to_string(),
            places: paused
                .iter()
                .map(|p| {
                    let wake = if p.decrementer_wakes {
                        "its decrementer wakes it"
                    } else {
                        "no decrementer wake"
                    };
                    format!("hardware thread {}: {wake}", p.thread)
                })
                .collect(),
        },
        KernelRunStop::StepCap => Stop {
            level: Level::Info,
            source: "boot",
            problem: format!("the step cap of {max_steps}"),
            places: Vec::new(),
        },
        KernelRunStop::Step(error) => Stop::bare("boot", format!("a step refusal: {error}")),
        KernelRunStop::Commit(error) => Stop::bare("boot", format!("a commit refusal: {error}")),
    }
}

fn spe_area_stop(access: &SpeAreaAccess) -> Stop {
    let (part, base) = match access.offset {
        offset if offset >= LOGICAL_SPE_PRIV2_OFFSET => ("priv2 area", LOGICAL_SPE_PRIV2_OFFSET),
        offset if offset >= LOGICAL_SPE_PROBLEM_OFFSET => {
            ("problem state area", LOGICAL_SPE_PROBLEM_OFFSET)
        }
        _ => ("local store", 0),
    };
    let offset = access.offset - base;
    let place = format!(
        "offset 0x{offset:x} of the {part} of physical SPU {}",
        access.spu
    );
    let problem = match access.cause {
        SpeAreaCause::Unmodelled => format!("not modelled: {place}"),
        SpeAreaCause::Refused(refusal) => format!("{refusal}, at {place}"),
    };
    let ea = access
        .ea
        .map_or(String::new(), |ea| format!(", EA 0x{ea:016x}"));
    Stop::error(
        "spu",
        problem,
        format!(
            "hardware thread {}{}, real address 0x{:x}{ea}",
            access.thread,
            at_pc(access.pc),
            access.real
        ),
    )
}

/// One record for each part of the state of the hardware thread `thread` at
/// the stop.
pub(super) fn thread_records(thread: u8, kernel: Option<&KernelPosition>) -> Vec<Record> {
    let source = format!("thread {thread}");
    let record = |text: String| Record::new(Level::Debug, &source, text);
    let Some(kernel) = kernel else {
        return vec![record("no state".to_string())];
    };
    let status = match kernel.status {
        Some(status) => format!("{status:?}"),
        None => "none".to_string(),
    };
    let named = |number: u64, name: Option<&str>| match name {
        Some(name) => format!("{number} {name}"),
        None => number.to_string(),
    };
    let hypercall = match &kernel.last_hypercall {
        Some(call) => format!(
            "last hypercall {}, pc 0x{:016x}, step {}, r3 to r10 {}",
            named(
                call.number,
                lv1_call::lookup(call.number).map(|row| row.name)
            ),
            call.pc,
            call.step,
            call.args.map(|arg| format!("0x{arg:x}")).join(" ")
        ),
        None => "no hypercall".to_string(),
    };
    let system_call = match &kernel.last_system_call {
        Some(call) => format!(
            "last system call {}, pc 0x{:016x}, step {}",
            named(
                call.number,
                lv2_syscall::lookup(call.number).and_then(|row| row.name)
            ),
            call.pc,
            call.step
        ),
        None => "no system call".to_string(),
    };
    let problem_state = match kernel.last_problem_pc {
        Some(pc) => format!("last in problem state at pc 0x{pc:016x}"),
        None => "never in problem state".to_string(),
    };
    let mut records = vec![
        record(format!(
            "pc 0x{:016x}, MSR 0x{:016x}, status {status}",
            kernel.pc, kernel.msr
        )),
        record(hypercall),
        record(system_call),
        record(problem_state),
    ];
    // A cap can stop the boot before the thread takes a step.
    if kernel.recent_pcs.is_empty() {
        records.push(record("no step".to_string()));
    } else {
        // Each PC is a line of the one record.
        let pcs = kernel.recent_pcs.iter();
        let pcs: String = pcs.map(|pc| format!("\n  0x{pc:016x}")).collect();
        records.push(record(format!("the pc after each of its last steps{pcs}")));
    }
    records
}

/// One record for each storage region that `boot` could read, with the
/// identity of its source.
pub(super) fn source_records(boot: &KernelRun) -> Vec<Record> {
    let regions = boot.sector_identities.iter();
    regions
        .map(|(device, region, identity)| {
            let identity = Sha256(*identity).to_hex();
            let text = format!("region {region} of device {device}: image {identity}");
            Record::new(Level::Debug, "storage", text)
        })
        .collect()
}

/// Where `boot` entered its first process, and its work up to there and up to its stop.
pub(super) fn progress_records(boot: &KernelRun) -> Vec<Record> {
    let work = |work: &KernelWork| {
        format!(
            "{} instructions, {} guest ticks",
            work.instructions,
            work.ticks.raw()
        )
    };
    let mut records = match &boot.progress.first_process {
        Some(first) => vec![
            Record::new(
                Level::Info,
                "boot",
                format!("first process at 0x{:x}, step {}", first.entry, first.step),
            ),
            Record::new(
                Level::Debug,
                "boot",
                format!(
                    "first process: hardware thread {}{}, after {}",
                    first.thread,
                    first
                        .from
                        .map_or(String::new(), |pc| format!(" from pc 0x{pc:016x}")),
                    work(&first.work)
                ),
            ),
        ],
        None => vec![Record::new(Level::Info, "boot", "no process started")],
    };
    let text = format!("{} steps, {}", boot.steps, work(&boot.progress.at_stop));
    records.push(Record::new(Level::Debug, "boot", text));
    records
}

pub(super) fn storage_request_record(request: &KernelStorageRequest) -> Record {
    let access = if request.write { "write" } else { "read" };
    // The id of the notification device is -1.
    let device = request.device.cast_signed();
    Record::new(
        Level::Debug,
        "storage",
        format!(
            "{access} in step {}: device {device}, region {}, first sector 0x{:x}, {} sectors",
            request.step, request.region, request.sector, request.count
        ),
    )
}
