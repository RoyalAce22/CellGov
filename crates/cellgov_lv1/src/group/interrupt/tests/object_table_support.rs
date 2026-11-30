use std::sync::OnceLock;

use cellgov_ps3_abi::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS;
use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;

use super::ObjectTable;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::spe::LogicalSpeState;
use crate::Hypervisor;

/// The ports, irq outlets, logical SPEs and address spaces of a test
/// state.
#[derive(Debug, Clone, Default)]
pub(crate) struct BootObjects {
    /// The event receive ports and the irq outlets.
    pub ports: EventReceivePortState,
    /// The logical SPEs.
    pub spes: LogicalSpeState,
    /// The virtual address spaces.
    pub spaces: AddressSpaceState,
}

impl BootObjects {
    /// The object table of these objects.
    pub(crate) fn table(&self) -> ObjectTable<'_> {
        ObjectTable {
            ports: &self.ports,
            spes: &self.spes,
            spaces: &self.spaces,
        }
    }
}

/// Each object of the 4.93 kernel's boot whose captured id is below
/// `id`; see [`Hypervisor::hold_boot_objects_below`].
pub(crate) fn boot_objects_below(id: u64) -> BootObjects {
    let mut hv = Hypervisor::new();
    hv.hold_boot_objects_below(id);
    BootObjects {
        ports: hv.groups().interrupt().ports().clone(),
        spes: hv.groups().spe().spes().clone(),
        spaces: hv.groups().memory().spaces().clone(),
    }
}

/// The object table of `ports` and the 4.93 kernel's boot address space,
/// with no logical SPE.
///
/// The kernel's boot constructs the address space before its first port
/// call.
pub(crate) fn boot_space_and_ports(ports: &EventReceivePortState) -> ObjectTable<'_> {
    static NO_SPES: OnceLock<LogicalSpeState> = OnceLock::new();
    static BOOT_SPACE: OnceLock<AddressSpaceState> = OnceLock::new();
    ObjectTable {
        ports,
        spes: NO_SPES.get_or_init(LogicalSpeState::default),
        spaces: BOOT_SPACE.get_or_init(|| boot_objects_below(first_port_id()).spaces),
    }
}

/// The object table of `spes`, with no port, irq outlet or address space.
pub(crate) fn only_spes(spes: &LogicalSpeState) -> ObjectTable<'_> {
    static NO_PORTS: OnceLock<EventReceivePortState> = OnceLock::new();
    static NO_SPACES: OnceLock<AddressSpaceState> = OnceLock::new();
    ObjectTable {
        ports: NO_PORTS.get_or_init(EventReceivePortState::default),
        spes,
        spaces: NO_SPACES.get_or_init(AddressSpaceState::default),
    }
}

/// The id that lv1 gave the 4.93 kernel's first port call. The boot
/// address space is the only object of the boot below it.
pub(crate) fn first_port_id() -> u64 {
    GAME_OS_IO_IRQ_OUTLETS[0].first_object_id
}

/// The object table of the 4.93 boot objects whose ids are below the
/// virtual UART call's captured outlet id.
pub(crate) fn boot_table_before_uart() -> ObjectTable<'static> {
    static OBJECTS: OnceLock<BootObjects> = OnceLock::new();
    OBJECTS
        .get_or_init(|| boot_objects_below(GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet))
        .table()
}
