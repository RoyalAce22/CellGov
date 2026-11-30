//! The registers of the OpenHCI companion controllers of the system bus,
//! and the accesses to them that the 4.93 kernel makes when it halts and
//! sets up a controller.
//!
//! The MMIO region at slot 1 of devices 1 and 2 of bus 1 is the register
//! space of an OpenHCI host controller:
//! - lv1's repository gives each such region the region type
//!   [`OHCI_REGION_TYPE`] ([`crate::lv1::repository::BUS_CAPTURE`]).
//!   Linux `arch/powerpc/platforms/ps3/platform.h` names that type
//!   `PS3_REG_TYPE_SB_OHCI`.
//! - The kernel stores to the offsets of HcInterruptDisable,
//!   HcCommandStatus and HcControl from the region base in the order of a
//!   controller halt ([`OHCI_HALT_READERS`]).
//!
//! The operational registers start at the region base. The kernel accesses
//! each register as a big-endian word. Linux `drivers/usb/host/ohci-ps3.c`,
//! `ps3_ohci_hc_reset`, also sets the big-endian MMIO quirk for these
//! controllers. So the bit numbers of the specification are the bit
//! numbers of the loaded word.
//!
//! [OHCI p:108 s:7] The registers are read and written as Dwords, and software does not assume that a reserved field holds 0.

/// The repository region type of an OpenHCI register space. Linux names it
/// `PS3_REG_TYPE_SB_OHCI`.
pub const OHCI_REGION_TYPE: u64 = 3;

/// The offset of HcControl from the register base.
///
/// [OHCI p:108 s:7] Table 7-1 puts HcControl at 4, HcCommandStatus at 8, HcInterruptEnable at 10h and HcInterruptDisable at 14h.
pub const HC_CONTROL: u64 = 0x4;

/// The offset of HcCommandStatus from the register base.
pub const HC_COMMAND_STATUS: u64 = 0x8;

/// The offset of HcInterruptEnable from the register base.
pub const HC_INTERRUPT_ENABLE: u64 = 0x10;

/// The offset of HcInterruptDisable from the register base.
pub const HC_INTERRUPT_DISABLE: u64 = 0x14;

/// The offset of HcHCCA from the register base.
///
/// [OHCI p:108 s:7] Table 7-1 puts HcHCCA at 18h, HcControlHeadED at 20h and HcBulkHeadED at 28h.
pub const HC_HCCA: u64 = 0x18;

/// The offset of HcControlHeadED from the register base.
pub const HC_CONTROL_HEAD_ED: u64 = 0x20;

/// The offset of HcBulkHeadED from the register base.
pub const HC_BULK_HEAD_ED: u64 = 0x28;

/// The bits of HcHCCA that can hold the base address of the Host
/// Controller Communications Area, bits 31 to 8. Bits 7 to 0 read as 0.
///
/// [OHCI p:117 s:7.2.1] Figure 7-7 puts HCCA in bits 31:8. The minimum alignment is 256 bytes, so bits 7:0 always read 0.
pub const HC_HCCA_BASE: u32 = 0xFFFF_FF00;

/// The bits of HcControlHeadED and HcBulkHeadED that hold the address of
/// the first Endpoint Descriptor of the list, bits 31 to 4. Bits 3 to 0
/// read as 0.
///
/// [OHCI p:118 s:7.2.3] Figure 7-9 puts CHED in bits 31:4 and shows bits 3:0 as 0.
/// [OHCI p:119 s:7.2.5] Figure 7-11 puts BHED in bits 31:4 and shows bits 3:0 as 0.
pub const HC_HEAD_ED_POINTER: u32 = 0xFFFF_FFF0;

/// The offset of HcFmInterval from the register base.
///
/// [OHCI p:108 s:7] Table 7-1 puts HcFmInterval at 34h and HcPeriodicStart at 40h.
pub const HC_FM_INTERVAL: u64 = 0x34;

/// The offset of HcPeriodicStart from the register base.
pub const HC_PERIODIC_START: u64 = 0x40;

/// The FrameInterval field of HcFmInterval, bits 13 to 0.
///
/// [OHCI p:120 s:7.3.1] Figure 7-14 puts FI in bits 13:0, bits 15:14 reserved, FSMPS in bits 30:16 and FIT in bit 31.
pub const FM_INTERVAL_FI: u32 = 0x3FFF;

/// The value that a software reset gives to FrameInterval, 11999 bit times.
///
/// [OHCI p:121 s:7.3.1] FI has the reset value 2EDFh, and a set HostControllerReset resets FI to its nominal value of 11,999.
pub const FM_INTERVAL_FI_NOMINAL: u32 = 0x2EDF;

/// The fields of HcFmInterval that software can write: FrameInterval (bits
/// 13 to 0), FSLargestDataPacket (bits 30 to 16) and FrameIntervalToggle
/// (bit 31). The controller writes none of them. Bits 15 and 14 are
/// reserved.
///
/// [OHCI p:121 s:7.3.1] HCD can read and write FI, FSMPS and FIT, and HC can only read them.
pub const FM_INTERVAL_WRITABLE: u32 = 0xFFFF_3FFF;

/// The PeriodicStart field of HcPeriodicStart, bits 13 to 0, which software
/// can write and the controller can only read. Bits 31 to 14 are reserved.
///
/// [OHCI p:122 s:7.3.4] Figure 7-17 puts PS in bits 13:0 and marks bits 31:14 reserved. HCD can read and write PS, and HC can only read it.
pub const PERIODIC_START_WRITABLE: u32 = 0x3FFF;

/// The offset of HcRhDescriptorA from the register base.
///
/// [OHCI p:108 s:7] Table 7-1 puts HcRhDescriptorA at 48h and HcRhDescriptorB at 4Ch.
pub const HC_RH_DESCRIPTOR_A: u64 = 0x48;

/// The offset of HcRhDescriptorB from the register base.
pub const HC_RH_DESCRIPTOR_B: u64 = 0x4C;

/// The NumberDownstreamPorts field of HcRhDescriptorA, bits 7 to 0. Software
/// can only read it, and its value is specific to the implementation.
///
/// [OHCI p:124 s:7.4.1] Figure 7-19 puts NDP in bits 7:0. HCD reads it and cannot write it.
pub const RH_A_NDP: u32 = 0xFF;

/// The DeviceType bit of HcRhDescriptorA, bit 10. It always reads as 0.
///
/// [OHCI p:124 s:7.4.1] DT has the reset value 0b, HCD can only read it, and it should always read and write 0.
pub const RH_A_DT: u32 = 1 << 10;

/// The fields of HcRhDescriptorA that software can write: PowerSwitchingMode
/// (bit 8), NoPowerSwitching (bit 9), OverCurrentProtectionMode (bit 11),
/// NoOverCurrentProtection (bit 12) and PowerOnToPowerGoodTime (bits 31 to
/// 24). Bits 23 to 13 are reserved.
///
/// [OHCI p:124 s:7.4.1] Figure 7-19 puts PSM in bit 8, NPS in bit 9, OCPM in bit 11, NOCP in bit 12 and POTPGT in bits 31:24; bits 23:13 are reserved. HCD can write NPS and PSM.
/// [OHCI p:125 s:7.4.1] HCD can write OCPM, NOCP and POTPGT.
pub const RH_A_WRITABLE: u32 = 0xFF00_1B00;

/// The fields of HcRhDescriptorB that software can write: DeviceRemovable
/// (bits 15 to 1) and PortPowerControlMask (bits 31 to 17). Bits 0 and 16
/// are reserved.
///
/// [OHCI p:125 s:7.4.2] Figure 7-20 puts DR in bits 15:0 and PPCM in bits 31:16.
/// [OHCI p:126 s:7.4.2] HCD can write DR and PPCM. Bit 0 of each field is reserved.
pub const RH_B_WRITABLE: u32 = 0xFFFE_FFFE;

/// The ControlBulkServiceRatio field of HcControl, bits 1 to 0.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts CBSR in bits 1:0.
/// [OHCI p:110 s:7.1.2] CBSR has the reset value 00b.
pub const HC_CONTROL_CBSR: u32 = 0x3;

/// The PeriodicListEnable bit of HcControl.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts PLE in bit 2.
/// [OHCI p:110 s:7.1.2] PLE has the reset value 0. If HCD clears it, processing of the periodic list does not occur after the next SOF.
pub const HC_CONTROL_PLE: u32 = 1 << 2;

/// The IsochronousEnable bit of HcControl.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts IE in bit 3.
/// [OHCI p:110 s:7.1.2] IE has the reset value 0. If clear, HC halts processing of the isochronous EDs.
pub const HC_CONTROL_IE: u32 = 1 << 3;

/// The ControlListEnable bit of HcControl.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts CLE in bit 4.
/// [OHCI p:110 s:7.1.2] CLE has the reset value 0. If HCD clears it, processing of the Control list does not occur after the next SOF.
pub const HC_CONTROL_CLE: u32 = 1 << 4;

/// The BulkListEnable bit of HcControl.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts BLE in bit 5.
/// [OHCI p:110 s:7.1.2] BLE has the reset value 0. If HCD clears it, processing of the Bulk list does not occur after the next SOF.
pub const HC_CONTROL_BLE: u32 = 1 << 5;

/// The HostControllerFunctionalState field of HcControl, bits 7 to 6.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts HCFS in bits 7:6.
/// [OHCI p:111 s:7.1.2] HCFS encodes 00b USBRESET, 01b USBRESUME, 10b USBOPERATIONAL, 11b USBSUSPEND.
pub const HC_CONTROL_HCFS: u32 = 0xC0;

/// The HCFS value of the USBRESET state.
pub const HCFS_USB_RESET: u32 = 0x00;

/// The HCFS value of the USBSUSPEND state.
///
/// [OHCI p:111 s:7.1.2] HC enters USBSUSPEND after a software reset.
pub const HCFS_USB_SUSPEND: u32 = 0xC0;

/// The InterruptRouting bit of HcControl.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts IR in bit 8.
/// [OHCI p:111 s:7.1.2] If IR is set, interrupts are routed to the System Management Interrupt. A software reset does not alter it.
pub const HC_CONTROL_IR: u32 = 1 << 8;

/// The RemoteWakeupConnected bit of HcControl.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts RWC in bit 9.
/// [OHCI p:111 s:7.1.2] HC does not alter RWC on a software reset.
pub const HC_CONTROL_RWC: u32 = 1 << 9;

/// The RemoteWakeupEnable bit of HcControl.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 puts RWE in bit 10.
/// [OHCI p:111 s:7.1.2] RWE has the reset value 0. Setting it has no impact on the generation of a hardware interrupt.
pub const HC_CONTROL_RWE: u32 = 1 << 10;

/// The bits of HcControl that the specification defines, bits 10 to 0.
/// Bits 31 to 11 are reserved.
///
/// [OHCI p:109 s:7.1.2] Figure 7-2 gives the fields of bits 10:0 and marks bits 31:11 reserved.
pub const HC_CONTROL_DEFINED: u32 = 0x7FF;

/// The HostControllerReset bit of HcCommandStatus.
///
/// [OHCI p:112 s:7.1.3] Bit 0 is HCR. HCD sets it to start a software reset. HC moves to USBSUSPEND in any state and resets most operational registers. HC clears the bit when the reset completes, within 10 us.
pub const HC_COMMAND_STATUS_HCR: u32 = 1 << 0;

/// The bits of HcCommandStatus that the specification defines: HCR, CLF,
/// BLF and OCR in bits 3 to 0, and SchedulingOverrunCount in bits 17 to
/// 16. Each has the reset value 0.
///
/// [OHCI p:112 s:7.1.3] Figure 7-3 gives HCR, CLF, BLF and OCR in bits 3:0 and SOC in bits 17:16; the other bits are reserved.
/// [OHCI p:113 s:7.1.3] BLF, OCR and SOC have the reset value 0.
pub const HC_COMMAND_STATUS_DEFINED: u32 = 0x0003_000F;

/// The interrupt source enable bits of HcInterruptEnable: SO, WDH, SF, RD,
/// UE, FNO and RHSC in bits 6 to 0, and OC in bit 30.
///
/// [OHCI p:115 s:7.1.5] Figure 7-5 gives SO to RHSC in bits 6:0, OC in bit 30 and MIE in bit 31; bits 29:7 are reserved. Each has the reset value 0.
pub const HC_INTERRUPT_SOURCES: u32 = 0x4000_007F;

/// The MasterInterruptEnable bit of HcInterruptEnable.
///
/// [OHCI p:115 s:7.1.5] HC requests an interrupt only when a status bit, its enable bit and MIE are all set.
/// [OHCI p:116 s:7.1.6] MIE has the reset value 0, but the text also says that the field is set after a hardware or software reset.
pub const HC_INTERRUPT_MIE: u32 = 1 << 31;

/// An OpenHCI controller of the system bus in one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OhciController {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the controller's device.
    pub bus: u64,
    /// The device id of the controller's device.
    pub device: u64,
    /// The bus address of the controller's MMIO region, as
    /// [`crate::lv1::device_bus::MMIO_REGIONS`] gives it. The registers
    /// start at the region base.
    pub region: u64,
}

/// The OpenHCI controllers whose registers the kernel's halt accesses.
pub const OHCI_CONTROLLERS: &[OhciController] = &[
    OhciController {
        firmware: "4.93",
        bus: 1,
        device: 1,
        region: 0x301_0000,
    },
    OhciController {
        firmware: "4.93",
        bus: 1,
        device: 2,
        region: 0x302_0000,
    },
];

/// A load of an OpenHCI register by one kernel instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OhciRegisterRead {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The offset of the register from the register base.
    pub register: u64,
    /// The effective address of the instruction that makes the load.
    pub reader: u64,
    /// The bits of the loaded word that the code uses for more than a
    /// store back to the register.
    pub kept: u32,
    /// The bits of the loaded word that the code stores back to the
    /// register unchanged.
    pub passes: u32,
    /// The effective address of the store that writes the loaded word
    /// back, or `None` when the code stores no bit of it back.
    pub writer: Option<u64>,
}

/// The loads of HcControl that the kernel's controller halt makes, at each
/// controller of [`OHCI_CONTROLLERS`].
///
/// The function at [OFW-4.93 lv2_kernel a:0x800000000024A7F4] holds the
/// register base in r11 [OFW-4.93 lv2_kernel a:0x800000000024A814]. It does
/// these steps in this order:
/// 1. It stores all ones to HcInterruptDisable
///    [OFW-4.93 lv2_kernel a:0x800000000024A818-0x800000000024A820].
/// 2. It clears the four list enables, bits 5 to 2, of HcControl and
///    writes every other bit back
///    [OFW-4.93 lv2_kernel a:0x800000000024A824-0x800000000024A830].
/// 3. It stores HostControllerReset to HcCommandStatus
///    [OFW-4.93 lv2_kernel a:0x800000000024A800]
///    [OFW-4.93 lv2_kernel a:0x800000000024A838].
/// 4. It stores 0 to HcControl
///    [OFW-4.93 lv2_kernel a:0x800000000024A834]
///    [OFW-4.93 lv2_kernel a:0x800000000024A83C].
/// 5. It loads HcControl and keeps no bit of it
///    [OFW-4.93 lv2_kernel a:0x800000000024A840-0x800000000024A844].
///
/// The function does not poll HostControllerReset between steps 3 and 4.
pub const OHCI_HALT_READERS: &[OhciRegisterRead] = &[
    OhciRegisterRead {
        firmware: "4.93",
        register: HC_CONTROL,
        // [OFW-4.93 lv2_kernel a:0x800000000024A824] lwz r0,4(r11); the
        // rlwinm r0,r0,26,4,31 at +0x828 and rlwinm r0,r0,6,0,31 at +0x82C
        // clear bits 5:2 and keep bits 1:0, and the stw at +0x830 stores r0.
        // [PPC-Book1 p:73 s:3.3.12] rlwinm rotates the low word left by SH and ANDs it with a mask of ones from bit MB+32 to bit ME+32.
        reader: 0x8000_0000_0024_A824,
        kept: 0,
        passes: !(HC_CONTROL_PLE | HC_CONTROL_IE | HC_CONTROL_CLE | HC_CONTROL_BLE),
        // [OFW-4.93 lv2_kernel a:0x800000000024A830] stw r0,4(r11).
        writer: Some(0x8000_0000_0024_A830),
    },
    OhciRegisterRead {
        firmware: "4.93",
        register: HC_CONTROL,
        // [OFW-4.93 lv2_kernel a:0x800000000024A840] lwz r9,4(r11); the ld
        // at +0x844 overwrites r9.
        reader: 0x8000_0000_0024_A840,
        kept: 0,
        passes: 0,
        writer: None,
    },
];

/// A store instruction of the kernel that writes a whole OpenHCI register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OhciRegisterStore {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The offset of the register from the register base.
    pub register: u64,
    /// The effective address of the store instruction.
    pub store: u64,
}

/// The stores to HcControl that the kernel's controller halt makes, at
/// each controller of [`OHCI_CONTROLLERS`] ([`OHCI_HALT_READERS`]).
pub const OHCI_HALT_STORES: &[OhciRegisterStore] = &[
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_CONTROL,
        // [OFW-4.93 lv2_kernel a:0x800000000024A830] stw r0,4(r11).
        store: 0x8000_0000_0024_A830,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_CONTROL,
        // [OFW-4.93 lv2_kernel a:0x800000000024A83C] stw r0,4(r11) with
        // r0 = 0 from the li at +0x834.
        store: 0x8000_0000_0024_A83C,
    },
];

/// The stores of the kernel's controller setup that write the bus address
/// of a memory area to a pointer register, at each controller of
/// [`OHCI_CONTROLLERS`].
///
/// The function that holds them follows the halt of
/// [`OHCI_HALT_READERS`]. Each store takes the register base from the
/// doubleword at offset 136 of the controller's record in r31. The call
/// before each store returns the stored word in r3. The stores to
/// HcControlHeadED and HcBulkHeadED store a copy of r3 in r0.
pub const OHCI_POINTER_STORES: &[OhciRegisterStore] = &[
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_HCCA,
        // [OFW-4.93 lv2_kernel a:0x800000000024EAE0] stw r3,24(r29), with
        // r29 from the ld at +0xA90 and r3 from the bl at +0xACC.
        store: 0x8000_0000_0024_EAE0,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_CONTROL_HEAD_ED,
        // [OFW-4.93 lv2_kernel a:0x800000000024EBB8] stw r0,32(r27), with
        // r27 from the ld at +0xB88 and r0 from the mr r0,r3 at +0xBA8
        // after the bl at +0xB9C.
        store: 0x8000_0000_0024_EBB8,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_BULK_HEAD_ED,
        // [OFW-4.93 lv2_kernel a:0x800000000024EBD8] stw r0,40(r26), with
        // r26 from the ld at +0xBA4 and r0 from the mr r0,r3 at +0xBC8
        // after the bl at +0xBC0.
        store: 0x8000_0000_0024_EBD8,
    },
];

/// The stores of the kernel's controller setup that describe the Root Hub,
/// at each controller of [`OHCI_CONTROLLERS`].
///
/// They follow the stores of [`OHCI_POINTER_STORES`] in the same function.
/// Each store takes the register base from the doubleword at offset 136 of
/// the controller's record [OFW-4.93 lv2_kernel a:0x800000000024EC48].
/// The read of [`OHCI_ROOT_HUB_READERS`] follows them.
pub const OHCI_ROOT_HUB_STORES: &[OhciRegisterStore] = &[
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_RH_DESCRIPTOR_A,
        // [OFW-4.93 lv2_kernel a:0x800000000024EC58] stw r0,72(r11), with
        // r0 = 0x900 from the li at +0xC50.
        store: 0x8000_0000_0024_EC58,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_RH_DESCRIPTOR_B,
        // [OFW-4.93 lv2_kernel a:0x800000000024EC5C] stw r9,76(r11), with
        // r9 = 0x60000 from the lis at +0xC54.
        store: 0x8000_0000_0024_EC5C,
    },
];

/// The stores of the kernel's controller setup that set the frame timing,
/// at each controller of [`OHCI_CONTROLLERS`].
///
/// They follow the read of [`OHCI_ROOT_HUB_READERS`] in the same function.
/// Each store takes the register base from the doubleword at offset 136 of
/// the controller's record [OFW-4.93 lv2_kernel a:0x800000000024ECA4].
pub const OHCI_FRAME_STORES: &[OhciRegisterStore] = &[
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_FM_INTERVAL,
        // [OFW-4.93 lv2_kernel a:0x800000000024ECC0] stw r0,52(r9), with
        // r0 = 0x27782EDF from the lis at +0xCA8 and the ori at +0xCB0.
        store: 0x8000_0000_0024_ECC0,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_PERIODIC_START,
        // [OFW-4.93 lv2_kernel a:0x800000000024ECC4] stw r10,64(r9), with
        // r10 = 0x2A2F from the li at +0xCB4.
        store: 0x8000_0000_0024_ECC4,
    },
];

/// The load of HcRhDescriptorA that follows the stores of
/// [`OHCI_ROOT_HUB_STORES`], at each controller of [`OHCI_CONTROLLERS`].
pub const OHCI_ROOT_HUB_READERS: &[OhciRegisterRead] = &[OhciRegisterRead {
    firmware: "4.93",
    register: HC_RH_DESCRIPTOR_A,
    // [OFW-4.93 lv2_kernel a:0x800000000024EC60] lwz r0,72(r11); the stb
    // r0,48(r31) at +0xC6C stores the low byte, and the li r0,15 at +0xC78
    // overwrites r0.
    reader: 0x8000_0000_0024_EC60,
    kept: RH_A_NDP,
    passes: 0,
    writer: None,
}];

/// The console capture of the kernel's copies of NumberDownstreamPorts, as a
/// path from the workspace root.
///
/// The capture reads the object of the controller of device 1 in the
/// kernel's memory. It reads no controller register.
pub const OHCI_ROOT_HUB_CAPTURE: &str = "tests/micro/lv2_ohci_root_hub_ports";

/// The NumberDownstreamPorts value of one OpenHCI controller in one
/// firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OhciRootHubPorts {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the controller's device.
    pub bus: u64,
    /// The device id of the controller's device.
    pub device: u64,
    /// The number of downstream ports of the controller's Root Hub.
    pub ports: u32,
}

/// The controllers of [`OHCI_CONTROLLERS`] whose NumberDownstreamPorts a
/// source gives, from the capture [`OHCI_ROOT_HUB_CAPTURE`].
///
/// No source gives the count of the controller of device 2, so it has no
/// row here.
pub const OHCI_ROOT_HUB_PORTS: &[OhciRootHubPorts] = &[OhciRootHubPorts {
    firmware: "4.93",
    bus: 1,
    device: 1,
    ports: 2,
}];

#[cfg(test)]
#[path = "tests/ohci_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ohci_root_hub_console_tests.rs"]
mod root_hub_console_tests;
