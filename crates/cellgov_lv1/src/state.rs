//! The hypervisor's state: the state of each hypercall group, and its
//! own records of:
//! - the witnesses of numbers with no handler;
//! - the guest TTY sink;
//! - the repository reads;
//! - the refused program segment requests, and the last accepted ones;
//! - the refusal that stopped the run.

use std::collections::BTreeMap;
use std::sync::Arc;

use cellgov_effects::Effect;
use cellgov_mem::{ByteRange, GuestMemory, Line};
use cellgov_ps3_abi::lv1::call::READ_REPOSITORY_NODE;
use cellgov_time::GuestTicks;

use super::answer::{unmodelled, HypercallDisposition, HypercallRefusal, ThreadResume};
use super::decrementer_wake::{wake_entry, DecrementerWake};
use super::device_interrupt::{device_entry, DeviceInterrupt, DeviceInterruptAnswer};
use super::device_line::DeviceLines;
use super::external::returns;
use super::handlers::{answers, dispatch};
use super::identity::ConsoleIdentity;
use super::interprocessor::RunningThreads;
use super::mediated::{take_entry, MediatedEntry, MediatedTake};
use super::request::{CallerTranslation, HypercallRequest};
use super::return_path::SavedMsrs;
use super::sector_source::{MissingSectors, SectorSource, SectorSources};
use super::vector;
use crate::group::hypercall::HandlerInput;
use crate::group::interrupt::bitmap::IrqStateBitmapState;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::interrupt::InterruptChange;
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::memory::region::MemoryState;
use crate::group::partition::repository::{read_record, RepositoryRead};
use crate::group::spe::{SegmentChange, SpeChange};
use crate::group::state::{GroupStates, StateChange};

/// `disposition`, or a refusal when a register file of `storage` cannot
/// settle the memory writes and DMA window changes of its answer
/// ([`GuestMemory::unsettled_by`]). The refused answer lands nothing.
fn settled(
    request: &HypercallRequest,
    storage: &GuestMemory,
    disposition: HypercallDisposition,
) -> HypercallDisposition {
    let HypercallDisposition::Answered(answer) = &disposition else {
        return disposition;
    };
    let writes: Vec<ByteRange> = answer
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } => Some(*range),
            _ => None,
        })
        .collect();
    if storage.unsettled_by(&writes, &answer.dma_windows).is_none() {
        return disposition;
    }
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what: unmodelled(
            "a memory write or DMA window change that a device register file cannot settle",
        ),
    })
}

/// How often the hypervisor saw one hypercall number that no handler
/// answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HypercallWitness {
    /// Calls of the number.
    pub hits: u64,
    /// The guest time of the first call.
    pub first_tick: GuestTicks,
}

/// CellGov's hypervisor, the firmware version it answers for, the state
/// of each hypercall group, and its records.
///
/// The firmware version selects the values that the repository reads,
/// the allocations and the address space calls answer. The answers
/// depend on the group states, so the group states are guest state, and
/// [`Self::sync_term`] hashes them. No answer depends on the records.
/// These parts are configuration, as the firmware version is:
/// - the device lines;
/// - the console identity;
/// - the sector sources;
/// - the service for program segments, and the page table search of the
///   SPE that requests them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hypervisor {
    firmware: Option<String>,
    segment_config: crate::group::spe::segment_service::SegmentConfig,
    lines: DeviceLines,
    identity: ConsoleIdentity,
    sectors: SectorSources,
    groups: GroupStates,
    witnesses: BTreeMap<u64, HypercallWitness>,
    refused_segments: Vec<crate::RefusedSegment>,
    last_opened_program: Option<crate::SegmentRequest>,
    last_opened_module: Option<crate::SegmentRequest>,
    console: Vec<u8>,
    repository_reads: Vec<RepositoryRead>,
    refusal: Option<HypercallRefusal>,
    missing_sectors: Option<MissingSectors>,
}

impl Hypervisor {
    /// A hypervisor with empty records and no firmware version. It
    /// refuses every repository read.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes the hypervisor answer for the firmware version `version`,
    /// such as `"4.93"`.
    pub fn set_firmware(&mut self, version: &str) {
        self.firmware = Some(version.to_string());
    }

    /// Makes `service` give the plain bytes of the program segments that the
    /// kernel requests with hypercall 99. Call it before the first step.
    ///
    /// The service is configuration, as the firmware version is. The first
    /// step of a request in a run with no service is a refusal.
    pub fn set_segment_service(&mut self, service: std::sync::Arc<dyn crate::SegmentService>) {
        self.segment_config.service = Some(service);
    }

    /// Makes `search` translate the addresses of a type 1 SPE. Call it
    /// before the first step. The search is configuration, as the firmware
    /// version is.
    pub fn set_spe_translator(&mut self, search: crate::SpeTranslator) {
        self.segment_config.translate = Some(search);
    }

    /// The identity of the segment service, when the run has one.
    pub fn segment_service_identity(&self) -> Option<[u8; 32]> {
        let service = self.segment_config.service.as_ref();
        service.map(|service| service.identity())
    }

    /// Each program segment request that ended with a failed authentication
    /// for the guest, in order. The last entry can be a request that the
    /// service refused in the step that set [`Self::refusal`]. The guest then
    /// got no value. A request that the host had no memory for is always such
    /// an entry. The record holds no request that the service refused for
    /// [`SegmentRefusal::Unsupported`](crate::SegmentRefusal::Unsupported).
    ///
    /// This record is for the report of the run, and no state hash covers it.
    pub fn refused_segments(&self) -> &[crate::RefusedSegment] {
        &self.refused_segments
    }

    /// The last request for a segment of a program that the service accepted
    /// and that did not stop the run, or `None` when there is none. A request
    /// for a segment of a PRX module is not among them. The service can still
    /// refuse the bytes of the segment.
    ///
    /// This record is for the report of the run, and no state hash covers it.
    pub fn last_opened_program(&self) -> Option<&crate::SegmentRequest> {
        self.last_opened_program.as_ref()
    }

    /// The last request for a segment of a PRX module that the service
    /// accepted, as [`Self::last_opened_program`] for a program.
    pub fn last_opened_module(&self) -> Option<&crate::SegmentRequest> {
        self.last_opened_module.as_ref()
    }

    /// Routes the line of the register file whose lowest word is at the
    /// real address `base` to the device interrupt `interrupt`. Call it
    /// before the first step; see [`DeviceLines::route`].
    pub fn route_device_line(&mut self, base: u64, interrupt: u64) {
        self.lines.route(base, interrupt);
    }

    /// Makes the hypervisor serve `identity` in place of
    /// [`SYNTHETIC_CONSOLE_IDENTITY`](crate::SYNTHETIC_CONSOLE_IDENTITY).
    /// Call it before the first step.
    ///
    /// No source gives the device type of a console whose product code
    /// is not the served device type. The hypervisor refuses request
    /// 0x19002 under such an identity.
    pub fn set_console_identity(&mut self, identity: ConsoleIdentity) {
        self.identity = identity;
    }

    /// The console identity the hypervisor serves.
    pub fn console_identity(&self) -> &ConsoleIdentity {
        &self.identity
    }

    /// Makes `source` give the sectors of the region `region` of the storage
    /// device `device`. Call it before the first step.
    ///
    /// `region` is the number that the partition passes to `storage_read`. A
    /// second source of a region replaces the first. The completion of a read
    /// or a write of a region with no source is a refusal.
    pub fn set_sector_source(&mut self, device: u64, region: u64, source: Arc<dyn SectorSource>) {
        self.sectors.set(device, region, source);
    }

    /// The source of each storage region that the run can read.
    pub fn sector_sources(&self) -> &SectorSources {
        &self.sectors
    }

    /// Why CellGov had no bytes for a storage read or write, when
    /// [`Self::refusal`] is the refusal of that request's completion.
    pub fn missing_sectors(&self) -> Option<&MissingSectors> {
        self.missing_sectors.as_ref()
    }

    /// The device interrupt id of each routed register file line.
    pub fn device_lines(&self) -> &DeviceLines {
        &self.lines
    }

    /// The firmware version the hypervisor answers for.
    pub fn firmware(&self) -> Option<&str> {
        self.firmware.as_deref()
    }

    /// The disposition of `request` from a caller with no real storage,
    /// as [`Self::dispatch_with`] gives it. Each page table call refuses.
    pub fn dispatch(&mut self, request: &HypercallRequest) -> HypercallDisposition {
        self.dispatch_with(request, &GuestMemory::new(0))
    }

    /// The disposition of `request` from a caller whose real address
    /// space is `storage`, as [`Self::dispatch_returning`] gives it for
    /// threads that give no saved MSR.
    pub fn dispatch_with(
        &mut self,
        request: &HypercallRequest,
        storage: &GuestMemory,
    ) -> HypercallDisposition {
        self.dispatch_returning(request, storage, &SavedMsrs::default())
    }

    /// The disposition of `request` from a caller whose real address
    /// space is `storage`, after the state and the records note it:
    /// - each change the answer carries applies to its group's state, in
    ///   order;
    /// - a console write appends its bytes to the TTY sink;
    /// - a repository read that reaches its handler appends its record,
    ///   answered or refused;
    /// - a number with no handler counts toward its witness, whether
    ///   lv1's answer or a refusal disposes of it;
    /// - the first refusal is kept.
    ///
    /// An answer also carries the external interrupt of each return that
    /// the call causes, from the saved MSR of each thread in `msrs`. When
    /// CellGov does not model one of those returns, the call is a refusal.
    ///
    /// No thread gives running registers, so a call that sends a running
    /// thread an interprocessor interrupt is a refusal; see
    /// [`Self::dispatch_signalling`]. The caller and a paused thread that
    /// the call wakes keep their decrementers. The caller takes a page
    /// table load.
    pub fn dispatch_returning(
        &mut self,
        request: &HypercallRequest,
        storage: &GuestMemory,
        msrs: &SavedMsrs,
    ) -> HypercallDisposition {
        self.dispatch_signalling(
            request,
            CallerTranslation::Loads,
            storage,
            msrs,
            &RunningThreads::default(),
        )
    }

    /// The disposition of `request`, as [`Self::dispatch_returning`] gives
    /// it, where `running` gives the registers of each running or paused
    /// thread and `caller` tells whether the caller takes a page table load.
    ///
    /// An answer also carries the external interrupt that lv1's handler
    /// raises for each running thread that the call sends an
    /// interprocessor interrupt. When CellGov does not model that
    /// interrupt, the call is a refusal.
    pub fn dispatch_signalling(
        &mut self,
        request: &HypercallRequest,
        caller: CallerTranslation,
        storage: &GuestMemory,
        msrs: &SavedMsrs,
        running: &RunningThreads,
    ) -> HypercallDisposition {
        self.dispatch_with_levels(request, caller, storage, msrs, running, Vec::new())
    }

    /// The disposition of `request`, as [`Self::dispatch_signalling`] gives
    /// it, with the line states of `levels`.
    ///
    /// Each pair of `levels` is a device interrupt id and the state of its line
    /// at the call. That state replaces the state from the register file,
    /// because the file can already hold the store of a step that ends after
    /// the call.
    pub fn dispatch_with_levels(
        &mut self,
        request: &HypercallRequest,
        caller: CallerTranslation,
        storage: &GuestMemory,
        msrs: &SavedMsrs,
        running: &RunningThreads,
        levels: Vec<(u64, Line)>,
    ) -> HypercallDisposition {
        let lines = (!levels.is_empty()).then(|| self.lines.with_levels(levels));
        let input = HandlerInput {
            firmware: self.firmware.as_deref(),
            groups: &self.groups,
            storage,
            caller,
            registers: request.thread.and_then(|thread| running.of(thread)),
            lines: lines.as_ref().unwrap_or(&self.lines),
            identity: &self.identity,
            from_gpu: false,
        };
        let disposition = dispatch(request, &input);
        let disposition = match disposition {
            HypercallDisposition::Answered(answer) => {
                let firmware = self.firmware.as_deref();
                returns(
                    request,
                    firmware,
                    &self.groups,
                    storage,
                    msrs,
                    running,
                    answer,
                )
            }
            refused => refused,
        };
        let disposition = settled(request, storage, disposition);
        // A read that lv1's vector answers or refuses never reaches the
        // node table, so it is no repository read.
        if request.number == READ_REPOSITORY_NODE
            && vector::vector_disposition(request, self.firmware.as_deref()).is_none()
        {
            self.repository_reads.push(read_record(
                request,
                self.firmware.as_deref(),
                self.groups.storage(),
                &disposition,
            ));
        }
        if !answers(request.number) {
            self.witnesses
                .entry(request.number)
                .and_modify(|w| w.hits = w.hits.saturating_add(1))
                .or_insert(HypercallWitness {
                    hits: 1,
                    first_tick: request.tick,
                });
        }
        match &disposition {
            HypercallDisposition::Answered(answer) => {
                for change in &answer.changes {
                    self.groups.apply(change.clone());
                }
                if let Some(write) = &answer.console {
                    self.console.extend_from_slice(write.bytes());
                }
            }
            HypercallDisposition::Refused(refusal) => {
                self.refusal.get_or_insert(*refusal);
            }
        }
        disposition
    }

    /// The state of each hypercall group.
    pub fn groups(&self) -> &GroupStates {
        &self.groups
    }

    /// Applies an interrupt change that no answer carries.
    pub(crate) fn apply_interrupt_change(&mut self, change: InterruptChange) {
        self.groups.apply(change.into());
    }

    /// The partition's memory regions and its region counter.
    pub fn memory(&self) -> &MemoryState {
        self.groups.memory().regions()
    }

    /// The partition's virtual address spaces and the selected one.
    pub fn address_spaces(&self) -> &AddressSpaceState {
        self.groups.memory().spaces()
    }

    /// The interrupt state bitmap that each logical PPE thread
    /// registered.
    pub fn irq_state_bitmaps(&self) -> &IrqStateBitmapState {
        self.groups.interrupt().bitmaps()
    }

    /// The partition's event receive ports.
    pub fn event_receive_ports(&self) -> &EventReceivePortState {
        self.groups.interrupt().ports()
    }

    /// The sync-state terms of the hypervisor's guest state: the state of
    /// each hypercall group. The records add no term.
    pub fn sync_term(&self) -> u128 {
        self.groups.sync_term()
    }

    /// Each number with no handler that the hypervisor saw, ascending.
    pub fn witnesses(&self) -> &BTreeMap<u64, HypercallWitness> {
        &self.witnesses
    }

    /// Every byte the logical console took, in order.
    pub fn console_text(&self) -> &[u8] {
        &self.console
    }

    /// Every repository read, in the order the kernel made them.
    pub fn repository_reads(&self) -> &[RepositoryRead] {
        &self.repository_reads
    }

    /// The first refusal, which stops the run.
    pub fn refusal(&self) -> Option<HypercallRefusal> {
        self.refusal
    }

    /// Tests `take`, a thread's take of a mediated external interrupt, as
    /// lv1's handler tests it, and returns where the handler sends the
    /// thread. `storage` is the thread's real address space, which holds
    /// the masks.
    ///
    /// The take changes no group state.
    ///
    /// # Errors
    ///
    /// Returns [`HypercallRefusal::MediatedExternal`] for a take that the
    /// model does not cover. The hypervisor keeps the refusal as the first
    /// one when it keeps no earlier refusal.
    pub fn take_mediated_external(
        &mut self,
        take: &MediatedTake,
        storage: &GuestMemory,
    ) -> Result<MediatedEntry, HypercallRefusal> {
        let firmware = self.firmware.as_deref();
        take_entry(take, firmware, self.groups.interrupt(), storage).inspect_err(|refusal| {
            self.refusal.get_or_insert(*refusal);
        })
    }

    /// Ends the pause of the thread of `wake` at its decrementer deadline,
    /// as lv1's timer does, and returns the [`ThreadResume`] of the
    /// thread. `storage` is the thread's real address space, which holds
    /// the masks, and `msrs` gives the thread's saved MSR.
    ///
    /// The answer is `None`, and the state does not change, when lv1 holds
    /// the thread in no pause that its decrementer ends.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the thread's `pause` when the model does not
    /// cover the return of the thread. The state does not change. The
    /// hypervisor keeps the refusal as the first one when it keeps no
    /// earlier refusal.
    pub fn wake_on_decrementer(
        &mut self,
        wake: &DecrementerWake,
        storage: &GuestMemory,
        msrs: &SavedMsrs,
    ) -> Result<Option<ThreadResume>, HypercallRefusal> {
        let firmware = self.firmware.as_deref();
        let resume =
            wake_entry(wake, firmware, &self.groups, storage, msrs).inspect_err(|refusal| {
                self.refusal.get_or_insert(*refusal);
            })?;
        if resume.is_some() {
            self.groups
                .apply(InterruptChange::ThreadWoken(wake.thread).into());
        }
        Ok(resume)
    }

    /// Runs the step of the program segment request that is due at the tick
    /// of `event`, and returns what the runtime applies. `memory` holds the
    /// request and the bitmaps.
    ///
    /// The answer is `None`, and the state does not change, when no step is
    /// due.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the request's hypercall 99 when the model does
    /// not cover the step, or when the run has no segment service. The state
    /// does not change. The hypervisor keeps the refusal as the first one
    /// when it keeps no earlier refusal.
    pub fn step_segment_request(
        &mut self,
        event: &crate::SegmentEvent,
        memory: &GuestMemory,
        msrs: &SavedMsrs,
        running: &RunningThreads,
    ) -> Result<Option<DeviceInterruptAnswer>, HypercallRefusal> {
        use crate::group::spe::segment_completion::{step_entry, StepInput};
        let next = self.groups.spe().segments().next();
        let Some((_, load)) = next.filter(|&(due, _)| due <= event.tick) else {
            return Ok(None);
        };
        let input = StepInput {
            config: &self.segment_config,
            firmware: self.firmware.as_deref(),
            groups: &self.groups,
            memory,
            msrs,
            running,
        };
        let outcome = step_entry(event, load, &input).map_err(|stop| {
            let refusal = load.refusal(stop.error.what);
            if self.refusal.is_none() {
                self.refusal = Some(refusal);
                self.refused_segments.extend(stop.refused);
            }
            refusal
        })?;
        for change in outcome.changes {
            self.note_opened_segment(&change);
            self.groups.apply(change);
        }
        self.refused_segments.extend(outcome.refused);
        Ok(Some(outcome.answer))
    }

    /// Keeps the request of `change` as the last one of a module or of a
    /// program, when `change` accepts a segment request.
    fn note_opened_segment(&mut self, change: &StateChange) {
        let StateChange::Spe(change) = change else {
            return;
        };
        let SpeChange::Segment(SegmentChange::Opened { request, .. }) = change.as_ref() else {
            return;
        };
        let last = match request.is_module() {
            true => &mut self.last_opened_module,
            false => &mut self.last_opened_program,
        };
        *last = Some(request.as_ref().clone());
    }

    /// Gives each type 1 SPE that waits for a block the command that it
    /// finds in `memory` at `tick`. A store of the kernel queues the command,
    /// so an SPE finds none before that store commits.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the request's hypercall 99 when the SPE cannot
    /// read its queue, or when its run time limit is over. The state does not
    /// change. The hypervisor keeps the refusal as the first one when it keeps
    /// no earlier refusal.
    pub fn find_segment_commands(
        &mut self,
        tick: GuestTicks,
        memory: &GuestMemory,
    ) -> Result<(), HypercallRefusal> {
        if !self.groups.spe().segments().waits_for_command() {
            return Ok(());
        }
        let find = crate::group::spe::segment_completion::found_commands;
        let firmware = self.firmware.as_deref();
        let found = find(tick, &self.segment_config, firmware, &self.groups, memory).inspect_err(
            |refusal| {
                self.refusal.get_or_insert(*refusal);
            },
        )?;
        for change in found {
            self.groups.apply(change);
        }
        Ok(())
    }

    /// Runs lv1's event for the request line of `device` on the irq outlet
    /// bound to its interrupt id, and returns what the runtime applies.
    /// `storage` holds the bitmaps, `msrs` gives each thread's saved MSR,
    /// and `running` gives the registers of each running or paused thread.
    ///
    /// The answer is `None`, and the state does not change, when the event
    /// changes nothing. Otherwise the event's changes apply to the
    /// interrupt group's state.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the event when the model does not cover it.
    /// The state does not change. The hypervisor keeps the refusal as the
    /// first one when it keeps no earlier refusal.
    pub fn raise_device_interrupt(
        &mut self,
        device: &DeviceInterrupt,
        storage: &GuestMemory,
        msrs: &SavedMsrs,
        running: &RunningThreads,
    ) -> Result<Option<DeviceInterruptAnswer>, HypercallRefusal> {
        let firmware = self.firmware.as_deref();
        let event = device_entry(device, firmware, &self.groups, storage, msrs, running)
            .inspect_err(|refusal| {
                self.refusal.get_or_insert(*refusal);
            })?;
        Ok(event.map(|(answer, changes)| {
            for change in changes {
                self.groups.apply(change);
            }
            answer
        }))
    }

    /// Runs lv1's answer to `interrupt`, an interrupt that a physical SPU
    /// sent, and returns what the runtime applies.
    ///
    /// # Errors
    ///
    /// Returns the refusal of an interrupt that the model does not cover.
    /// The state does not change. The hypervisor keeps the refusal as the
    /// first one when it keeps no earlier refusal.
    pub fn raise_spu_interrupt(
        &mut self,
        interrupt: &crate::SpuInterrupt,
        storage: &GuestMemory,
        msrs: &SavedMsrs,
        running: &RunningThreads,
    ) -> Result<DeviceInterruptAnswer, HypercallRefusal> {
        let firmware = self.firmware.as_deref();
        let entry = crate::group::spe::spu_interrupt::spu_interrupt_entry;
        let (answer, changes) = entry(interrupt, firmware, &self.groups, storage, msrs, running)
            .inspect_err(|refusal| {
                self.refusal.get_or_insert(*refusal);
            })?;
        for change in changes {
            self.groups.apply(change);
        }
        Ok(answer)
    }

    /// Runs lv1's handler for the display event `event`, and returns what
    /// the runtime applies. `memory` holds the driver info blocks and the
    /// bitmaps.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the event when the model does not cover it.
    /// The state does not change. The hypervisor keeps the refusal as the
    /// first one when it keeps no earlier refusal.
    pub fn raise_display_event(
        &mut self,
        event: &crate::DisplayEvent,
        memory: &GuestMemory,
        msrs: &SavedMsrs,
        running: &RunningThreads,
    ) -> Result<DeviceInterruptAnswer, HypercallRefusal> {
        let firmware = self.firmware.as_deref();
        let handler = crate::group::gpu::display_event::display_entry;
        let (answer, changes) = handler(event, firmware, &self.groups, memory, msrs, running)
            .inspect_err(|refusal| {
                self.refusal.get_or_insert(*refusal);
            })?;
        for change in changes {
            self.groups.apply(change);
        }
        Ok(answer)
    }

    /// Runs lv1's answer to `method`, a method of lv1's own object that a GPU
    /// channel met, and returns what the runtime applies. `memory` holds the
    /// driver info blocks and the bitmaps.
    ///
    /// # Errors
    ///
    /// Returns a [`crate::GpuSoftwareMethodError`] for a case that the model
    /// does not cover. The state does not change, and the hypervisor keeps no
    /// refusal.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when the slot of `method` holds no context.
    pub fn run_gpu_method(
        &mut self,
        method: &crate::GpuSoftwareMethod,
        memory: &GuestMemory,
        msrs: &SavedMsrs,
        running: &RunningThreads,
    ) -> Result<DeviceInterruptAnswer, crate::GpuSoftwareMethodError> {
        let input = HandlerInput {
            firmware: self.firmware.as_deref(),
            groups: &self.groups,
            storage: memory,
            caller: CallerTranslation::Refuses,
            registers: None,
            lines: &self.lines,
            identity: &self.identity,
            from_gpu: true,
        };
        let entry = crate::group::gpu::software_method::method_entry;
        let (answer, changes) = entry(method, &input, msrs, running)?;
        for change in changes {
            self.groups.apply(change);
        }
        Ok(answer)
    }

    /// The memory write of the storage request that is due at the tick of
    /// `event`, or `None` when no request is due or the due one writes
    /// nothing. `memory` holds the buffer.
    ///
    /// The write is one of these:
    /// - the sectors of a read of the disk. The source of the read's region
    ///   gives the sectors that the partition did not write;
    /// - the identification data of the declared disk;
    /// - the reply words of a controller query of the Blu-ray drive.
    ///
    /// CellGov chose to complete a request of the disk before a command of
    /// the drive that is due at the same tick.
    ///
    /// The request waits until [`Self::complete_storage_request`], which the
    /// runtime calls after the write lands.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the request's hypercall in these cases:
    /// - no source gives the sectors, and [`Self::missing_sectors`] then
    ///   tells why;
    /// - no source gives the storage bus table of the firmware, which the
    ///   identification data needs;
    /// - a register file of `memory` cannot settle the write.
    ///
    /// When the hypervisor holds no earlier refusal, it keeps this one.
    pub fn due_sector_write(
        &mut self,
        event: &crate::StorageCompletion,
        memory: &GuestMemory,
    ) -> Result<Option<Effect>, HypercallRefusal> {
        use crate::group::storage::device_read::{sector_write, transfer};
        use crate::StorageRequestKind;
        let storage = self.groups.storage();
        let Some(read) = storage.disk_request_due(event.tick) else {
            let Some(command) = storage.device_command_due(event.tick) else {
                return Ok(None);
            };
            let reply = crate::group::storage::drive::reply_write;
            return reply(event, &command, memory).inspect_err(|refusal| {
                self.refusal.get_or_insert(*refusal);
            });
        };
        let firmware = self.firmware.as_deref();
        let bytes = match read.kind {
            StorageRequestKind::Read => {
                transfer(read, firmware, &self.sectors, self.groups.storage())
                    .map_err(|missing| self.keep_missing_sectors(&read, missing))?
            }
            StorageRequestKind::Ata { .. } => crate::group::storage::disk::identification(
                &read, firmware,
            )
            .inspect_err(|refusal| {
                self.refusal.get_or_insert(*refusal);
            })?,
            StorageRequestKind::Write | StorageRequestKind::Flush => return Ok(None),
        };
        sector_write(event, read, bytes, memory)
            .map(Some)
            .inspect_err(|refusal| {
                self.refusal.get_or_insert(*refusal);
            })
    }

    /// The refusal of `request`, whose sectors have no bytes for the reason
    /// `missing`. The hypervisor keeps both when it holds no earlier refusal.
    fn keep_missing_sectors(
        &mut self,
        request: &crate::StorageRequest,
        missing: MissingSectors,
    ) -> HypercallRefusal {
        let refusal = request.refusal(unmodelled(missing.what(request.kind)));
        if self.refusal.is_none() {
            self.refusal = Some(refusal);
            self.missing_sectors = Some(missing);
        }
        refusal
    }

    /// The changes that the disk makes to the sectors of `request`, or none
    /// for a request other than a write.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the request's `storage_write` when the disk
    /// takes no sectors.
    fn sector_changes(
        &mut self,
        request: &crate::StorageRequest,
        memory: &GuestMemory,
    ) -> Result<Vec<crate::StorageChange>, HypercallRefusal> {
        use crate::group::storage::device_write::{taken_sectors, UntakenSectors};
        match request.kind {
            crate::StorageRequestKind::Write => {}
            crate::StorageRequestKind::Read
            | crate::StorageRequestKind::Flush
            | crate::StorageRequestKind::Ata { .. } => return Ok(Vec::new()),
        }
        let firmware = self.firmware.as_deref();
        taken_sectors(request, firmware, &self.sectors, memory).map_err(|untaken| match untaken {
            UntakenSectors::Missing(missing) => self.keep_missing_sectors(request, missing),
            UntakenSectors::Buffer(error) => {
                let refusal = request.refusal(error.what);
                self.refusal.get_or_insert(refusal);
                refusal
            }
        })
    }

    /// Completes the storage request of [`Self::due_sector_write`], and
    /// returns what the runtime applies. `memory` holds:
    /// - the bitmaps;
    /// - the bytes of that write;
    /// - the buffer of a disk write;
    /// - the command block of the next command of the device.
    ///
    /// The sectors of a write change before lv1's event comes. After the
    /// event, lv1 starts what waits behind the request on its device.
    ///
    /// The answer is `None`, and the state does not change, when no request
    /// is due.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the request's hypercall when the model does
    /// not cover the completion, or that of the device's next command when
    /// the model does not cover its start. The state does not change. When
    /// the hypervisor holds no earlier refusal, it keeps this one.
    pub fn complete_storage_request(
        &mut self,
        event: &crate::StorageCompletion,
        memory: &GuestMemory,
        msrs: &SavedMsrs,
        running: &RunningThreads,
    ) -> Result<Option<DeviceInterruptAnswer>, HypercallRefusal> {
        use crate::group::storage::device_read::{completion_entry, CompletionInput};
        let read = self.groups.storage().disk_request_due(event.tick);
        let written = match &read {
            Some(read) => self.sector_changes(read, memory)?,
            None => Vec::new(),
        };
        let input = CompletionInput {
            firmware: self.firmware.as_deref(),
            groups: &self.groups,
            memory,
            msrs,
            running,
        };
        let completed = match read {
            Some(read) => completion_entry(event, read, &input),
            None => match self.groups.storage().device_command_due(event.tick) {
                Some(command) => {
                    crate::group::storage::drive::command_completion(event, &command, &input)
                }
                None => return Ok(None),
            },
        };
        let (answer, changes) = completed.inspect_err(|refusal| {
            self.refusal.get_or_insert(*refusal);
        })?;
        for change in written.into_iter().map(Into::into).chain(changes) {
            self.groups.apply(change);
        }
        Ok(Some(answer))
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Hypervisor {
    /// Applies `change` to the group states, with none of the checks of
    /// the hypercall that gives it.
    ///
    /// A test uses it to build a state that a long call sequence gives.
    pub fn apply_change_unchecked(&mut self, change: crate::group::state::StateChange) {
        self.groups.apply(change);
    }
}

#[cfg(test)]
#[path = "tests/state_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/state_settle_tests.rs"]
mod settle_tests;

#[cfg(test)]
#[path = "tests/repository_log_tests.rs"]
mod repository_log_tests;

#[cfg(test)]
#[path = "tests/state_device_interrupt_tests.rs"]
mod device_interrupt_tests;

#[cfg(test)]
#[path = "tests/state_storage_write_tests.rs"]
mod storage_write_tests;
