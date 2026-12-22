//! The census of how the 4.93 kernel finds its controllers and reads
//! their state: the syscalls, kernel objects, host controller registers,
//! hypercalls and devices on the path from a title's pad read down to the
//! USB host controllers.
//!
//! Each row of [`CONTROLLER_PATH`] names one step and the evidence that
//! settles it ([`Evidence`]). A firmware module reads the pads through
//! the kernel's HID manager. No step above the USB host controllers of
//! devices 1 and 2 of bus 1 makes a hypercall or accesses a device
//! register. The census does not name the kernel code that fills the pad
//! table's controller slots.
//!
//! Facts: `docs/reference/facts/hw/controller_input.md`, section
//! `The controller path`.

/// What settles a row of [`CONTROLLER_PATH`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    /// CellGov's boot of the 4.93 kernel executes the step, and a model
    /// answers or refuses it.
    RunObserved,
    /// A reading of the kernel's code gives the step. The boot stops
    /// before it.
    DisassemblyRead,
    /// A capture on the reference console gives the step.
    ConsoleCapture,
    /// Only a name or a source outside the image gives the step's role.
    SourceOnly,
}

/// A USB host controller kind of the system bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostController {
    /// An EHCI controller of [`super::ehci::EHCI_CONTROLLERS`].
    Ehci,
    /// An OpenHCI companion controller of [`super::ohci::OHCI_CONTROLLERS`].
    Ohci,
}

/// One step of the controller path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStep {
    /// A syscall that a firmware module makes, with the kernel's handler.
    Syscall {
        /// The syscall number.
        number: u32,
        /// The effective address of the kernel's handler.
        handler: u64,
    },
    /// A kernel function on the path that accesses no device.
    KernelCode {
        /// The effective address of the function.
        function: u64,
    },
    /// A kernel load or store of one host controller register.
    Register {
        /// The kind of the controller.
        controller: HostController,
        /// The offset of the register from the base that the model of the
        /// controller uses: the operational base of an EHCI controller,
        /// the region base of an OpenHCI controller.
        register: u64,
        /// The effective address of the load or store instruction.
        instruction: u64,
    },
    /// The memory that a host controller reads and writes by DMA.
    Dma {
        /// The kind of the controller.
        controller: HostController,
    },
    /// An lv1 hypercall that the host controller set-up makes.
    Hypercall {
        /// The hypercall number.
        number: u64,
    },
    /// A device of the system bus that holds host controllers.
    Device {
        /// The bus id.
        bus: u64,
        /// The device id.
        device: u64,
    },
}

/// One row of the census.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerPathRow {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The step.
    pub step: PathStep,
    /// What settles the step.
    pub evidence: Evidence,
}

/// The offset of PORTSC of port 1 from the EHCI operational base.
const EHCI_PORTSC_1: u64 = super::ehci::PORTSC;

/// The offset of HcRhPortStatus of port 1 from the OpenHCI register base.
const OHCI_PORT_STATUS_1: u64 = super::ohci::HC_RH_PORT_STATUS;

/// The steps by which the 4.93 kernel finds its controllers and reads
/// their state, from the title's side down to the devices.
///
/// Facts: `docs/reference/facts/hw/controller_input.md`, sections
/// `The HID manager and the pad syscalls`, `The host controller registers`
/// and `The DMA and the devices`.
pub const CONTROLLER_PATH: &[ControllerPathRow] = &[
    // sys_hid_manager_open.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Syscall {
            number: 500,
            handler: 0x8000_0000_000C_336C,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // sys_hid_manager_read.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Syscall {
            number: 502,
            handler: 0x8000_0000_000C_3168,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // sys_pad_ldd_register_controller.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Syscall {
            number: 570,
            handler: 0x8000_0000_000C_78E8,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // sys_pad_ldd_data_insert.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Syscall {
            number: 572,
            handler: 0x8000_0000_000C_76C0,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The second registration syscall that libio calls. Only its name
    // gives its role.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Syscall {
            number: 574,
            handler: 0x8000_0000_000C_77C8,
        },
        evidence: Evidence::SourceOnly,
    },
    // The HID manager's set-up.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::KernelCode {
            function: 0x8000_0000_000C_405C,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The class object of type 1.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::KernelCode {
            function: 0x8000_0000_000E_1088,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The pad table.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::KernelCode {
            function: 0x8000_0000_0028_9C40,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The pad driver manager.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::KernelCode {
            function: 0x8000_0000_0029_55B4,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The EHCI root hub port status function's load of PORTSC. The boot
    // stops at this load: the model of PORTSC refuses it.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Register {
            controller: HostController::Ehci,
            register: EHCI_PORTSC_1,
            instruction: 0x8000_0000_0024_38DC,
        },
        evidence: Evidence::RunObserved,
    },
    // The store that enables the OpenHCI interrupts, RootHubStatusChange
    // among them.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Register {
            controller: HostController::Ohci,
            register: super::ohci::HC_INTERRUPT_ENABLE,
            instruction: 0x8000_0000_0024_ECC8,
        },
        evidence: Evidence::RunObserved,
    },
    // The interrupt handler's walk of the root ports: its load of
    // HcRhPortStatus.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Register {
            controller: HostController::Ohci,
            register: OHCI_PORT_STATUS_1,
            instruction: 0x8000_0000_0024_AD68,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The walk's store that clears the five change bits.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Register {
            controller: HostController::Ohci,
            register: OHCI_PORT_STATUS_1,
            instruction: 0x8000_0000_0024_AD6C,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The OpenHCI root hub port status function's load of HcRhPortStatus.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Register {
            controller: HostController::Ohci,
            register: OHCI_PORT_STATUS_1,
            instruction: 0x8000_0000_0024_AE18,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The HCCA and the endpoint descriptors of the periodic schedule. The
    // boot reads the schedule when the kernel starts the controller.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Dma {
            controller: HostController::Ohci,
        },
        evidence: Evidence::RunObserved,
    },
    // The periodic frame list and queue heads of an EHCI controller. The
    // boot reads them when the kernel enables the periodic schedule.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Dma {
            controller: HostController::Ehci,
        },
        evidence: Evidence::RunObserved,
    },
    // The repository nodes of bus 1 that give the devices, their regions
    // and their interrupt ids.
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Hypercall {
            number: crate::lv1::call::READ_REPOSITORY_NODE,
        },
        evidence: Evidence::RunObserved,
    },
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Hypercall {
            number: crate::lv1::call::OPEN_DEVICE,
        },
        evidence: Evidence::RunObserved,
    },
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Hypercall {
            number: crate::lv1::call::MAP_DEVICE_MMIO_REGION,
        },
        evidence: Evidence::RunObserved,
    },
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Hypercall {
            number: crate::lv1::call::ALLOCATE_DEVICE_DMA_REGION,
        },
        evidence: Evidence::RunObserved,
    },
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Hypercall {
            number: crate::lv1::call::MAP_DEVICE_DMA_REGION,
        },
        evidence: Evidence::RunObserved,
    },
    // The outlets of the device interrupts, from
    // [`crate::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS`].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Hypercall {
            number: crate::lv1::call::CONSTRUCT_IO_IRQ_OUTLET,
        },
        evidence: Evidence::ConsoleCapture,
    },
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Device { bus: 1, device: 1 },
        evidence: Evidence::RunObserved,
    },
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Device { bus: 1, device: 2 },
        evidence: Evidence::RunObserved,
    },
];

#[cfg(test)]
#[path = "tests/controller_input_tests.rs"]
mod tests;
