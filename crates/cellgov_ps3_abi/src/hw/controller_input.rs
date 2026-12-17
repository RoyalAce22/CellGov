//! The census of how the 4.93 kernel finds its controllers and reads
//! their state: the syscalls, kernel objects, host controller registers,
//! hypercalls and devices on the path from a title's pad read down to the
//! USB host controllers.
//!
//! Each row of [`CONTROLLER_PATH`] names one step and the evidence that
//! settles it ([`Evidence`]). The path has these layers, from the top:
//! - A firmware module reads the pads through the kernel's HID manager:
//!   `sys/external/libio.sprx` calls syscalls 500 and 502, and no syscall
//!   of the USB driver interface (530 to 559). The LV2 caller census
//!   (`docs/reference/lv2/tables/caller.tsv`) gives these callers.
//! - The HID manager keeps one class object for each device type, and the
//!   pad class reads a table of 16 controller slots. A module can also
//!   register a controller and insert its data with syscalls 570 to 575.
//! - Below the kernel, the only devices that carry controller state are
//!   the USB host controllers of devices 1 and 2 of bus 1: one EHCI and
//!   one OpenHCI register region each, their DMA windows and their
//!   device interrupts.
//!
//! No step above the host controllers makes a hypercall or accesses a
//! device register: the HID manager, the pad table and the pad driver
//! syscalls hold no `sc` instruction
//! [OFW-4.93 lv2_kernel a:0x80000000000C3080-0x80000000000C5100]
//! [OFW-4.93 lv2_kernel a:0x80000000000C7000-0x80000000000C7A00]
//! [OFW-4.93 lv2_kernel a:0x8000000000286000-0x8000000000296400].
//!
//! The census does not name the kernel code that fills the pad table's
//! controller slots. The code reaches the slots only through indirect
//! calls.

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
/// The rows are in the order of the layers of the module documentation.
pub const CONTROLLER_PATH: &[ControllerPathRow] = &[
    // sys_hid_manager_open. The open of a port calls the open method of
    // the type's class object and allocates the port's 128-byte buffer
    // [OFW-4.93 lv2_kernel a:0x800000000028883C-0x80000000002888BC].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Syscall {
            number: 500,
            handler: 0x8000_0000_000C_336C,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // sys_hid_manager_read. The handle holds the device type in bits 15:8
    // (1 to 3) and the port in bits 7:0 (0 to 0x3F)
    // [OFW-4.93 lv2_kernel a:0x8000000000288DCC-0x8000000000288DF0]. The
    // read zeroes the port's 128-byte buffer before the class object
    // fills it [OFW-4.93 lv2_kernel a:0x8000000000288E64-0x8000000000288E80],
    // calls the method of the class object that the package id selects
    // [OFW-4.93 lv2_kernel a:0x8000000000288E84-0x8000000000288F8C], and
    // copies the buffer out
    // [OFW-4.93 lv2_kernel a:0x80000000000C31CC-0x80000000000C31F0].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Syscall {
            number: 502,
            handler: 0x8000_0000_000C_3168,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // sys_pad_ldd_register_controller. The handler calls the pad driver
    // manager [OFW-4.93 lv2_kernel a:0x80000000000C7988].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Syscall {
            number: 570,
            handler: 0x8000_0000_000C_78E8,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // sys_pad_ldd_data_insert. The handler copies 132 bytes in from the
    // caller [OFW-4.93 lv2_kernel a:0x80000000000C76F0-0x80000000000C7704]
    // and gives them to the pad driver manager
    // [OFW-4.93 lv2_kernel a:0x80000000000C7740-0x80000000000C7748].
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
    // The HID manager's set-up, called by the kernel's boot
    // [OFW-4.93 lv2_kernel a:0x80000000002337E8]. It registers three class
    // objects [OFW-4.93 lv2_kernel a:0x80000000000C40B0]
    // [OFW-4.93 lv2_kernel a:0x80000000000C40E0]
    // [OFW-4.93 lv2_kernel a:0x80000000000C4120], with the types 2, 3 and 1
    // [OFW-4.93 lv2_kernel a:0x80000000000D62B8]
    // [OFW-4.93 lv2_kernel a:0x80000000000D8064]
    // [OFW-4.93 lv2_kernel a:0x80000000000E0B44-0x80000000000E0B50]. The
    // registration puts each object in the slot of its type
    // [OFW-4.93 lv2_kernel a:0x8000000000288378-0x8000000000288394].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::KernelCode {
            function: 0x8000_0000_000C_405C,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The class object of type 1. Its methods call the pad table
    // [OFW-4.93 lv2_kernel a:0x80000000000E0BD4].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::KernelCode {
            function: 0x8000_0000_000E_1088,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The pad table: one object of 264 bytes
    // [OFW-4.93 lv2_kernel a:0x8000000000289C60] with 16 controller slots
    // from offset 96 [OFW-4.93 lv2_kernel a:0x8000000000289B88-0x8000000000289BE8].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::KernelCode {
            function: 0x8000_0000_0028_9C40,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The pad driver manager: one object of 192 bytes
    // [OFW-4.93 lv2_kernel a:0x80000000002955D0]. A data insert
    // queues the bytes at offset 344 of the controller's record
    // [OFW-4.93 lv2_kernel a:0x8000000000295B8C-0x8000000000295BA0].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::KernelCode {
            function: 0x8000_0000_0029_55B4,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The root hub port status of an EHCI controller: the function at
    // [OFW-4.93 lv2_kernel a:0x8000000000243898], the entry that its
    // function descriptor gives [OFW-4.93 lv2_kernel a:0x800000000033B968],
    // loads PORTSC once and builds the port status.
    // The boot stops at this load: the model of PORTSC refuses it.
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
    // The interrupt handler's walk of the root ports. It takes the
    // register base from offset 136 of the controller's record
    // [OFW-4.93 lv2_kernel a:0x800000000024AD4C] and loads the port's
    // HcRhPortStatus [OFW-4.93 lv2_kernel a:0x800000000024AD68].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Register {
            controller: HostController::Ohci,
            register: OHCI_PORT_STATUS_1,
            instruction: 0x8000_0000_0024_AD68,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The walk's store of 0x001F0000, which clears the five change bits
    // [OFW-4.93 lv2_kernel a:0x800000000024AD64-0x800000000024AD6C]. On
    // ConnectStatusChange (bit 16) the walk calls the connect handling
    // [OFW-4.93 lv2_kernel a:0x800000000024AD70-0x800000000024AD7C].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Register {
            controller: HostController::Ohci,
            register: OHCI_PORT_STATUS_1,
            instruction: 0x8000_0000_0024_AD6C,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The root hub port status of an OpenHCI controller: the function at
    // [OFW-4.93 lv2_kernel a:0x800000000024ADE4], the entry that its
    // function descriptor gives [OFW-4.93 lv2_kernel a:0x800000000033BFB0],
    // returns bits 15:0 of HcRhPortStatus as the port status and bits
    // 31:16 as the port change
    // [OFW-4.93 lv2_kernel a:0x800000000024AE2C-0x800000000024AE34].
    ControllerPathRow {
        firmware: "4.93",
        step: PathStep::Register {
            controller: HostController::Ohci,
            register: OHCI_PORT_STATUS_1,
            instruction: 0x8000_0000_0024_AE18,
        },
        evidence: Evidence::DisassemblyRead,
    },
    // The HCCA and the endpoint descriptors of the periodic schedule. A
    // controller delivers an interrupt transfer, such as a pad report,
    // through them. The boot reads the schedule when the kernel starts
    // the controller.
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
    // [`crate::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS`]. At the XMB
    // the EHCI interrupt of each device and the OpenHCI interrupt of
    // device 1 hold an outlet. The OpenHCI interrupt of device 2 holds
    // none.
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
