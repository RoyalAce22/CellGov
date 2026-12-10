//! An MFC exception the host has not taken: a queued command the MFC
//! refused, which suspended its SPU's command queue.
//!
//! The MFC reports the refusal to the PPE as an interrupt, which LV2
//! turns into the SPU thread-group exception event. The interrupt class
//! depends on the refusal:
//!
//! - class 0 for a refused command or parameter;
//! - class 1 for an address that does not translate.
//!
//! An SPU thread whose group has an exception queue gets the kernel's
//! answer for the three causes a console capture reads:
//!
//! - a DMA alignment fault;
//! - a data-segment fault;
//! - a data-storage fault of a getllar, putllc or putlluc.
//!
//! The kernel stops the group's SPUs and sends the queue the exception
//! event, and the process carries on (see
//! `cellgov_lv2::host::spu_exception`). CellGov keeps the first of every
//! other exception for the host, which ends the run on it.
//!
//! [CBEA p:263 s:21.4 Table 21-3] the DMA alignment and invalid DMA command interrupts are class 0; the MFC data-segment and data-storage interrupts are class 1.

use cellgov_dma::{InvalidMfcCommand, MfcCommandError, MfcExceptionClass, RaisedMfcCommand};
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::spu::{self, MfcCmd};
use cellgov_ps3_abi::lv2::spu::event;

use super::Runtime;

/// A command the MFC refused, and the SPU it suspended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MfcException {
    /// The SPU unit whose queue suspended.
    pub unit: UnitId,
    /// The SPU thread group holding the unit, if one does.
    pub group: Option<u32>,
    /// The command and the check it failed.
    pub command: InvalidMfcCommand,
}

impl core::fmt::Display for MfcException {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let class = match self.command.error.class() {
            cellgov_dma::MfcExceptionClass::Alignment => "DMA alignment",
            cellgov_dma::MfcExceptionClass::InvalidCommand => "invalid DMA command",
            cellgov_dma::MfcExceptionClass::DataSegment => "MFC data segment",
            cellgov_dma::MfcExceptionClass::DataStorage => "MFC data storage",
        };
        let p = self.command.params;
        write!(f, "SPU unit {}", self.unit.raw())?;
        if let Some(group) = self.group {
            write!(f, " (group 0x{group:08x})")?;
        }
        write!(
            f,
            ": {class}: {} (cmd 0x{:08x} lsa 0x{:08x} eah 0x{:08x} eal 0x{:08x} size 0x{:08x} tag 0x{:08x})",
            self.command.error, self.command.word, p.lsa, p.eah, p.eal, p.size, p.tag
        )
    }
}

/// The cause and the MFC_DAR word of the exception event that the kernel
/// sends for the refused `command`, or `None` when no capture reads the
/// cause.
///
/// The `spu_rsx_label_atomic` captures read the data-storage cause only
/// for a getllar, a putllc and a putlluc on caching-inhibited storage. No
/// capture shows the event for a protection violation or a thread-window
/// miss, so CellGov keeps those refusals for the host.
fn group_exception_cause(command: InvalidMfcCommand) -> Option<(u32, u64)> {
    match command.error {
        MfcCommandError::DataSegment { ea } | MfcCommandError::ListElementCrosses4Gb { ea, .. } => {
            Some((event::EXCEPTION_MFC_SEGMENT, ea))
        }
        MfcCommandError::DataStorage { ea } if is_immediate_atomic(command.word) => {
            Some((event::EXCEPTION_MFC_STORAGE, ea))
        }
        error if error.class() == MfcExceptionClass::Alignment => {
            Some((event::EXCEPTION_DMA_ALIGNMENT, 0))
        }
        _ => None,
    }
}

/// Whether the MFC command `word` is a getllar, a putllc or a putlluc.
fn is_immediate_atomic(word: u32) -> bool {
    matches!(
        MfcCmd::new(word).opcode(),
        spu::MFC_GETLLAR | spu::MFC_PUTLLC | spu::MFC_PUTLLUC
    )
}

impl Runtime {
    /// The first MFC exception since the last take, which the host acts
    /// on after a commit.
    pub fn take_mfc_exception(&mut self) -> Option<MfcException> {
        self.mfc_exception.take()
    }

    /// The run's MFC exception as a drain would leave it: the one the
    /// queue raised, or else the first one it would raise if it drained
    /// now. Nothing in the runtime changes.
    ///
    /// A run whose units have all finished stops with commands still
    /// queued, and a refused one among them is still the run's
    /// exception. A caller that must not land the queued transfers --
    /// one comparing the run's state -- reads it here instead of
    /// draining. A refusal depends on the region layout and the
    /// thread-group table, which a completion never changes. The probe
    /// also ends where a drain ends: at a transfer whose landing a
    /// register file cannot settle. So the answer is the drain's.
    pub fn mfc_exception_at_drain(&self) -> Option<MfcException> {
        if self.mfc_exception.is_some() {
            return self.mfc_exception;
        }
        let (memory, spaces, groups) = (&self.memory, &self.spaces, self.lv2_host.thread_groups());
        let mut queue = self.dma_queue.clone();
        let due = queue
            .process_due_reaching(cellgov_time::GuestTicks::new(u64::MAX), |c, payloaded| {
                super::dma::probe_reach(memory, spaces, groups, c, payloaded)
            });
        due.raised.first().map(|raised| MfcException {
            unit: raised.issuer,
            group: self.lv2_host.live_spu_group(raised.issuer),
            command: raised.command,
        })
    }

    /// Answer a command the queue raised: the group's exception event
    /// when the kernel sends one, or else a record for the host.
    pub(super) fn raise_mfc_exception(&mut self, raised: RaisedMfcCommand) {
        if !self.send_spu_group_exception(raised) {
            self.record_mfc_exception(raised);
        }
    }

    /// Stop the group of the issuing SPU thread and send its exception
    /// queue the event, which wakes a receiver parked on it. Returns
    /// `false` and changes nothing when the issuer's group has no
    /// exception queue or no capture reads the event's cause.
    fn send_spu_group_exception(&mut self, raised: RaisedMfcCommand) -> bool {
        let Some((cause, dar)) = group_exception_cause(raised.command) else {
            return false;
        };
        let unit = raised.issuer;
        let Some((group, _)) = self.lv2_host.spu_exception_queue(unit) else {
            return false;
        };
        for member in self.lv2_host.thread_groups().live_units(group) {
            if let Err(err) = self.request_unit_stop(member) {
                self.lv2_host.log_invariant_break(
                    "runtime.spu_exception_stop_refused",
                    format_args!("group 0x{group:08x}: SPU unit {member:?} did not stop: {err:?}"),
                );
            }
        }
        let npc = self
            .registry
            .get(unit)
            .and_then(|spu| spu.stop_registers())
            .map_or(0, |stop| stop.npc);
        let Some(exception) = self
            .lv2_host
            .raise_spu_group_exception(unit, npc, cause, dar)
        else {
            return false;
        };
        if let Some((woken, response)) = exception.wake {
            self.restage_response(woken, response);
            self.resolve_sync_wakes(&[woken]);
            self.step_woke_others = true;
        }
        true
    }

    /// Record a command the queue raised. The first one stands until the
    /// host takes it.
    pub(super) fn record_mfc_exception(&mut self, raised: RaisedMfcCommand) {
        let group = self.lv2_host.live_spu_group(raised.issuer);
        self.mfc_exception.get_or_insert(MfcException {
            unit: raised.issuer,
            group,
            command: raised.command,
        });
    }
}

#[cfg(test)]
#[path = "tests/mfc_exception_at_drain_tests.rs"]
mod mfc_exception_at_drain_tests;

#[cfg(test)]
#[path = "tests/mfc_exception_hold_tests.rs"]
mod mfc_exception_hold_tests;

#[cfg(test)]
#[path = "tests/mfc_exception_cause_tests.rs"]
mod mfc_exception_cause_tests;
