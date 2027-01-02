//! The records that say how a census boot ran and where it stopped.
//!
//! Each record says one thing. The stop is one short record, and each detail
//! behind it is a record at [`Level::Debug`].

use cellgov_boot::kernel::{
    DeviceOwnedCause, KernelPosition, KernelRun, KernelRunStop, KernelStorageRequest, KernelWork,
    SpeAreaAccess, SpeAreaCause,
};
use cellgov_boot::{refusal_place_text, refusal_text, spu_mfc_text, unsourced_text};
use cellgov_diag::{Gap, System};
use cellgov_install::manifest::Sha256;
use cellgov_log::{gap_line, stop_line, StopReason};
use cellgov_lv1::{HypercallRefusal, MissingSectors};
use cellgov_ps3_abi::lv1::disk_region::{DEV_HDD0_REGION, DEV_HDD1_REGION};
use cellgov_ps3_abi::lv1::flash_region::{DEV_FLASH2_REGION, DEV_FLASH3_REGION};
use cellgov_ps3_abi::lv1::spe::{LOGICAL_SPE_PRIV2_OFFSET, LOGICAL_SPE_PROBLEM_OFFSET};
use cellgov_ps3_abi::lv1::storage_device_read::{
    DEV_FLASH_REGION, DISK_DEVICE_ID, FLASH_DEVICE_ID,
};

use crate::boot_log::Level;

/// One line of the report, which is also one record of the boot log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record {
    pub(super) level: Level,
    /// The part of the machine or of CellGov that the text is about, and the
    /// text.
    pub(super) line: String,
    /// Whether it says why the run ended. Its copy then has the last calls of
    /// the run at each level.
    pub(super) is_end: bool,
}

impl Record {
    pub(super) fn new(level: Level, source: &str, text: impl std::fmt::Display) -> Self {
        Self {
            level,
            line: format!("{source}: {text}"),
            is_end: false,
        }
    }

    /// The warning that the boot goes on without the part of `gap`.
    pub(super) fn gap(gap: &Gap) -> Self {
        Self {
            level: Level::Warn,
            line: gap_line(gap),
            is_end: false,
        }
    }
}

/// The record of the stop of `boot`, and one record for each place of it.
/// Missing sectors that are not the stop have a warning of their own.
/// `max_steps` is the step cap of the boot.
pub(super) fn stop_records(boot: &KernelRun, max_steps: usize) -> Vec<Record> {
    let stop = &boot.stop;
    let mut reason = match stop.gap() {
        Some(gap) => StopReason::Gap(gap),
        None => event_of(stop, max_steps),
    };
    let mut places = places_of(stop);
    let mut also = Vec::new();
    if let Some(missing) = &boot.missing_sectors {
        also = add_missing_sectors(stop, missing, &mut reason, &mut places);
    }
    let level = match stop {
        KernelRunStop::StepCap
        | KernelRunStop::Refused(HypercallRefusal::PartitionShutdown { .. }) => Level::Info,
        _ => Level::Fatal,
    };
    let mut records = vec![Record {
        level,
        line: stop_line(&reason),
        is_end: true,
    }];
    let places = places.iter();
    records.extend(places.map(|place| Record::new(Level::Debug, reason.source(), place)));
    records.extend(also);
    records
}

/// Puts `missing` into the stop `stop`. The sectors that a refusal is for
/// become its `reason`, with their place in `places`. Otherwise the result has
/// records of their own.
fn add_missing_sectors(
    stop: &KernelRunStop,
    missing: &MissingSectors,
    reason: &mut StopReason,
    places: &mut Vec<String>,
) -> Vec<Record> {
    let sectors = match missing_gap(missing) {
        Some(gap) => StopReason::Gap(gap),
        None => StopReason::Event(System::Storage, missing.to_string()),
    };
    if !matches!(stop, KernelRunStop::Refused(_)) {
        // The commit of a step that faults can also complete a storage
        // request. The fault is then the stop.
        let source = sectors.source();
        return match &sectors {
            StopReason::Gap(gap) => {
                vec![Record::gap(gap), Record::new(Level::Debug, source, missing)]
            }
            StopReason::Event(_, text) => vec![Record::new(Level::Warn, source, text)],
        };
    }
    if matches!(sectors, StopReason::Gap(_)) {
        places.push(missing.to_string());
    }
    *reason = sectors;
    Vec::new()
}

/// The missing part behind `missing`, with the option that gives it. It is
/// `None` when the region's source gave no bytes.
fn missing_gap(missing: &MissingSectors) -> Option<Gap> {
    let MissingSectors::NoSource { device, region } = *missing else {
        return missing.gap();
    };
    let image = |thing| Gap::not_provided(System::Storage, thing);
    Some(match (device, region) {
        (FLASH_DEVICE_ID, DEV_FLASH_REGION) => image("/dev_flash").needs("--dev-flash"),
        (FLASH_DEVICE_ID, DEV_FLASH2_REGION) => image("/dev_flash2").needs("--empty-dev-flash2"),
        (FLASH_DEVICE_ID, DEV_FLASH3_REGION) => image("/dev_flash3").needs("--dev-flash3"),
        (DISK_DEVICE_ID, DEV_HDD0_REGION) => image("/dev_hdd0").needs("--dev-hdd0"),
        (DISK_DEVICE_ID, DEV_HDD1_REGION) => image("/dev_hdd1").needs("--dev-hdd0"),
        // No option of the command gives another region.
        _ => Gap::not_modelled(System::Storage, "a storage region"),
    })
}

/// ` at pc 0x...`, or nothing for an access with no known PC.
fn at_pc(pc: Option<u64>) -> String {
    pc.map_or(String::new(), |pc| format!(" at pc 0x{pc:016x}"))
}

/// The fault of a hardware thread or of another unit.
fn fault_text(stop: &KernelRunStop) -> Option<String> {
    match stop {
        KernelRunStop::Fault { thread, pc, .. } => {
            Some(format!("a fault of hardware thread {thread}{}", at_pc(*pc)))
        }
        KernelRunStop::UnitFault { unit, pc, .. } => Some(format!(
            "a fault of unit {}{}, which is no hardware thread",
            unit.raw(),
            at_pc(*pc)
        )),
        _ => None,
    }
}

/// The reason of a stop with no gap.
fn event_of(stop: &KernelRunStop, max_steps: usize) -> StopReason {
    let (system, text) = match stop {
        KernelRunStop::Refused(refusal) => (
            System::Lv1,
            refusal
                .case()
                .unwrap_or_else(|| refusal_place_text(refusal)),
        ),
        KernelRunStop::HostWriteUnsettled(stop) => {
            (System::Boot, format!("a refused host write: {stop}"))
        }
        KernelRunStop::Fault { .. } => (System::Ppu, fault_text(stop).unwrap_or_default()),
        KernelRunStop::UnitFault { .. } => (System::Boot, fault_text(stop).unwrap_or_default()),
        KernelRunStop::NoWake { .. } => (
            System::Boot,
            "each hardware thread is paused, and CellGov delivers no wake".to_string(),
        ),
        KernelRunStop::StepCap => (System::Boot, format!("the step cap of {max_steps}")),
        KernelRunStop::Step(error) => (System::Boot, format!("a step refusal: {error}")),
        KernelRunStop::Commit { error, .. } => (System::Boot, format!("a commit refusal: {error}")),
        KernelRunStop::SpuMfc(_)
        | KernelRunStop::GpuCommand(_)
        | KernelRunStop::DeviceMmio(_)
        | KernelRunStop::DeviceOwned(_)
        | KernelRunStop::Gpu(_)
        | KernelRunStop::SpeArea(_)
        | KernelRunStop::Unsourced { .. } => (System::Boot, format!("{stop:?}")),
    };
    StopReason::Event(system, text)
}

/// Where the boot met the reason of `stop`, with each id and address.
fn places_of(stop: &KernelRunStop) -> Vec<String> {
    match stop {
        KernelRunStop::Refused(refusal) => vec![match refusal.gap() {
            Some(gap) if refusal.case().as_deref() != Some(gap.thing) => refusal_text(refusal),
            // The reason has the whole case.
            _ => refusal_place_text(refusal),
        }],
        KernelRunStop::SpuMfc(refused) => vec![spu_mfc_text(refused)],
        KernelRunStop::GpuCommand(refused) => vec![refused.to_string()],
        KernelRunStop::Fault { fault, .. } | KernelRunStop::UnitFault { fault, .. } => {
            let what = stop.gap().and_then(|_| fault_text(stop));
            let code = match stop {
                KernelRunStop::Fault {
                    unmodelled_state: Some(state),
                    ..
                } => format!("{fault:?}: {state}"),
                _ => format!("{fault:?}"),
            };
            what.into_iter().chain([code]).collect()
        }
        KernelRunStop::DeviceMmio(access) => {
            let region = &access.region;
            vec![format!(
                "hardware thread {}{}, bus {} device {}, bus address 0x{:x} in region 0x{:x} \
                 (slot {}), real address 0x{:x}, EA 0x{:016x}",
                access.thread,
                at_pc(access.pc),
                region.bus,
                region.device,
                access.bus_address,
                region.address,
                region.slot,
                access.real,
                access.ea
            )]
        }
        KernelRunStop::DeviceOwned(access) => {
            let reach = match access.cause {
                DeviceOwnedCause::Storage { ea } => format!("an access at EA 0x{ea:016x}"),
                DeviceOwnedCause::Table => "a page table search".to_string(),
            };
            let mut places = vec![format!(
                "{reach} by hardware thread {}{}, real address 0x{:x}",
                access.thread,
                at_pc(access.pc),
                access.real
            )];
            places.extend(access.owners.iter().map(|owner| {
                let region = &owner.region;
                format!(
                    "the owner is bus {} device {}, bus address 0x{:x} in region 0x{:x} (slot {})",
                    region.bus, region.device, owner.bus_address, region.address, region.slot
                )
            }));
            places
        }
        KernelRunStop::Gpu(access) => vec![format!(
            "hardware thread {}{}, offset 0x{:x}, real address 0x{:x}, EA 0x{:016x}",
            access.thread,
            at_pc(access.pc),
            access.offset,
            access.real,
            access.ea
        )],
        KernelRunStop::SpeArea(access) => spe_area_places(access),
        KernelRunStop::Unsourced {
            thread,
            pc,
            ea,
            real,
            origin,
        } => vec![format!(
            "hardware thread {thread}{}, real address 0x{real:x}, EA 0x{ea:016x}: {}",
            at_pc(*pc),
            unsourced_text(origin)
        )],
        KernelRunStop::NoWake { paused } => {
            let wake = |wakes: bool| {
                if wakes {
                    "its decrementer wakes it"
                } else {
                    "no decrementer wake"
                }
            };
            let threads = paused.iter();
            threads
                .map(|p| {
                    let wake = wake(p.decrementer_wakes);
                    format!("hardware thread {}: {wake}", p.thread)
                })
                .collect()
        }
        KernelRunStop::Commit { unit, pc, .. } => {
            vec![format!("unit {}{}", unit.raw(), at_pc(*pc))]
        }
        KernelRunStop::HostWriteUnsettled(_) | KernelRunStop::StepCap | KernelRunStop::Step(_) => {
            Vec::new()
        }
    }
}

fn spe_area_places(access: &SpeAreaAccess) -> Vec<String> {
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
    let case = match access.cause {
        SpeAreaCause::Unmodelled => place,
        SpeAreaCause::Refused(refusal) => format!("{refusal}, at {place}"),
    };
    let ea = access
        .ea
        .map_or(String::new(), |ea| format!(", EA 0x{ea:016x}"));
    let thread = format!(
        "hardware thread {}{}, real address 0x{:x}{ea}",
        access.thread,
        at_pc(access.pc),
        access.real
    );
    vec![case, thread]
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
    let hypercall = match &kernel.last_hypercall {
        Some(call) => format!(
            "last hypercall {}, pc 0x{:016x}, step {}, r3 to r10 {}",
            cellgov_log::Hypercall(call.number),
            call.pc,
            call.step,
            call.args.map(|arg| format!("0x{arg:x}")).join(" ")
        ),
        None => "no hypercall".to_string(),
    };
    let system_call = match &kernel.last_system_call {
        Some(call) => format!(
            "last system call {}, pc 0x{:016x}, step {}",
            cellgov_log::SystemCall(call.number),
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
            // The stage record of the first process is at `Level::Info`.
            Record::new(
                Level::Debug,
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
