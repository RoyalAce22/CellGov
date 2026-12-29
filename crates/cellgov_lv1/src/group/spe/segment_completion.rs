//! The steps of a program segment request: what the SPE and lv1 do at the
//! time of each event.
//!
//! The kernel takes one event after the call and one after each block. The
//! SPE program runs on after the start and after each block but the last,
//! so it gives those events through the outbound interrupt mailbox. After
//! the last block and after a refusal, the program ends, and lv1 gives the
//! event through the transition notifier. The stop code of the end is then
//! the value of the event.
//!
//! No source tells whether the console's program also writes its mailbox
//! before it ends. CellGov declares that it does not, so each wait of the
//! kernel gets exactly one event.
//!
//! lv1 does not pass the stop interrupt of a type 1 SPE to the partition.
//!
//! Facts: `topic:lv1.spe.self_request`, `topic:lv1.spe.type_1_interrupts`.

use std::collections::BTreeMap;

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::spu::{SPU_STATUS_P, SPU_STATUS_STOP_CODE_SHIFT};
use cellgov_ps3_abi::hw::spu_privilege_1::INT_STAT_OFFSETS;
use cellgov_ps3_abi::lv1::interrupt::{IRQ_MASK_OFFSET, IRQ_STATUS_BYTES};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::spe::authenticate::{
    SPE_COMPLETION_CODE_OFFSET, SPE_COMPLETION_STATUS_OFFSET,
};
use cellgov_ps3_abi::lv1::spe::segment_request::{
    SEGMENT_COMMAND_ADDRESS, SEGMENT_COMMAND_BYTES, SEGMENT_COMMAND_IS_LAST,
    SEGMENT_COMMAND_IS_READY, SEGMENT_COMMAND_LAST, SEGMENT_COMMAND_NEXT, SEGMENT_COMMAND_READY,
    SEGMENT_COMMAND_SERVED, SEGMENT_COMMAND_SIZE, SEGMENT_COMMAND_STATUS, SEGMENT_EVENT_ACCEPTED,
    SEGMENT_EVENT_REFUSED, SEGMENT_HEADER_BYTES_MAX, SEGMENT_PARAMETER_BYTES,
    SELF_HEADER_SIZE_OFFSET, SPE_COMPLETION_STOPPED, SPE_ENDED_STATUS, SPE_END_EVENT,
};
use cellgov_ps3_abi::lv1::spe::{game_os_spe_by_id, LOGICAL_SPE_STATUS_OFFSET};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv2::spu::raw_spu::{CLASS_APPLICATION, INT_STAT_MAILBOX};
use cellgov_time::GuestTicks;

use super::segment_load::{HeldBytes, SegmentChange, SegmentLoad, SegmentStep, STEP_TIME};
use super::segment_memory::{spu_areas, tables, SpeMemory};
use super::segment_service::{
    header_address, RefusedSegment, SegmentConfig, SegmentRefusal, SegmentRequest, SegmentService,
};
use super::{LogicalSpe, SpeChange};
use crate::answer::{HypercallAnswer, HypercallRefusal, UnmodelledError};
use crate::device_interrupt::DeviceInterruptAnswer;
use crate::external::wake_returns;
use crate::group::interrupt::raise::{self, Caller, RaiseOrigin, RaiseState};
use crate::group::state::{GroupStates, StateChange};
use crate::interprocessor::RunningThreads;
use crate::return_path::SavedMsrs;

/// The interrupt class of the outbound interrupt mailbox.
pub(super) const MAILBOX_CLASS: usize = CLASS_APPLICATION as usize;

/// The offset in a type 1 SPE's shadow page of lv1's copy of the class 2
/// interrupt status. The copy has the same offset in the shadow page as the
/// register has in the privilege 1 area.
pub(super) const MAILBOX_STATUS_COPY: u64 = INT_STAT_OFFSETS[MAILBOX_CLASS];

/// The most encrypted bytes that a request can give, and the most plain
/// bytes of a segment: the 256 MB of the console's main memory. No program
/// segment is larger.
const DATA_BYTES_MAX: u64 = 0x1000_0000;

/// The event of a program segment request that is due, as the runtime gives
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentEvent {
    /// The unit that the memory writes carry.
    pub unit: UnitId,
    /// The guest time of the event.
    pub tick: GuestTicks,
}

/// What a step reads.
#[derive(Clone, Copy)]
pub(crate) struct StepInput<'a> {
    /// The service and the page table search of the run.
    pub(crate) config: &'a SegmentConfig,
    /// The firmware version that the hypervisor answers for.
    pub(crate) firmware: Option<&'a str>,
    /// The state of each hypercall group.
    pub(crate) groups: &'a GroupStates,
    /// The partition's real memory, which holds the request, the page table
    /// and the bitmaps.
    pub(crate) memory: &'a GuestMemory,
    /// The saved MSR of each thread.
    pub(crate) msrs: &'a SavedMsrs,
    /// The registers of each running or paused thread.
    pub(crate) running: &'a RunningThreads,
}

/// What one step of a request does.
pub(crate) struct StepOutcome {
    /// What the runtime applies.
    pub(crate) answer: DeviceInterruptAnswer,
    /// The group changes that the hypervisor applies.
    pub(crate) changes: Vec<StateChange>,
    /// The request that the service refused in this step.
    pub(crate) refused: Option<RefusedSegment>,
}

/// Why a step stops the run.
#[derive(Debug)]
pub(crate) struct StepRefusal {
    /// The refusal of the request's hypercall 99.
    pub(crate) refusal: HypercallRefusal,
    /// The request that the service refused in this step. It is `None` for
    /// [`SegmentRefusal::Unsupported`], whose case `refusal` names.
    pub(crate) refused: Option<RefusedSegment>,
}

/// The case that ends a step, with the request of a [`StepRefusal`].
struct StepStop {
    error: UnmodelledError,
    refused: Option<RefusedSegment>,
}

impl From<UnmodelledError> for StepStop {
    fn from(error: UnmodelledError) -> Self {
        Self {
            error,
            refused: None,
        }
    }
}

/// Bytes for one real range.
type RealWrite = (ByteRange, Vec<u8>);

/// How a step gives its event to the partition.
#[derive(Clone, Copy)]
enum Report {
    /// The program runs on, and writes the value to its mailbox.
    Mailbox(u16),
    /// The program stops with the value as its stop code.
    End(u16),
}

/// What the SPE does in a step.
struct Work {
    writes: Vec<RealWrite>,
    change: Option<SegmentChange>,
    report: Report,
    refused: Option<RefusedSegment>,
}

impl Work {
    /// The end of a request that the service refuses for `reason`.
    ///
    /// # Errors
    ///
    /// Returns the case for a reason that is a limit of the service or of the
    /// host. The guest then gets no value. The stop holds the request for a
    /// limit of the host. It holds none for a limit of the service, which the
    /// case names.
    fn refused(
        load: &SegmentLoad,
        request: &SegmentRequest,
        reason: SegmentRefusal,
    ) -> Result<Self, StepStop> {
        let refused = Some(RefusedSegment {
            spe: load.request().spe,
            segment: request.segment(),
            reason,
        });
        match reason {
            SegmentRefusal::NoKey | SegmentRefusal::Damaged { .. } => Ok(Self {
                writes: Vec::new(),
                change: None,
                report: Report::End(SEGMENT_EVENT_REFUSED),
                refused,
            }),
            SegmentRefusal::Unsupported { what } => Err(UnmodelledError::new(what).into()),
            SegmentRefusal::NoHostMemory => Err(StepStop {
                error: NO_HOST_MEMORY,
                refused,
            }),
        }
    }
}

const NO_SERVICE: UnmodelledError = UnmodelledError::new(
    "the program segment request of a type 1 SPE in a run that has no segment service",
);

const NO_TRANSLATOR: UnmodelledError = UnmodelledError::new(
    "the program segment request of a type 1 SPE in a run that has no page table search for an SPE",
);

const HEADER_SIZE: UnmodelledError = UnmodelledError::new(
    "a program segment request whose SELF header gives a size below 24 bytes or above 0x2000 bytes",
);

const TOO_LONG: UnmodelledError = UnmodelledError::new(
    "a program segment request with more encrypted bytes than the console's main memory",
);

const NO_LENGTH: UnmodelledError = UnmodelledError::new(
    "a program segment request whose SELF header gives no number of plain bytes for the segment, or more than the console's main memory",
);

const OTHER_LENGTH: UnmodelledError = UnmodelledError::new(
    "a program segment whose service gives another number of plain bytes than the program header",
);

const NO_HOST_MEMORY: UnmodelledError =
    UnmodelledError::new("a program segment whose plain bytes the host has no memory for");

const NOT_OPEN: UnmodelledError =
    UnmodelledError::new("a block of a program segment request that the SPE did not open");

const ADDRESS: UnmodelledError = UnmodelledError::new(
    "a program segment request with a field past the end of the address space",
);

const MAILBOX_BUSY: UnmodelledError = UnmodelledError::new(
    "a second event of a program segment request before the partition reads the mailbox word of the first one and clears its interrupt",
);

const NO_OUTLET: UnmodelledError =
    UnmodelledError::new("a mailbox interrupt of a type 1 SPE whose irq outlets no source gives");

const NO_SHADOW_PAGE: UnmodelledError =
    UnmodelledError::new("a type 1 SPE whose shadow page CellGov holds no storage for");

const OVER_BITMAP: UnmodelledError = UnmodelledError::new(
    "a program segment request that writes an interrupt state bitmap of a thread",
);

const UNSETTLED: UnmodelledError = UnmodelledError::new(
    "a program segment request with a memory write that a device register file cannot settle",
);

const OVER_LIMIT: UnmodelledError = UnmodelledError::new(
    "a program segment request that passes the run time limit of its SPE, where lv1 ends it",
);

/// The memory of the SPE of `load`.
fn spe_memory<'a>(
    config: &SegmentConfig,
    firmware: Option<&str>,
    groups: &GroupStates,
    load: &SegmentLoad,
    memory: &'a GuestMemory,
) -> Result<SpeMemory<'a>, UnmodelledError> {
    Ok(SpeMemory {
        memory,
        tables: tables(groups, load.request().spe)?,
        translate: config.translate.ok_or(NO_TRANSLATOR)?,
        spu_areas: spu_areas(groups, firmware),
        entry_writes: BTreeMap::new(),
    })
}

/// The address `offset` bytes after `at`.
fn after(at: u64, offset: usize) -> Result<u64, UnmodelledError> {
    at.checked_add(offset as u64).ok_or(ADDRESS)
}

/// The field of `N` bytes at `offset` of `command`.
fn field<const N: usize>(command: &[u8; SEGMENT_COMMAND_BYTES], offset: usize) -> [u8; N] {
    let mut bytes = [0; N];
    bytes.copy_from_slice(&command[offset..offset + N]);
    bytes
}

/// The address of the doubleword that links the next command of `load`: the
/// head of the queue, or the link in the last served command.
fn next_link(load: &SegmentLoad, request: &SegmentRequest) -> Result<u64, UnmodelledError> {
    match load.last_command {
        0 => Ok(request.queue()),
        last => after(last, SEGMENT_COMMAND_NEXT),
    }
}

/// The start of a request: the SPE reads the parameter block and the header,
/// and the service accepts or refuses the request.
///
/// The parameter block also names a doubleword, by its address at +112. The
/// console's program can set its bit 63, and the kernel then checks a footer
/// of the SELF. The kernel's code does not tell for which SELF the program
/// sets the bit. CellGov declares that the doubleword stays 0, as the kernel
/// set it, so the kernel checks no footer.
///
/// Facts: `lv1.spe.self_request_block_112`, `lv1.spe.self_request_footer_bit_blocks`,
/// `lv1.spe.self_request_footer_bit_check`, `lv1.spe.self_request_footer_bit_header`.
fn open(
    load: &SegmentLoad,
    service: &dyn SegmentService,
    spe: &mut SpeMemory<'_>,
) -> Result<Work, StepStop> {
    let parameters: [u8; SEGMENT_PARAMETER_BYTES] = spe.array(load.request().block)?;
    let header = header_address(&parameters);
    let size = u64::from_be_bytes(spe.array(after(header, SELF_HEADER_SIZE_OFFSET)?)?);
    // The kernel passes each size from 1 [OFW-4.93 lv2_kernel a:0x80000000000073DC-0x80000000000073EC].
    // A header below 24 bytes does not hold its own size field.
    let least = SELF_HEADER_SIZE_OFFSET as u64 + 8;
    if !(least..=SEGMENT_HEADER_BYTES_MAX).contains(&size) {
        return Err(HEADER_SIZE.into());
    }
    let request = SegmentRequest::new(parameters, spe.read(header, size)?);
    let start = match service.start(&request) {
        Ok(start) => start,
        Err(reason) => return Work::refused(load, &request, reason),
    };
    // The service sees a damaged header first, and its reason reaches the
    // guest.
    if request.plain_len().is_none_or(|len| len > DATA_BYTES_MAX) {
        return Err(NO_LENGTH.into());
    }
    let writes = match start.capability {
        Some(capability) => spe.write(request.record(), &capability)?,
        None => Vec::new(),
    };
    Ok(Work {
        writes,
        change: Some(SegmentChange::Opened {
            spe: load.request().spe,
            request: Box::new(request),
        }),
        report: Report::Mailbox(SEGMENT_EVENT_ACCEPTED),
        refused: None,
    })
}

/// The block of the command at the effective address `at`. The last block
/// lands the plain bytes of the segment.
///
/// No source tells when the console's program writes the plain bytes.
/// CellGov declares that the last block writes all of them, so no byte
/// lands before the service checked the whole segment.
fn block(
    load: &SegmentLoad,
    at: u64,
    service: &dyn SegmentService,
    spe: &mut SpeMemory<'_>,
) -> Result<Work, StepStop> {
    let request = load.request.as_ref().ok_or(NOT_OPEN)?;
    // The SPE found the command through this link. The read sets R in the
    // page table entry of the link's page.
    spe.read(next_link(load, request)?, 8)?;
    let command = spe.array(at)?;
    let size = u64::from(u32::from_be_bytes(field(&command, SEGMENT_COMMAND_SIZE)));
    let address = u64::from_be_bytes(field(&command, SEGMENT_COMMAND_ADDRESS));
    if load.data.0.len() as u64 + size > DATA_BYTES_MAX {
        return Err(TOO_LONG.into());
    }
    let data = spe.read(address, size)?;
    let status_at = after(at, SEGMENT_COMMAND_STATUS)?;
    let served = SEGMENT_COMMAND_SERVED.to_be_bytes();
    if command[SEGMENT_COMMAND_LAST] != SEGMENT_COMMAND_IS_LAST {
        return Ok(Work {
            writes: spe.write(status_at, &served)?,
            change: Some(SegmentChange::BlockTaken {
                spe: load.request().spe,
                data: HeldBytes(data),
            }),
            report: Report::Mailbox(SEGMENT_EVENT_ACCEPTED),
            refused: None,
        });
    }
    let all = [&load.data.0[..], &data].concat();
    let plain = match service.plain_bytes(request, &all) {
        Ok(plain) => plain,
        Err(reason) => return Work::refused(load, request, reason),
    };
    if request.plain_len() != Some(plain.len() as u64) {
        return Err(OTHER_LENGTH.into());
    }
    let mut writes = spe.write(request.destination(), &plain)?;
    writes.extend(spe.write(status_at, &served)?);
    Ok(Work {
        writes,
        change: None,
        report: Report::End(SEGMENT_EVENT_ACCEPTED),
        refused: None,
    })
}

/// lv1's writes for `report` to the shadow page of `spe`.
///
/// Facts: `topic:lv1.spe.type_1_interrupts`, `topic:lv1.spe.type_1_request_end`.
fn shadow_page_writes(
    spe: &LogicalSpe,
    report: Report,
    memory: &GuestMemory,
) -> Result<Vec<RealWrite>, UnmodelledError> {
    let writes = match report {
        Report::Mailbox(_) => vec![(MAILBOX_STATUS_COPY, INT_STAT_MAILBOX.to_be_bytes().to_vec())],
        Report::End(value) => {
            // The kernel reads only the stop code, the high halfword. No
            // source gives the low halfword at the end of the console's
            // program. CellGov declares P alone, the bit of a
            // stop-and-signal instruction [CBEA p:94 s:8.5.2].
            let status = u32::from(value) << SPU_STATUS_STOP_CODE_SHIFT | SPU_STATUS_P;
            let doublewords = [
                (SPE_COMPLETION_CODE_OFFSET, SPE_COMPLETION_STOPPED),
                (LOGICAL_SPE_STATUS_OFFSET, SPE_ENDED_STATUS),
            ];
            let copies = INT_STAT_OFFSETS.map(|offset| (offset, 0));
            let mut writes = vec![(SPE_COMPLETION_STATUS_OFFSET, status.to_be_bytes().to_vec())];
            writes.extend(
                doublewords
                    .into_iter()
                    .chain(copies)
                    .map(|(offset, value): (u64, u64)| (offset, value.to_be_bytes().to_vec())),
            );
            writes
        }
    };
    writes
        .into_iter()
        .map(|(offset, bytes)| {
            writable(spe.shadow_real + offset, bytes, memory).ok_or(NO_SHADOW_PAGE)
        })
        .collect()
}

/// The write of `bytes` at the real address `at`, or `None` when `memory`
/// does not take it.
fn writable(at: u64, bytes: Vec<u8>, memory: &GuestMemory) -> Option<RealWrite> {
    ByteRange::new(GuestAddr::new(at), bytes.len() as u64)
        .filter(|range| memory.validate_write(*range, bytes.len()).is_ok())
        .map(|range| (range, bytes))
}

/// The irq outlet or the port of the SPE `spe` that lv1 signals for
/// `report`, or `None` when the SPE's mask takes no such event.
fn signalled(
    spe: u64,
    report: Report,
    firmware: Option<&str>,
    groups: &GroupStates,
) -> Result<Option<u64>, UnmodelledError> {
    match report {
        Report::Mailbox(_) => {
            let mask = groups
                .spe()
                .masks()
                .masks()
                .get(&(spe, MAILBOX_CLASS as u64));
            if mask.is_none_or(|mask| mask.mask & INT_STAT_MAILBOX == 0) {
                return Ok(None);
            }
            firmware
                .and_then(|firmware| game_os_spe_by_id(firmware, spe))
                .map(|call| Some(call.outlets[MAILBOX_CLASS]))
                .ok_or(NO_OUTLET)
        }
        Report::End(_) => {
            let notifier = groups.spe().notifiers().notifiers().get(&spe);
            Ok(notifier
                .filter(|notifier| notifier.mask & SPE_END_EVENT != 0)
                .map(|notifier| notifier.port))
        }
    }
}

/// The irq outlets and the ports that a step due by `tick` can signal: for
/// each such step, the ones of both kinds of report.
///
/// An outlet that no source gives is left out, because the step then refuses.
pub(crate) fn signalled_by_due_steps(
    tick: GuestTicks,
    firmware: Option<&str>,
    groups: &GroupStates,
) -> Vec<u64> {
    let loads = groups.spe().segments().loads().values();
    loads
        .filter(|load| load.due().is_some_and(|due| due <= tick))
        .flat_map(|load| {
            let spe = load.request().spe;
            [Report::Mailbox(0), Report::End(0)]
                .map(|report| signalled(spe, report, firmware, groups).ok().flatten())
        })
        .flatten()
        .collect()
}

/// Whether `writes` reach the interrupt state bitmap of a thread, whose mask
/// lv1's event reads.
fn reaches_bitmap(groups: &GroupStates, writes: &[RealWrite]) -> bool {
    let bitmaps = groups.interrupt().bitmaps();
    let mut held = bitmaps.bitmaps().keys().filter_map(|&key| {
        let at = GuestAddr::new(bitmaps.bitmap(key)?);
        ByteRange::new(at, IRQ_MASK_OFFSET + IRQ_STATUS_BYTES)
    });
    held.any(|bitmap| writes.iter().any(|(range, _)| range.overlaps(bitmap)))
}

/// What the step of `load` that is due at the tick of `event` does.
///
/// The writes come in this order:
/// 1. R and C of the page table entries that the SPE used;
/// 2. what the SPE writes: the capability or the plain bytes, and then
///    the status of the command;
/// 3. what lv1 writes: the shadow page, and then the plug's bit.
///
/// # Errors
///
/// Returns a [`StepRefusal`] with a [`HypercallRefusal::UnmodelledInput`] that
/// names the request's hypercall 99, in these cases:
/// - the run has no service or no page table search;
/// - the run time limit of the SPE is over;
/// - the hypervisor holds no page table for the SPE's address space, or the
///   space names fewer than two large page sizes;
/// - an access of the SPE finds no page, a byte with no value or no writable
///   storage, or reaches the area of a physical SPU;
/// - a field of the request passes the end of the address space;
/// - no storage holds the SPE's shadow page;
/// - the header's size or the number of encrypted bytes is out of range;
/// - the header gives no number of plain bytes, or one out of range, or the
///   service gives another number;
/// - the service does not serve a program of this form, or the host has no
///   memory for the plain bytes;
/// - the partition did not read the mailbox word of the event before, or did
///   not clear its interrupt;
/// - the SPE writes an interrupt state bitmap;
/// - lv1's event, or the return of a woken or signalled thread, is a case
///   that the model does not cover;
/// - a register file of the memory cannot settle the writes.
///
/// [`SegmentRefusal::NoKey`] and [`SegmentRefusal::Damaged`] are no error: the
/// guest gets the value of a refused request.
pub(crate) fn step_entry(
    event: &SegmentEvent,
    load: &SegmentLoad,
    input: &StepInput<'_>,
) -> Result<StepOutcome, StepRefusal> {
    step(event, load, input).map_err(|stop| StepRefusal {
        refusal: load.refusal(stop.error.what),
        refused: stop.refused,
    })
}

fn step(
    event: &SegmentEvent,
    load: &SegmentLoad,
    input: &StepInput<'_>,
) -> Result<StepOutcome, StepStop> {
    let id = load.request().spe;
    let service = input.config.service.as_deref().ok_or(NO_SERVICE)?;
    if load.is_over_limit(event.tick) {
        return Err(OVER_LIMIT.into());
    }
    // The SPE program waits while its mailbox is full, and lv1 holds back
    // the end of a program whose mailbox interrupt the partition did not
    // clear.
    if load.mailbox.is_some() || load.status != 0 {
        return Err(MAILBOX_BUSY.into());
    }
    let (work, entry_writes) = spe_work(load, service, input)?;
    // Another host can hold the key that this one lacks, and on that host the
    // step may not reach an error of `outcome`. So the stop keeps the request.
    let refused = work.refused;
    outcome(event, id, work, entry_writes, input).map_err(|error| StepStop { error, refused })
}

/// The outcome of the step of `event` in which the SPE `id` did `work` and
/// changed the page table entry bytes `entry_writes`, by real address.
fn outcome(
    event: &SegmentEvent,
    id: u64,
    work: Work,
    entry_writes: BTreeMap<u64, u8>,
    input: &StepInput<'_>,
) -> Result<StepOutcome, UnmodelledError> {
    let mut writes = entry_writes
        .into_iter()
        .map(|(at, byte)| writable(at, vec![byte], input.memory).ok_or(UNSETTLED))
        .collect::<Result<Vec<_>, _>>()?;
    writes.extend(work.writes);
    if reaches_bitmap(input.groups, &writes) {
        return Err(OVER_BITMAP);
    }
    let logical = input.groups.spe().spes().spe(id).ok_or(NO_SHADOW_PAGE)?;
    writes.extend(shadow_page_writes(logical, work.report, input.memory)?);

    let mut answer = step_answer(event, id, work.change, work.report, writes);
    signal(event, id, work.report, input, &mut answer)?;
    finish(input, answer, work.refused)
}

/// What the SPE of `load` does in its due step, and the bytes with R and C of
/// the page table entries that it used, by real address.
fn spe_work(
    load: &SegmentLoad,
    service: &dyn SegmentService,
    input: &StepInput<'_>,
) -> Result<(Work, BTreeMap<u64, u8>), StepStop> {
    let StepInput {
        config,
        firmware,
        groups,
        memory,
        ..
    } = *input;
    let mut spe = spe_memory(config, firmware, groups, load, memory)?;
    let work = match load.step() {
        SegmentStep::Open(_) => open(load, service, &mut spe)?,
        SegmentStep::Block { command, .. } => block(load, command, service, &mut spe)?,
        SegmentStep::Wait => return Err(NOT_OPEN.into()),
    };
    Ok((work, spe.entry_writes))
}

/// The answer that applies `change`, the change of `report` for the SPE `id`,
/// and `writes` as the effects of `event`.
fn step_answer(
    event: &SegmentEvent,
    id: u64,
    change: Option<SegmentChange>,
    report: Report,
    writes: Vec<RealWrite>,
) -> HypercallAnswer {
    // The r3 and the return path of this answer reach no thread.
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.changes.extend(change.map(StateChange::from));
    answer.push_change(match report {
        Report::Mailbox(value) => SegmentChange::MailboxWritten {
            spe: id,
            word: u32::from(value),
        },
        Report::End(_) => SegmentChange::Ended(id),
    });
    answer.effects = writes
        .into_iter()
        .map(|(range, bytes)| Effect::SharedWriteIntent {
            range,
            bytes: WritePayload::new(bytes),
            source: event.unit,
            source_time: event.tick,
        })
        .collect();
    answer
}

/// Adds to `answer` what lv1's event of `report` for the SPE `id` does, when
/// the SPE's mask takes such an event.
fn signal(
    event: &SegmentEvent,
    id: u64,
    report: Report,
    input: &StepInput<'_>,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    let Some(object) = signalled(id, report, input.firmware, input.groups)? else {
        return Ok(());
    };
    let interrupt = input.groups.interrupt();
    let state = RaiseState {
        bitmaps: interrupt.bitmaps(),
        ports: interrupt.ports(),
        paused: interrupt.paused(),
        storage: input.memory,
    };
    let origin = RaiseOrigin {
        caller: Caller::Device,
        unit: event.unit,
        tick: event.tick,
    };
    raise::event(origin, &state, object, answer)?;
    Ok(())
}

/// The outcome of a step with `answer`: the returns of the threads that the
/// step wakes, and the check that the memory can settle its writes.
fn finish(
    input: &StepInput<'_>,
    answer: HypercallAnswer,
    refused: Option<RefusedSegment>,
) -> Result<StepOutcome, UnmodelledError> {
    let StepInput {
        firmware,
        groups,
        memory,
        msrs,
        running,
        ..
    } = *input;
    let ppe_id = firmware.and_then(game_os_logical_ppe_id);
    let (resumed, interrupted) =
        wake_returns(ppe_id, groups, memory, msrs, running, &answer.changes)?;
    let ranges: Vec<ByteRange> = answer
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } => Some(*range),
            _ => None,
        })
        .collect();
    if memory.unsettled_by(&ranges, &[]).is_some() {
        return Err(UNSETTLED);
    }
    Ok(StepOutcome {
        answer: DeviceInterruptAnswer {
            effects: answer.effects,
            resumed,
            interrupted,
        },
        changes: answer.changes,
        refused,
    })
}

/// The command that each waiting SPE finds in `memory` at `tick`, as the
/// changes that the hypervisor applies.
///
/// The SPE reads the head of the queue for its first command, and the link
/// of the last served command after that. It takes a command that the guest
/// marked ready. These reads set R in no page table entry; the read of the
/// block's step sets it.
///
/// # Errors
///
/// Returns a [`HypercallRefusal::UnmodelledInput`] that names the request's
/// hypercall 99, in these cases:
/// - the run time limit of an SPE is over at `tick`;
/// - an SPE waits for a command, and the run has no page table search, or
///   the hypervisor holds no usable page table for the SPE;
/// - one of these reads finds no page or no value, reaches the area of a
///   physical SPU, or passes the end of the address space.
pub(crate) fn found_commands(
    tick: GuestTicks,
    config: &SegmentConfig,
    firmware: Option<&str>,
    groups: &GroupStates,
    memory: &GuestMemory,
) -> Result<Vec<StateChange>, HypercallRefusal> {
    let mut found = Vec::new();
    for load in groups.spe().segments().loads().values() {
        if load.is_over_limit(tick) {
            return Err(load.refusal(OVER_LIMIT.what));
        }
        let command = next_command(load, config, firmware, groups, memory)
            .map_err(|error| load.refusal(error.what))?;
        found.extend(command.map(|command| {
            StateChange::from(SegmentChange::CommandFound {
                spe: load.request().spe,
                command,
                due: tick.saturating_add(STEP_TIME),
            })
        }));
    }
    Ok(found)
}

/// The address of the command that the SPE of `load` finds, or `None` when
/// it finds none or does not wait for one.
fn next_command(
    load: &SegmentLoad,
    config: &SegmentConfig,
    firmware: Option<&str>,
    groups: &GroupStates,
    memory: &GuestMemory,
) -> Result<Option<u64>, UnmodelledError> {
    let (SegmentStep::Wait, Some(request)) = (load.step(), &load.request) else {
        return Ok(None);
    };
    let mut spe = spe_memory(config, firmware, groups, load, memory)?;
    let command = u64::from_be_bytes(spe.array(next_link(load, request)?)?);
    if command == 0 {
        return Ok(None);
    }
    let ready = u16::from_be_bytes(spe.array(after(command, SEGMENT_COMMAND_READY)?)?);
    Ok((ready == SEGMENT_COMMAND_IS_READY).then_some(command))
}

impl From<SegmentChange> for StateChange {
    fn from(change: SegmentChange) -> Self {
        SpeChange::Segment(change).into()
    }
}

#[cfg(test)]
#[path = "tests/segment_fixture.rs"]
pub(crate) mod fixture;

#[cfg(test)]
#[path = "tests/segment_completion_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/segment_refusal_tests.rs"]
mod refusal_tests;
