//! The calls of the guest, for the log.
//!
//! Each record comes from the point that gives `cellgov_trace` the same call,
//! in every mode. No guest state depends on a record.

use std::collections::BTreeMap;

use cellgov_diag::{Gap, Outcome, System};
use cellgov_event::UnitId;
use cellgov_mem::{GuestMemory, ProvisionalRead};
use cellgov_trace::TraceRecord;

use super::types::RuntimeMode;
use super::Runtime;

/// The number of a call, with the kind of the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CallNumber {
    /// A system call that CellGov's LV2 answers, from r11.
    System(u64),
    /// A hypercall that CellGov's hypervisor answers, from r11.
    Hypercall(u64),
}

/// One call, as the step that answered it left it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallRecord {
    /// The call.
    pub number: CallNumber,
    /// The caller.
    pub unit: UnitId,
    /// The PPE hardware thread of the caller of a hypercall.
    pub thread: Option<u8>,
    /// Whether the caller of a hypercall is in problem state.
    pub problem_state: bool,
    /// The count of steps up to the end of the step that made the call.
    pub step: u64,
    /// r3 to r10.
    pub args: [u64; 8],
    /// The address of the `sc`.
    pub pc: Option<u64>,
    /// What CellGov did with the call.
    pub outcome: Outcome,
    /// Whether the call is the first one of its [`GapSite`]. False for a
    /// handled call.
    pub first_at_site: bool,
    /// r3 of the return, or `None` when the step gave the caller no return.
    pub result: Option<u64>,
}

/// The return of a system call that an earlier step made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallReturn {
    /// The call.
    pub number: CallNumber,
    /// The caller.
    pub unit: UnitId,
    /// The address of the `sc`.
    pub pc: Option<u64>,
    /// The [`CallRecord::step`] of the call.
    pub made_at: u64,
    /// r3 of the return.
    pub result: u64,
}

/// A read of a reserved region, which returned zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservedRead {
    /// The unit whose step made the read.
    pub unit: UnitId,
    /// The count of steps up to the end of that step.
    pub step: u64,
    /// The address, the length, and the number of reads.
    pub read: ProvisionalRead,
    /// The part that would give the value.
    pub gap: Gap,
    /// Whether the read is the first one with this gap.
    pub first: bool,
}

/// One thing that the guest asked of CellGov.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallEvent {
    /// The guest made a call.
    Made(CallRecord),
    /// A blocked system call returned. A call that waited at a snapshot has no
    /// such event after the restore.
    Returned(CallReturn),
    /// The guest read a reserved region.
    ReservedRead(ReservedRead),
}

/// A place in the guest that met a gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GapSite {
    /// The part that CellGov lacks.
    pub gap: Gap,
    /// The call, or `None` for a read of a reserved region.
    pub number: Option<CallNumber>,
    /// The address of the `sc`.
    pub pc: Option<u64>,
}

/// What the call records of one run need from its earlier steps.
#[derive(Debug, Clone, Default)]
pub(super) struct CallTally {
    /// The system calls that did not return yet.
    open: BTreeMap<UnitId, CallRecord>,
    /// How often the guest came to each site.
    sites: BTreeMap<GapSite, u64>,
}

impl CallTally {
    pub(super) fn clear(&mut self) {
        let Self { open, sites } = self;
        open.clear();
        sites.clear();
    }

    /// Counts `hits` at `site`. Returns whether they are the first ones.
    fn count(&mut self, site: GapSite, hits: u64) -> bool {
        let count = self.sites.entry(site).or_default();
        let first = *count == 0;
        *count = count.saturating_add(hits);
        first
    }
}

/// A system call that the trace holds and LV2 did not answer yet.
///
/// [`Runtime::note_system_call`] takes it with the outcome.
#[derive(Debug)]
#[must_use]
pub(super) struct EnteredCall {
    unit: UnitId,
    number: u64,
    args: [u64; 8],
    pc: Option<u64>,
}

impl Runtime {
    /// Each site where the guest met a gap, with the number of times.
    ///
    /// A snapshot restore clears the sites.
    pub fn gap_sites(&self) -> impl Iterator<Item = (&GapSite, u64)> {
        self.calls.sites.iter().map(|(site, &count)| (site, count))
    }

    /// Traces the entry of a system call.
    pub(super) fn enter_system_call(
        &mut self,
        unit: UnitId,
        number: u64,
        args: [u64; 8],
        pc: Option<u64>,
        disposition: cellgov_trace::TracedSyscallDisposition,
    ) -> EnteredCall {
        if self.mode != RuntimeMode::FaultDriven {
            self.trace.record(&TraceRecord::SyscallEntered {
                unit,
                num: number,
                args,
                disposition,
            });
        }
        EnteredCall {
            unit,
            number,
            args,
            pc,
        }
    }

    /// Records `call`, whose answer has the outcome `outcome`.
    pub(super) fn note_system_call(&mut self, call: EnteredCall, outcome: Outcome) {
        let EnteredCall {
            unit,
            number,
            args,
            pc,
        } = call;
        self.note_call(CallRecord {
            number: CallNumber::System(number),
            unit,
            thread: None,
            problem_state: false,
            step: self.steps_taken as u64,
            args,
            pc,
            outcome,
            first_at_site: false,
            result: None,
        });
    }

    /// Records `call`, and sets its [`CallRecord::first_at_site`].
    pub(super) fn note_call(&mut self, mut call: CallRecord) {
        if let Some(gap) = call.outcome.gap() {
            let site = GapSite {
                gap,
                number: Some(call.number),
                pc: call.pc,
            };
            call.first_at_site = self.calls.count(site, 1);
        }
        self.observations.calls.push(CallEvent::Made(call));
    }

    /// Makes the system call of `unit` in the last step a stub for `gap`, when
    /// LV2 handled the call and the runtime then gives its own result.
    ///
    /// Call this before the return of the call.
    pub(super) fn assume_system_call(&mut self, unit: UnitId, gap: Gap) {
        let mut events = self.observations.calls.iter_mut();
        let made = events.find_map(|event| match event {
            CallEvent::Made(call) if is_open_call_of(call, unit) => Some(call),
            _ => None,
        });
        if let Some(call) = made.filter(|call| call.outcome == Outcome::Handled) {
            call.outcome = Outcome::Stubbed(gap);
            let site = GapSite {
                gap,
                number: Some(call.number),
                pc: call.pc,
            };
            call.first_at_site = self.calls.count(site, 1);
        }
    }

    /// Records that the system call of `unit` returns `result`.
    pub(super) fn note_system_call_return(&mut self, unit: UnitId, result: u64) {
        let mut events = self.observations.calls.iter_mut();
        let made = events.find_map(|event| match event {
            CallEvent::Made(call) if is_open_call_of(call, unit) => Some(call),
            _ => None,
        });
        if let Some(call) = made {
            call.result = Some(result);
        } else if let Some(call) = self.calls.open.remove(&unit) {
            self.observations
                .calls
                .push(CallEvent::Returned(CallReturn {
                    number: call.number,
                    unit,
                    pc: call.pc,
                    made_at: call.step,
                    result,
                }));
        }
    }

    /// Records that the hypercall of the last event returns `result`.
    pub(super) fn note_hypercall_return(&mut self, result: u64) {
        debug_assert!(
            self.observations.calls.last().is_none_or(|event| {
                matches!(event, CallEvent::Made(call)
                    if call.result.is_none() && matches!(call.number, CallNumber::Hypercall(_)))
            }),
            "an event came between a hypercall and its return, so the result has no call"
        );
        if let Some(CallEvent::Made(call)) = self.observations.calls.last_mut() {
            call.result = Some(result);
        }
    }

    /// Records `read`, which the last step of `unit` made.
    pub(super) fn note_reserved_read(&mut self, unit: UnitId, read: ProvisionalRead, gap: Gap) {
        let site = GapSite {
            gap,
            number: None,
            pc: None,
        };
        let first = self.calls.count(site, read.hits.into());
        self.observations
            .calls
            .push(CallEvent::ReservedRead(ReservedRead {
                unit,
                step: self.steps_taken as u64,
                read,
                gap,
                first,
            }));
    }

    /// Keeps the system calls of the last step that did not return, for their
    /// return in a later step.
    pub(super) fn keep_open_calls(&mut self) {
        for event in &self.observations.calls {
            match event {
                CallEvent::Made(call) if is_open_call_of(call, call.unit) => {
                    self.calls.open.insert(call.unit, *call);
                }
                _ => {}
            }
        }
    }
}

/// Whether `call` is a system call of `unit` that did not return yet.
fn is_open_call_of(call: &CallRecord, unit: UnitId) -> bool {
    call.unit == unit && call.result.is_none() && matches!(call.number, CallNumber::System(_))
}

/// The part that would give the value of a reserved read at `read` in
/// `memory`.
pub(super) fn reserved_gap(memory: &GuestMemory, read: &ProvisionalRead) -> Gap {
    const RSX: Gap = Gap::not_modelled(System::Gpu, "the memory and the registers of the RSX");
    const SPU: Gap = Gap::not_modelled(
        System::Spu,
        "the registers of a Raw SPU that LV2 did not make",
    );
    let region = memory.containing_region(read.addr, read.len.into());
    if region.is_some_and(|region| region.label().starts_with("rsx")) {
        RSX
    } else {
        SPU
    }
}

#[cfg(test)]
#[path = "tests/calls_tests.rs"]
mod tests;
