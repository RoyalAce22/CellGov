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

/// The offset of HcInterruptStatus from the register base.
///
/// [OHCI p:108 s:7] Table 7-1 puts HcInterruptStatus at 0Ch.
pub const HC_INTERRUPT_STATUS: u64 = 0xC;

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

/// The offset of HccaInterruptTable from the base of the Host Controller
/// Communications Area (HCCA).
///
/// [OHCI p:34 s:4.4.1] Figure 4-5 puts the 128-byte HccaInterruptTable at 0, the 2-byte HccaFrameNumber at 80h, the 2-byte HccaPad1 at 82h and the 4-byte HccaDoneHead at 84h.
pub const HCCA_INTERRUPT_TABLE: u64 = 0x00;

/// The offset of HccaFrameNumber from the base of the HCCA.
pub const HCCA_FRAME_NUMBER: u64 = 0x80;

/// The offset of HccaPad1 from the base of the HCCA.
pub const HCCA_PAD1: u64 = 0x82;

/// The offset of HccaDoneHead from the base of the HCCA.
pub const HCCA_DONE_HEAD: u64 = 0x84;

/// The bytes of HccaDoneHead, a Dword.
pub const HCCA_DONE_HEAD_BYTES: u64 = 4;

/// The offset of the HCCA area that the host controller keeps for itself,
/// from the base of the HCCA. The controller reads and writes it.
///
/// [OHCI p:34 s:4.4.1] Figure 4-5 puts 116 bytes at 88h that the controller reads and writes and keeps for its own purposes.
pub const HCCA_RESERVED: u64 = 0x88;

/// The bytes of the HCCA area that the host controller keeps for itself.
pub const HCCA_RESERVED_BYTES: u64 = 116;

/// The number of entries of HccaInterruptTable. Each entry is a Dword that
/// points to the first ED of one interrupt list.
///
/// [OHCI p:34 s:4.4.2.1] The table has 32 Dword entries, and the low 5 bits of the frame number select one entry.
pub const HCCA_INTERRUPT_LISTS: u64 = 32;

/// The bytes of one entry of HccaInterruptTable.
pub const HCCA_INTERRUPT_ENTRY_BYTES: u64 = 4;

/// The bytes of an Endpoint Descriptor (ED).
///
/// [OHCI p:16 s:4.2] An ED is a 16-byte structure that is aligned to a 16-byte boundary.
pub const ED_BYTES: u64 = 16;

/// The offset of Dword 0 of an ED, which holds MPS, F, K, S, D, EN and FA.
///
/// [OHCI p:16 s:4.2.1] Figure 4-1: Dword 0 holds MPS in 26:16, F in 15, K in 14, S in 13, D in 12:11, EN in 10:7 and FA in 6:0. Dword 1 holds TailP, Dword 2 holds HeadP with C in bit 1 and H in bit 0, and Dword 3 holds NextED, each pointer in 31:4.
pub const ED_CONTROL: u64 = 0x0;

/// The offset of TailP, Dword 1 of an ED.
pub const ED_TAIL_P: u64 = 0x4;

/// The offset of HeadP, Dword 2 of an ED.
pub const ED_HEAD_P: u64 = 0x8;

/// The offset of NextED, Dword 3 of an ED.
pub const ED_NEXT_ED: u64 = 0xC;

/// FunctionAddress, bits 6 to 0 of Dword 0 of an ED.
pub const ED_FA: u32 = 0x7F;

/// EndpointNumber, bits 10 to 7 of Dword 0 of an ED.
pub const ED_EN: u32 = 0xF << 7;

/// Direction, bits 12 and 11 of Dword 0 of an ED.
pub const ED_D: u32 = 0x3 << 11;

/// Speed, bit 13 of Dword 0 of an ED.
pub const ED_S: u32 = 1 << 13;

/// sKip, bit 14 of Dword 0 of an ED. While it is set, the controller goes
/// to the next ED and does not access the TD queue.
///
/// [OHCI p:17 s:4.2.2] When sKip is set, HC continues to the next ED without access to the TD queue or a USB token for the endpoint.
pub const ED_K: u32 = 1 << 14;

/// Format, bit 15 of Dword 0 of an ED: 1 for an isochronous endpoint.
pub const ED_F: u32 = 1 << 15;

/// MaximumPacketSize, bits 26 to 16 of Dword 0 of an ED.
pub const ED_MPS: u32 = 0x7FF << 16;

/// The bits of TailP, HeadP and NextED that hold a pointer, bits 31 to 4.
pub const ED_POINTER: u32 = 0xFFFF_FFF0;

/// Halted, bit 0 of HeadP. While it is set, the controller goes to the
/// next ED.
///
/// [OHCI p:18 s:4.2.3] When sKip or Halted is set, HC advances to the next ED. Otherwise it compares HeadP to TailP, and a difference names a TD to process.
pub const ED_HEAD_P_H: u32 = 1 << 0;

/// toggleCarry, bit 1 of HeadP.
pub const ED_HEAD_P_C: u32 = 1 << 1;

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

/// The offset of HcRhPortStatus of port 1 from the register base. The
/// word of port n is at this offset plus 4 times (n - 1). The kernel's walk
/// of the root ports computes that offset from the port number
/// [OFW-4.93 lv2_kernel a:0x800000000024AD48-0x800000000024AD68].
///
/// [OHCI p:109 s:7] Table 7-1 puts HcRhPortStatus\[1\] at 54h and prints HcRhPortStatus\[NDP\] at 54h + 4*NDP, 4 bytes past the word that one word per port from 54h gives.
pub const HC_RH_PORT_STATUS: u64 = 0x54;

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

/// The HCFS value of the USBOPERATIONAL state.
///
/// [OHCI p:111 s:7.1.2] HCFS encodes 00b USBRESET, 01b USBRESUME, 10b USBOPERATIONAL, 11b USBSUSPEND.
pub const HCFS_USB_OPERATIONAL: u32 = 0x80;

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

/// The ControlListFilled bit of HcCommandStatus.
///
/// [OHCI p:112 s:7.1.3] Figure 7-3 puts CLF in bit 1.
/// [OHCI p:112 s:7.1.3] As long as ControlListFilled is 0, HC does not start to process the Control list.
pub const HC_COMMAND_STATUS_CLF: u32 = 1 << 1;

/// The BulkListFilled bit of HcCommandStatus.
///
/// [OHCI p:112 s:7.1.3] Figure 7-3 puts BLF in bit 2.
/// [OHCI p:113 s:7.1.3] As long as BulkListFilled is 0, HC does not start to process the Bulk list.
pub const HC_COMMAND_STATUS_BLF: u32 = 1 << 2;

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

/// The SchedulingOverrun bit of HcInterruptStatus and HcInterruptEnable.
///
/// [OHCI p:114 s:7.1.4] Figure 7-4 puts SO in bit 0, WDH in bit 1, SF in bit 2, RD in bit 3, UE in bit 4, FNO in bit 5, RHSC in bit 6 and OC in bit 30; bits 29:7 are reserved.
pub const HC_INTERRUPT_SO: u32 = 1 << 0;

/// The WritebackDoneHead bit of HcInterruptStatus and HcInterruptEnable.
pub const HC_INTERRUPT_WDH: u32 = 1 << 1;

/// The StartofFrame bit of HcInterruptStatus and HcInterruptEnable.
pub const HC_INTERRUPT_SF: u32 = 1 << 2;

/// The ResumeDetected bit of HcInterruptStatus and HcInterruptEnable.
pub const HC_INTERRUPT_RD: u32 = 1 << 3;

/// The UnrecoverableError bit of HcInterruptStatus and HcInterruptEnable.
///
/// [OHCI p:114 s:7.1.4] HCD clears UE after HC has been reset, so a software reset does not clear it.
pub const HC_INTERRUPT_UE: u32 = 1 << 4;

/// The FrameNumberOverflow bit of HcInterruptStatus and HcInterruptEnable.
pub const HC_INTERRUPT_FNO: u32 = 1 << 5;

/// The RootHubStatusChange bit of HcInterruptStatus and HcInterruptEnable.
pub const HC_INTERRUPT_RHSC: u32 = 1 << 6;

/// The OwnershipChange bit of HcInterruptStatus and HcInterruptEnable.
pub const HC_INTERRUPT_OC: u32 = 1 << 30;

/// The status bits of HcInterruptStatus that the specification defines.
/// Each one is at the bit of its source enable in HcInterruptEnable.
///
/// [OHCI p:113 s:7.1.4] HC sets a status bit when its event occurs. HCD clears a bit by a write of 1 to it, and HCD cannot set a bit.
pub const HC_INTERRUPT_STATUS_DEFINED: u32 = HC_INTERRUPT_SO
    | HC_INTERRUPT_WDH
    | HC_INTERRUPT_SF
    | HC_INTERRUPT_RD
    | HC_INTERRUPT_UE
    | HC_INTERRUPT_FNO
    | HC_INTERRUPT_RHSC
    | HC_INTERRUPT_OC;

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
    /// The bits that the code uses only while another register allows
    /// them, or `None` when the code uses only the bits of `kept`.
    pub gate: Option<OhciReadGate>,
}

/// The bits of a loaded word that the code uses only while the same bit of
/// another register is not 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OhciReadGate {
    /// The offset of the other register from the register base.
    pub register: u64,
    /// The gated bits of the loaded word.
    pub bits: u32,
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
        gate: None,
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
        gate: None,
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

/// The stores of the kernel's interrupt handler of a controller that clear
/// a bit of HcInterruptStatus, at each controller of [`OHCI_CONTROLLERS`].
///
/// The handler [OFW-4.93 lv2_kernel a:0x800000000024F62C] gets the
/// controller's record in r3 and keeps it in r28
/// [OFW-4.93 lv2_kernel a:0x800000000024F640]. Each store takes the register
/// base from the doubleword at offset 136 of the record, and stores one
/// status bit that an `li` or `lis` sets.
pub const OHCI_STATUS_STORES: &[OhciRegisterStore] = &[
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F6DC] stw r0,12(r9), with
        // r9 from the ld at +0x6C4 and r0 = 4 (SF) from the li at +0x6D0.
        store: 0x8000_0000_0024_F6DC,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F7E0] stw r0,12(r9), with
        // r9 from the ld at +0x7D8 and r0 = 0x40000000 (OC) from the lis at
        // +0x7DC.
        store: 0x8000_0000_0024_F7E0,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F7F8] stw r0,12(r9), with
        // r9 from the ld at +0x7E8 and r0 = 0x20 (FNO) from the li at +0x7F0.
        store: 0x8000_0000_0024_F7F8,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F81C] stw r0,12(r9), with
        // r9 from the ld at +0x80C and r0 = 8 (RD) from the li at +0x814.
        store: 0x8000_0000_0024_F81C,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F838] stw r0,12(r10), with
        // r0 = 1 (SO) from the li at +0x830. The bne at +0x6A8 branches to
        // +0x830 with r10 from the ld at +0x690.
        store: 0x8000_0000_0024_F838,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F864] stw r0,12(r9), with
        // r9 from the ld at +0x858 and r0 = 0x40 (RHSC) from the li at +0x85C.
        store: 0x8000_0000_0024_F864,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F890] stw r0,12(r9), with
        // r9 from the ld at +0x884 and r0 = 0x10 (UE) from the li at +0x888.
        store: 0x8000_0000_0024_F890,
    },
    OhciRegisterStore {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F8D4] stw r0,12(r11), with
        // r11 from the ld at +0x8C0 and r0 = 2 (WDH) from the li at +0x8C8.
        store: 0x8000_0000_0024_F8D4,
    },
];

/// The interrupt sources that the enable store of the kernel's controller
/// setup enables: SchedulingOverrun, WritebackDoneHead,
/// UnrecoverableError and RootHubStatusChange ([`OHCI_ENABLE_STORES`]).
///
/// The kernel's interrupt handler acts on a status bit only when its
/// enable bit is set ([`OHCI_INTERRUPT_READERS`]), so it always keeps
/// these status bits.
pub const OHCI_ENABLED_SOURCES: u32 =
    HC_INTERRUPT_SO | HC_INTERRUPT_WDH | HC_INTERRUPT_UE | HC_INTERRUPT_RHSC;

/// The interrupt source that the enable store of the kernel's
/// endpoint-reclaim function enables: StartofFrame ([`OHCI_RECLAIM_ENABLE_STORES`]).
///
/// The kernel's interrupt handler keeps this status bit only while its
/// enable bit is not a known 0 ([`OHCI_INTERRUPT_READERS`]).
pub const OHCI_RECLAIM_SOURCES: u32 = HC_INTERRUPT_SF;

/// The loads of the kernel's interrupt handler of a controller, at each
/// controller of [`OHCI_CONTROLLERS`]: HcInterruptStatus, then
/// HcInterruptEnable.
///
/// The handler [OFW-4.93 lv2_kernel a:0x800000000024F62C] takes the
/// register base from the doubleword at offset 136 of the controller's
/// record [OFW-4.93 lv2_kernel a:0x800000000024F690]. It ANDs the two
/// words [OFW-4.93 lv2_kernel a:0x800000000024F69C], and each branch tests
/// one source bit of the result:
/// - SO [OFW-4.93 lv2_kernel a:0x800000000024F6A0-0x800000000024F6A8];
/// - WDH [OFW-4.93 lv2_kernel a:0x800000000024F6AC-0x800000000024F6B4];
/// - SF [OFW-4.93 lv2_kernel a:0x800000000024F6B8-0x800000000024F6C0];
/// - RD [OFW-4.93 lv2_kernel a:0x800000000024F748-0x800000000024F750];
/// - UE [OFW-4.93 lv2_kernel a:0x800000000024F754-0x800000000024F75C];
/// - FNO [OFW-4.93 lv2_kernel a:0x800000000024F760-0x800000000024F768];
/// - RHSC [OFW-4.93 lv2_kernel a:0x800000000024F76C-0x800000000024F774];
/// - OC [OFW-4.93 lv2_kernel a:0x800000000024F778-0x800000000024F780].
///
/// No other instruction uses either loaded word. Two stores of the kernel
/// set an enable bit:
/// - the setup's ([`OHCI_ENABLE_STORES`]), which sets
///   [`OHCI_ENABLED_SOURCES`] and MIE;
/// - the endpoint-reclaim function's ([`OHCI_RECLAIM_ENABLE_STORES`]), which
///   sets [`OHCI_RECLAIM_SOURCES`].
///
/// So the status load always keeps [`OHCI_ENABLED_SOURCES`]. It keeps
/// [`OHCI_RECLAIM_SOURCES`] only while their enable bits are not a known 0.
/// When such an enable bit is a known 0, the result of the AND does not
/// depend on its status bit. Each other source has a known 0 enable bit
/// once the handler can read the enable word.
///
/// The reclaim store cannot set SF enable between the two loads. The handler
/// and the reclaim function each make the same call with the doubleword at
/// offset 88 of the controller's record:
/// - the handler before its loads
///   [OFW-4.93 lv2_kernel a:0x800000000024F664-0x800000000024F674];
/// - the reclaim function before its store
///   [OFW-4.93 lv2_kernel a:0x800000000024F0C0-0x800000000024F0C8]. It
///   makes the paired call with that doubleword after the store
///   [OFW-4.93 lv2_kernel a:0x800000000024F154]
///   [OFW-4.93 lv2_kernel a:0x800000000024F168].
pub const OHCI_INTERRUPT_READERS: &[OhciRegisterRead] = &[
    OhciRegisterRead {
        firmware: "4.93",
        register: HC_INTERRUPT_STATUS,
        // [OFW-4.93 lv2_kernel a:0x800000000024F694] lwz r11,12(r10); the
        // and at +0x69C is the only use of r11 before the mr at +0x6FC or
        // the ld at +0x8C0 overwrites it.
        reader: 0x8000_0000_0024_F694,
        kept: OHCI_ENABLED_SOURCES,
        passes: 0,
        writer: None,
        gate: Some(OhciReadGate {
            register: HC_INTERRUPT_ENABLE,
            bits: OHCI_RECLAIM_SOURCES,
        }),
    },
    OhciRegisterRead {
        firmware: "4.93",
        register: HC_INTERRUPT_ENABLE,
        // [OFW-4.93 lv2_kernel a:0x800000000024F698] lwz r0,16(r10); the
        // and at +0x69C is the only use of r0 before the rlwinm at +0x6AC
        // or the li at +0x830 overwrites it.
        reader: 0x8000_0000_0024_F698,
        kept: HC_INTERRUPT_SOURCES,
        passes: 0,
        writer: None,
        gate: None,
    },
];

/// The store of the kernel's controller setup that enables the
/// controller's interrupts, at each controller of [`OHCI_CONTROLLERS`].
///
/// It follows the stores of [`OHCI_FRAME_STORES`] and takes the register
/// base from the same doubleword at offset 136 of the controller's record.
/// The word sets MasterInterruptEnable and the source enables of
/// SchedulingOverrun, WritebackDoneHead, UnrecoverableError and
/// RootHubStatusChange.
pub const OHCI_ENABLE_STORES: &[OhciRegisterStore] = &[OhciRegisterStore {
    firmware: "4.93",
    register: HC_INTERRUPT_ENABLE,
    // [OFW-4.93 lv2_kernel a:0x800000000024ECC8] stw r11,16(r9), with
    // r11 = 0x80000053 from the lis at +0xCAC and the ori at +0xCB8.
    store: 0x8000_0000_0024_ECC8,
}];

/// The store of the kernel's endpoint-reclaim function that enables
/// StartofFrame, at each controller of [`OHCI_CONTROLLERS`].
///
/// The function [OFW-4.93 lv2_kernel a:0x800000000024F088] takes an
/// endpoint descriptor out of the schedule. It sets the descriptor's sKip
/// bit [OFW-4.93 lv2_kernel a:0x800000000024F0E0-0x800000000024F0E8] and
/// puts the descriptor on the list at offset 208 of the controller's
/// record, the list that the handler's SF branch walks to free each
/// descriptor. It enables SF so that the handler runs at the next frame.
/// [OHCI p:58 s:5.2.7.1.2] A driver that removes an endpoint descriptor queues it, unmasks the start-of-frame interrupt, and frees the descriptor in the handler of that interrupt.
///
/// The function takes the register base from the doubleword at offset 136
/// of that record [OFW-4.93 lv2_kernel a:0x800000000024F114].
pub const OHCI_RECLAIM_ENABLE_STORES: &[OhciRegisterStore] = &[OhciRegisterStore {
    firmware: "4.93",
    register: HC_INTERRUPT_ENABLE,
    // [OFW-4.93 lv2_kernel a:0x800000000024F15C] stw r0,16(r10), with
    // r0 = 4 (SF) from the li at +0x150.
    store: 0x8000_0000_0024_F15C,
}];

/// The load of HcControl that follows the store of [`OHCI_ENABLE_STORES`],
/// at each controller of [`OHCI_CONTROLLERS`].
///
/// The code sets ControlBulkServiceRatio, the four list enables and bit 7
/// of HostControllerFunctionalState in the loaded word, and stores it back.
/// It keeps no bit for anything else. The store enters USBOPERATIONAL with
/// the lists enabled ([`OHCI_START_STORES`]).
pub const OHCI_OPERATIONAL_READERS: &[OhciRegisterRead] = &[OhciRegisterRead {
    firmware: "4.93",
    register: HC_CONTROL,
    // [OFW-4.93 lv2_kernel a:0x800000000024ECCC] lwz r0,4(r9); the ori
    // r0,r0,0xBF at +0xCD0 sets bits 7 and 5:0, and the stw at +0xCD4
    // stores r0.
    reader: 0x8000_0000_0024_ECCC,
    kept: 0,
    passes: !0xBF,
    // [OFW-4.93 lv2_kernel a:0x800000000024ECD4] stw r0,4(r9).
    writer: Some(0x8000_0000_0024_ECD4),
    gate: None,
}];

/// The store of the kernel's controller setup that starts the controller,
/// at each controller of [`OHCI_CONTROLLERS`]: the store back of the word
/// that [`OHCI_OPERATIONAL_READERS`] loads. The setup function branches
/// to its shared exit after it [OFW-4.93 lv2_kernel a:0x800000000024ECD8].
pub const OHCI_START_STORES: &[OhciRegisterStore] = &[OhciRegisterStore {
    firmware: "4.93",
    register: HC_CONTROL,
    // [OFW-4.93 lv2_kernel a:0x800000000024ECD4] stw r0,4(r9).
    store: 0x8000_0000_0024_ECD4,
}];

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
    gate: None,
}];

/// The ID in the microtest suite of the console capture of the kernel's
/// copies of NumberDownstreamPorts.
///
/// The capture reads the object of the controller of device 1 in the
/// kernel's memory. It reads no controller register.
pub const OHCI_ROOT_HUB_CAPTURE: &str = "lv2_ohci_root_hub_ports";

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
/// Each controller has one row at most, because the boot uses the first row
/// of a controller.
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

#[cfg(test)]
#[path = "tests/ohci_status_tests.rs"]
mod status_tests;

#[cfg(test)]
#[path = "tests/ohci_descriptor_tests.rs"]
mod descriptor_tests;
