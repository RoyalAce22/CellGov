//! The partition's object table, from which lv1 gives each new event
//! receive port, irq outlet and logical SPE its id.
//!
//! lv1 gives a new object the lowest free id of the table
//! [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C]. Console captures give the id of
//! each port, outlet and SPE call of the GameOS kernel's boot. A captured
//! id is lv1's answer only while each lower id is held. So hypercalls 18,
//! 57 and 120 and the virtual UART irq configure check the captured id
//! here.

use cellgov_ps3_abi::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS;

use super::event_port::EventReceivePortState;
use crate::group::spe::LogicalSpeState;

/// The objects of the partition's object table that the hypervisor holds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ObjectTable<'a> {
    /// The event receive ports and the irq outlets.
    pub ports: &'a EventReceivePortState,
    /// The logical SPEs.
    pub spes: &'a LogicalSpeState,
}

/// Why a captured object id is not lv1's answer to a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CapturedIdRefusal {
    /// No source gives the ids that are held before the kernel's first
    /// port call at the firmware.
    NoHeldIdSource,
    /// A port, an irq outlet or a logical SPE of the hypervisor holds the
    /// id.
    Held,
    /// An id below the captured id is free, so lv1 would give the call
    /// that lower id.
    LowerFree,
}

impl ObjectTable<'_> {
    /// Whether a port, an irq outlet or a logical SPE of the hypervisor
    /// holds the id `id`.
    pub(crate) fn holds(&self, id: u64) -> bool {
        self.ports.port(id).is_some()
            || self.ports.outlet(id).is_some()
            || self.spes.spe(id).is_some()
    }

    /// `Ok` when lv1 gives a new object the captured id `id` at the
    /// firmware version `firmware`.
    ///
    /// An id is free when all of these are true:
    /// - it is at or above the id of the kernel's first port call;
    /// - no port, irq outlet or logical SPE of the hypervisor holds it;
    /// - the source does not name it as held by an object that CellGov
    ///   does not construct.
    pub(crate) fn check_captured(&self, firmware: &str, id: u64) -> Result<(), CapturedIdRefusal> {
        let Some(source) = GAME_OS_IO_IRQ_OUTLETS
            .iter()
            .find(|source| source.firmware == firmware)
        else {
            return Err(CapturedIdRefusal::NoHeldIdSource);
        };
        if self.holds(id) {
            return Err(CapturedIdRefusal::Held);
        }
        let free = |lower: u64| !self.holds(lower) && !source.unnamed_held_ids.contains(&lower);
        if (source.first_object_id..id).any(free) {
            return Err(CapturedIdRefusal::LowerFree);
        }
        Ok(())
    }
}

#[cfg(any(test, feature = "test-support"))]
impl crate::Hypervisor {
    /// Holds each object below `id` that the 4.93 kernel's boot port
    /// calls, logical SPE call and virtual UART call construct, with none
    /// of the checks of those calls.
    ///
    /// A test uses it to make a call out of the boot's order take its
    /// captured id. It holds no outlet of hypercall 120. The region
    /// counter keeps its value and the virtual UART gets no interrupt
    /// configuration.
    pub fn hold_boot_objects_below(&mut self, id: u64) {
        use cellgov_ps3_abi::lv1::event_port::game_os_port_calls;
        use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;
        use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;

        use super::event_port::EventReceivePort;
        use super::InterruptChange;
        use crate::group::spe::{LogicalSpe, SpeChange};

        let ports = game_os_port_calls("4.93").expect("the 4.93 port calls");
        for port in ports.iter().filter(|port| port.id < id) {
            let change = InterruptChange::PortConstructed(EventReceivePort::new(port.id));
            self.apply_change_unchecked(change.into());
        }
        let spe = GAME_OS_SPE_CALLS[0].calls[0];
        let uart = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
        for outlet in spe.outlets.into_iter().chain([uart]).filter(|&o| o < id) {
            let change = InterruptChange::OutletConstructed(EventReceivePort::new(outlet));
            self.apply_change_unchecked(change.into());
        }
        if spe.id < id {
            let change = SpeChange::Constructed(LogicalSpe {
                id: spe.id,
                spe_type: spe.spe_type,
                vas_id: 2,
                area: 0x0000_4c00_0028_0000,
                shadow: 0x0000_3000_0000_6000,
                shadow_real: 0x1100_0000,
            });
            self.apply_change_unchecked(change.into());
        }
    }
}

#[cfg(test)]
#[path = "tests/object_table_support.rs"]
pub(crate) mod support;

#[cfg(test)]
#[path = "tests/object_table_tests.rs"]
mod tests;
