use std::sync::OnceLock;

use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;

use super::ObjectTable;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::spe::LogicalSpeState;
use crate::Hypervisor;

/// The ports, irq outlets and logical SPEs of a test state.
#[derive(Debug, Clone, Default)]
pub(crate) struct BootObjects {
    /// The event receive ports and the irq outlets.
    pub ports: EventReceivePortState,
    /// The logical SPEs.
    pub spes: LogicalSpeState,
}

impl BootObjects {
    /// The object table of these objects.
    pub(crate) fn table(&self) -> ObjectTable<'_> {
        ObjectTable {
            ports: &self.ports,
            spes: &self.spes,
        }
    }
}

/// Each port, irq outlet and logical SPE of the 4.93 kernel's boot whose
/// captured id is below `id`; see [`Hypervisor::hold_boot_objects_below`].
pub(crate) fn boot_objects_below(id: u64) -> BootObjects {
    let mut hv = Hypervisor::new();
    hv.hold_boot_objects_below(id);
    BootObjects {
        ports: hv.groups().interrupt().ports().clone(),
        spes: hv.groups().spe().spes().clone(),
    }
}

/// The object table of `ports` with no logical SPE.
pub(crate) fn ports_only(ports: &EventReceivePortState) -> ObjectTable<'_> {
    static NO_SPES: OnceLock<LogicalSpeState> = OnceLock::new();
    ObjectTable {
        ports,
        spes: NO_SPES.get_or_init(LogicalSpeState::default),
    }
}

/// The object table of the 4.93 boot objects whose ids are below the
/// virtual UART call's captured outlet id.
pub(crate) fn boot_table_before_uart() -> ObjectTable<'static> {
    static OBJECTS: OnceLock<BootObjects> = OnceLock::new();
    OBJECTS
        .get_or_init(|| boot_objects_below(GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet))
        .table()
}
