//! The partition's object table, from which lv1 gives each new event
//! receive port, irq outlet, logical SPE and virtual address space its id.
//!
//! lv1 gives a new object the lowest free id of the table
//! [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C]. Console captures give the id of
//! each port, outlet and SPE call of the GameOS kernel's boot. A captured
//! id is lv1's answer only while each lower id is held. So hypercalls 18,
//! 57 and 120 and the virtual UART irq configure check the captured id
//! here.

use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;

use super::event_port::EventReceivePortState;
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::spe::{LogicalSpe, LogicalSpeState};

/// The objects of the partition's object table that the hypervisor holds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ObjectTable<'a> {
    /// The event receive ports and the irq outlets.
    pub ports: &'a EventReceivePortState,
    /// The logical SPEs.
    pub spes: &'a LogicalSpeState,
    /// The virtual address spaces. lv1 takes each vas id from the same
    /// table [OFW-4.93 lv1 a:0x2CC6EC].
    pub spaces: &'a AddressSpaceState,
}

/// Why a captured object id is not lv1's answer to a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CapturedIdRefusal {
    /// No source gives the ids that are held before the kernel's first
    /// port call at the firmware, or the boot vas id among them.
    NoHeldIdSource,
    /// A port, an irq outlet, a logical SPE or an address space of the
    /// hypervisor holds the id.
    Held,
    /// An id below the captured id is free, so lv1 would give the call
    /// that lower id.
    LowerFree,
    /// A destruct call released the captured id or an id below it. lv1
    /// frees a released id at a time that CellGov does not know.
    Released,
}

/// The object that the partition's object table holds at an id, of the
/// objects that CellGov knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeldObject<'a> {
    /// An event receive port of the hypervisor.
    Port,
    /// An irq outlet of the hypervisor.
    Outlet,
    /// A logical SPE of the hypervisor.
    Spe(&'a LogicalSpe),
    /// A virtual address space of the hypervisor.
    AddressSpace,
    /// The logical PPE of the partition, whose id the firmware's source
    /// gives.
    LogicalPpe,
    /// A destruct call released the id. lv1 frees a released id at a time
    /// that CellGov does not know.
    Released,
}

impl<'a> ObjectTable<'a> {
    /// The object that the table holds at the id `id` at the firmware
    /// version `firmware`, or `None` when CellGov knows no object there.
    ///
    /// `None` does not mean that the id is free: the table also holds
    /// objects that the hypervisor does not keep.
    pub(crate) fn held(&self, firmware: &str, id: u64) -> Option<HeldObject<'a>> {
        if let Some(spe) = self.spes.spe(id) {
            Some(HeldObject::Spe(spe))
        } else if self.ports.port(id).is_some() {
            Some(HeldObject::Port)
        } else if self.ports.outlet(id).is_some() {
            Some(HeldObject::Outlet)
        } else if self.spaces.space(id).is_some() {
            Some(HeldObject::AddressSpace)
        } else if game_os_logical_ppe_id(firmware) == Some(id) {
            Some(HeldObject::LogicalPpe)
        } else if self.ports.is_released(id) {
            Some(HeldObject::Released)
        } else {
            None
        }
    }
}

impl ObjectTable<'_> {
    /// Whether a port, an irq outlet, a logical SPE or an address space of
    /// the hypervisor holds the id `id`.
    pub(crate) fn holds(&self, id: u64) -> bool {
        self.ports.port(id).is_some()
            || self.ports.outlet(id).is_some()
            || self.spes.spe(id).is_some()
            || self.spaces.space(id).is_some()
    }

    /// `Ok` when lv1 gives a new object the captured id `id` at the
    /// firmware version `firmware`.
    ///
    /// A lower id is free when all of these are true:
    /// - no port, irq outlet, logical SPE or address space of the
    ///   hypervisor holds it;
    /// - it is the boot vas id, or it is at or above the id of the
    ///   kernel's first port call;
    /// - the source does not name it as held by an object that CellGov
    ///   does not construct.
    ///
    /// The ids below the first port call's id other than the boot vas id
    /// are held by objects that CellGov does not construct. A released id
    /// at or below `id` is neither held nor free, so it gives
    /// [`CapturedIdRefusal::Released`].
    pub(crate) fn check_captured(&self, firmware: &str, id: u64) -> Result<(), CapturedIdRefusal> {
        let source = GAME_OS_IO_IRQ_OUTLETS
            .iter()
            .find(|source| source.firmware == firmware);
        let (Some(source), Some(boot_vas_id)) = (source, game_os_boot_vas_id(firmware)) else {
            return Err(CapturedIdRefusal::NoHeldIdSource);
        };
        if self.holds(id) {
            return Err(CapturedIdRefusal::Held);
        }
        if self.ports.released().range(..=id).next().is_some() {
            return Err(CapturedIdRefusal::Released);
        }
        let unnamed = |lower: u64| {
            (lower < source.first_object_id && lower != boot_vas_id)
                || source.unnamed_held_ids.contains(&lower)
        };
        if (0..id).any(|lower| !self.holds(lower) && !unnamed(lower)) {
            return Err(CapturedIdRefusal::LowerFree);
        }
        Ok(())
    }
}

#[cfg(any(test, feature = "test-support"))]
impl crate::Hypervisor {
    /// Holds each object below `id` that the 4.93 kernel's boot address
    /// space call, port calls, logical SPE call and virtual UART call
    /// construct, with none of the checks of those calls.
    ///
    /// A test uses it to make a call out of the boot's order take its
    /// captured id. It holds no outlet of hypercall 120. The region
    /// counter keeps its value, the address space is not selected, and
    /// the virtual UART gets no interrupt configuration.
    pub fn hold_boot_objects_below(&mut self, id: u64) {
        use cellgov_ps3_abi::lv1::event_port::game_os_port_calls;
        use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;
        use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;

        use super::event_port::EventReceivePort;
        use super::InterruptChange;
        use crate::group::spe::{LogicalSpe, SpeChange};

        if game_os_boot_vas_id("4.93").is_some_and(|vas_id| vas_id < id) {
            self.hold_boot_address_space();
        }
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

    /// Holds the 4.93 kernel's boot address space with its captured vas
    /// id, with none of the checks of its call, unless the hypervisor
    /// already holds it.
    ///
    /// The kernel's boot constructs it before its first port call. A test
    /// that sends the boot's port calls holds it first. The address space
    /// is not selected.
    pub fn hold_boot_address_space(&mut self) {
        use crate::group::memory::address_space::{kernel_boot_space, AddressSpaceChange};

        let vas_id = game_os_boot_vas_id("4.93").expect("the 4.93 boot vas id");
        if self.groups().memory().spaces().space(vas_id).is_none() {
            let change = AddressSpaceChange::Constructed(kernel_boot_space(vas_id));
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

#[cfg(test)]
#[path = "tests/object_table_boot_vas_tests.rs"]
mod boot_vas_tests;

#[cfg(test)]
#[path = "tests/object_table_held_tests.rs"]
mod held_tests;
