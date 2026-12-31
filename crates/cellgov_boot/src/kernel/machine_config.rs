//! The configuration of the machine that a kernel run declares, where no
//! source gives the state of the hardware.
//!
//! The rules of the EHCI and OpenHCI register files read this record. A
//! rule reads only its own part, so a change of the record changes what
//! the rule accepts. No capture gives these states.

/// The state that the run declares for each port of a USB root hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PortState {
    pub(super) device_attached: bool,
    pub(super) over_current: bool,
}

impl PortState {
    /// Whether the port has no device and no over-current. No status of
    /// such a port changes.
    pub(super) const fn is_idle(self) -> bool {
        !self.device_attached && !self.over_current
    }
}

/// The configuration of the machine that the run declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MachineConfiguration {
    /// The state of each USB root port. The port routing logic gives each
    /// port to its EHCI controller or to a companion controller, so both
    /// controllers see this one state.
    ///
    /// [EHCI p:55 s:4.2.1] The port routing logic connects each port to the EHCI controller or to a companion controller.
    pub(super) ports: PortState,
    /// Whether an unrecoverable error can be pending in a companion
    /// controller, or occur in it, before the kernel's software reset.
    pub(super) companion_error_before_reset: bool,
}

/// The configuration of the machine in each kernel run:
/// - each port of each controller has no device attached and no
///   over-current;
/// - no unrecoverable error is pending in a companion controller, or
///   occurs in it, before the kernel's software reset. A controller that
///   faulted in an earlier session is outside this configuration.
///
/// No source gives the second state. CellGov chose it as the most likely one:
///
/// [OHCI p:114 s:7.1.4] UE has the reset value 0b. HC sets it when it detects a system error not related to USB.
///
/// Facts: `topic:hw.ohci.interrupt_handler`.
pub(super) const MACHINE: MachineConfiguration = MachineConfiguration {
    ports: IDLE_PORT,
    companion_error_before_reset: false,
};

/// A port with no device attached and no over-current.
const IDLE_PORT: PortState = PortState {
    device_attached: false,
    over_current: false,
};
