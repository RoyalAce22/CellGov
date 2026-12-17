//! The registers of the EHCI USB host controllers of the system bus, the
//! loads of them that the 4.93 kernel makes in its controller reset, and
//! the accesses to the PS3 setup registers that follow the reset.
//!
//! The MMIO region at slot 2 of devices 1 and 2 of bus 1 is the register
//! space of an EHCI host controller:
//! - lv1's repository gives each such region the region type
//!   [`EHCI_REGION_TYPE`] ([`crate::lv1::repository::BUS_CAPTURE`]).
//!   Linux `arch/powerpc/platforms/ps3/platform.h` names that type
//!   `PS3_REG_TYPE_SB_EHCI`, and the device type 4 `PS3_DEV_TYPE_SB_USB`.
//! - The low byte of the word at +0 of the region is 0x10 and the low 4
//!   bits of the word at +4 are 2
//!   ([`super::device_register::DEVICE_REGISTER_READS`]). These are a
//!   capability length and a port count.
//! - The kernel accesses the registers that the capability length gives
//!   in the order of an EHCI halt and reset ([`EHCI_RESET_READERS`]).
//!
//! The kernel loads each register as a big-endian word. Linux
//! `drivers/usb/host/ehci-ps3.c`, `ps3_ehci_hc_reset`, also sets
//! `big_endian_mmio` for these controllers. So the bit numbers of the
//! specification are the bit numbers of the loaded word.
//!
//! [EHCI p:17 s:2.3] The operational registers start at the region base plus the capability length.

/// The repository region type of an EHCI register space. Linux names it
/// `PS3_REG_TYPE_SB_EHCI`.
pub const EHCI_REGION_TYPE: u64 = 4;

/// The offset of USBCMD from the operational base.
///
/// [EHCI p:17 s:2.3] Table 2-8 puts USBCMD at 00h, USBSTS at 04h and USBINTR at 08h.
pub const USBCMD: u64 = 0x0;

/// The offset of USBSTS from the operational base.
pub const USBSTS: u64 = 0x4;

/// The offset of USBINTR from the operational base.
pub const USBINTR: u64 = 0x8;

/// The offset of PERIODICLISTBASE from the operational base.
///
/// [EHCI p:24 s:2.3.6] PERIODICLISTBASE is at operational base + 14h and holds the start address of the Periodic Frame List. Its default value is undefined.
pub const PERIODICLISTBASE: u64 = 0x14;

/// The bits of PERIODICLISTBASE that software must write as 0.
///
/// [EHCI p:25 s:2.3.6] Bits 11:0 are reserved and must be written as 0s. During runtime their values are undefined.
pub const PERIODICLISTBASE_RESERVED_BITS: u32 = 0xFFF;

/// The offset of ASYNCLISTADDR from the operational base.
///
/// [EHCI p:25 s:2.3.7] ASYNCLISTADDR is at operational base + 18h and holds the address of the next asynchronous queue head. Its default value is undefined.
pub const ASYNCLISTADDR: u64 = 0x18;

/// The bits of ASYNCLISTADDR that always read as 0.
///
/// [EHCI p:25 s:2.3.7] System software cannot modify bits 4:0, and they always read as zero.
pub const ASYNCLISTADDR_ZERO_BITS: u32 = 0x1F;

/// The offset of the first PS3 setup register from the operational base.
///
/// The EHCI specification gives no register at this offset. Linux
/// `drivers/usb/host/ehci-ps3.c`, `ps3_ehci_setup_insnreg`, names it
/// `insnreg01`, a PS3 internal setup register that holds the burst
/// transfer counts.
pub const INSNREG01: u64 = 0x84;

/// The offset of the second PS3 setup register from the operational base.
///
/// The EHCI specification gives no register at this offset. Linux
/// `drivers/usb/host/ehci-ps3.c`, `ps3_ehci_setup_insnreg`, names it
/// `insnreg02` and does not read or write it.
pub const INSNREG02: u64 = 0x88;

/// The bit of [`INSNREG02`] that the kernel sets.
///
/// No source gives the value of the register or the effect of this bit
/// on the controller.
pub const INSNREG02_KERNEL_BIT: u32 = 0x0000_0800;

/// The offset of the third PS3 setup register from the operational base.
///
/// The same Linux function names it `insnreg03`. A write of 1 to it
/// enables the burst transfer counts.
pub const INSNREG03: u64 = 0x8C;

/// The word that the kernel stores to [`INSNREG01`]. Linux writes the
/// same word and says that it sets the burst counts to 256 out and 32
/// in.
pub const INSNREG01_BURST_COUNTS: u32 = 0x0100_0020;

/// The word that the kernel stores to [`INSNREG03`]. Linux writes the
/// same word to enable the burst counts.
pub const INSNREG03_BURST_ENABLE: u32 = 0x0000_0001;

/// The Run/Stop bit of USBCMD.
///
/// [EHCI p:20 s:2.3.1] Bit 0 is Run/Stop. The controller halts within 16 micro-frames after software clears it.
pub const USBCMD_RS: u32 = 1 << 0;

/// The Host Controller Reset bit of USBCMD.
///
/// [EHCI p:20 s:2.3.1] Bit 1 is HCRESET. The controller clears it when the reset is complete, and the reset sets every operational register to its initial value.
pub const USBCMD_HCRESET: u32 = 1 << 1;

/// The Periodic Schedule Enable bit of USBCMD.
///
/// [EHCI p:19 s:2.3.1] Bit 4 is Periodic Schedule Enable, default 0. At 0 the controller does not process the periodic schedule.
pub const USBCMD_PSE: u32 = 1 << 4;

/// The Periodic Schedule Status bit of USBSTS.
///
/// [EHCI p:21 s:2.3.2] Bit 14 is Periodic Schedule Status, default 0. At 0 the periodic schedule is disabled.
pub const USBSTS_PSS: u32 = 1 << 14;

/// The Asynchronous Schedule Enable bit of USBCMD.
///
/// [EHCI p:19 s:2.3.1] Bit 5 is Asynchronous Schedule Enable, default 0. At 0 the controller does not process the asynchronous schedule.
pub const USBCMD_ASE: u32 = 1 << 5;

/// The Asynchronous Schedule Status bit of USBSTS.
///
/// [EHCI p:21 s:2.3.2] Bit 15 is Asynchronous Schedule Status, default 0. At 0 the asynchronous schedule is disabled.
pub const USBSTS_ASS: u32 = 1 << 15;

/// The HCHalted bit of USBSTS.
///
/// [EHCI p:21 s:2.3.2] Bit 12 is HCHalted. The controller sets it after it stops as a result of a clear Run/Stop bit.
pub const USBSTS_HCHALTED: u32 = 1 << 12;

/// The initial value of USBCMD when the controller has no park
/// capability.
///
/// [EHCI p:18 s:2.3.1] The default value is 00080000h, or 00080B00h when the Asynchronous Schedule Park Capability is 1.
pub const USBCMD_RESET_VALUE: u32 = 0x0008_0000;

/// The bits of USBCMD whose initial value depends on the park
/// capability: bit 11 and bits 9 to 8.
///
/// [EHCI p:18 s:2.3.1] Bit 11 is Park Mode Enable and bits 9:8 Park Mode Count; they default to 1 and 3 with the park capability, else to 0.
pub const USBCMD_PARK_BITS: u32 = 0x0000_0B00;

/// The Frame List Size field of USBCMD, bits 3 to 2.
///
/// [EHCI p:19 s:2.3.1] Bits 3:2 are Frame List Size. The field is R/W only when the Programmable Frame List Flag of HCCPARAMS is 1.
pub const USBCMD_FLS_BITS: u32 = 0x0000_000C;

/// The most entries that a periodic frame list holds.
///
/// [EHCI p:32 s:3.1] A frame list whose length is not programmable has 1024 entries; a programmable one has 256, 512 or 1024.
pub const FRAME_LIST_MAX_ENTRIES: u64 = 1024;

/// The entries of a periodic frame list for each Frame List Size value
/// from 00b to 10b. The value 11b is reserved.
///
/// [EHCI p:19 s:2.3.1] Frame List Size 00b selects 1024 elements, 01b 512 elements and 10b 256 elements; 11b is reserved.
pub const FRAME_LIST_ENTRIES: [u64; 3] = [1024, 512, 256];

/// The size of a periodic frame list entry in bytes.
///
/// [EHCI p:32 s:3.1] The frame list is an array of Frame List Link pointers on DWORD boundaries.
pub const FRAME_LIST_ENTRY_BYTES: u64 = 4;

/// The Asynchronous Schedule Park Mode Enable bit of USBCMD.
///
/// [EHCI p:18 s:2.3.1] Bit 11 is Park Mode Enable, R/W only with the park capability of HCCPARAMS.
pub const USBCMD_PARK_ENABLE: u32 = 1 << 11;

/// The Asynchronous Schedule Park Mode Count field of USBCMD, bits 9
/// to 8.
///
/// [EHCI p:18 s:2.3.1] Bits 9:8 are Park Mode Count. Software must not write 0 to it while Park Mode Enable is 1.
pub const USBCMD_PARK_COUNT_BITS: u32 = 0x0000_0300;

/// The Interrupt Threshold Control field of USBCMD, bits 23 to 16.
///
/// [EHCI p:18 s:2.3.1] Bits 23:16 are Interrupt Threshold Control, R/W.
pub const USBCMD_ITC_BITS: u32 = 0x00FF_0000;

/// The valid values of the Interrupt Threshold Control field.
///
/// [EHCI p:18 s:2.3.1] The only valid values are 01h, 02h, 04h, 08h, 10h, 20h and 40h; any other value yields undefined results.
pub const USBCMD_ITC_VALUES: [u32; 7] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40];

/// The interrupt status bits of USBSTS, bits 5 to 0.
///
/// [EHCI p:21 s:2.3.2] Bits 5:3 are Interrupt on Async Advance, Host System Error and Frame List Rollover, status bits that the controller sets.
/// [EHCI p:22 s:2.3.2] Bits 2:0 are Port Change Detect, USBERRINT and USBINT, status bits that the controller sets.
pub const USBSTS_INTERRUPT_BITS: u32 = 0x0000_003F;

/// The Reclamation bit of USBSTS.
///
/// [EHCI p:21 s:2.3.2] Bit 13 is Reclamation, a read-only status bit that the controller uses for empty asynchronous schedule detection.
pub const USBSTS_RECLAMATION: u32 = 1 << 13;

/// The Terminate bit of a horizontal link pointer.
///
/// [EHCI p:47 s:3.6.1] Bit 0 is Terminate. The controller ignores it for a queue head in the asynchronous schedule.
/// [EHCI p:32 s:3.1] The controller never uses a frame list entry whose T-bit is 1 as a memory pointer.
pub const LINK_TERMINATE: u32 = 1;

/// The Typ field of a horizontal link pointer, bits 2 to 1.
///
/// [EHCI p:47 s:3.6.1] Bits 2:1 select the type of the item: 00b iTD, 01b QH, 10b siTD, 11b FSTN.
pub const LINK_TYPE_BITS: u32 = 0x6;

/// The Typ value of a queue head.
///
/// [EHCI p:47 s:3.6.1] Typ 01b references a queue head.
pub const LINK_TYPE_QH: u32 = 0x2;

/// The Typ value of an isochronous transfer descriptor (iTD).
///
/// [EHCI p:34 s:3.3.1] Typ 00b references an iTD.
pub const LINK_TYPE_ITD: u32 = 0x0;

/// The Typ value of a split transaction isochronous transfer descriptor
/// (siTD).
///
/// [EHCI p:34 s:3.3.1] Typ 10b references an siTD.
pub const LINK_TYPE_SITD: u32 = 0x4;

/// The offsets of the eight transaction status and control words in an
/// iTD.
///
/// [EHCI p:33 s:3.3] Figure 3-4 puts the words of transactions 0 to 7 at 07-04H to 23-20H of an iTD.
pub const ITD_TRANSACTIONS: [u64; 8] = [0x04, 0x08, 0x0C, 0x10, 0x14, 0x18, 0x1C, 0x20];

/// The Active bit of an iTD transaction status and control word.
///
/// [EHCI p:34 s:3.3.2] Bit 31 is Active. Software sets it to enable the execution of an isochronous transaction.
pub const ITD_ACTIVE: u32 = 1 << 31;

/// The offset of the micro-frame schedule control word in an siTD.
///
/// [EHCI p:37 s:3.4] Figure 3-5 puts the C-mask and S-mask at 0B-08H of an siTD.
pub const SITD_SCHEDULE_CONTROL: u64 = 0x8;

/// The Split Start Mask (S-mask) of the siTD schedule control word, bits
/// 7 to 0.
///
/// [EHCI p:38 s:3.4.2] Bits 7:0 are the S-mask and bits 15:8 the C-mask.
pub const SITD_S_MASK_BITS: u32 = 0x0000_00FF;

/// The Split Completion Mask (C-mask) of the siTD schedule control word,
/// bits 15 to 8.
pub const SITD_C_MASK_BITS: u32 = 0x0000_FF00;

/// The offset of the transfer status and control word in an siTD.
///
/// [EHCI p:37 s:3.4] Figure 3-5 puts the transfer status and control at 0F-0CH of an siTD.
pub const SITD_TRANSFER_STATE: u64 = 0xC;

/// The Active bit of the siTD transfer status and control word.
///
/// [EHCI p:39 s:3.4.3] Bit 7 of the Status field is Active. Software sets it to enable the execution of an isochronous split transaction.
pub const SITD_ACTIVE: u32 = 1 << 7;

/// The bits of a horizontal link pointer that hold the address, bits 31
/// to 5.
///
/// [EHCI p:47 s:3.6.1] Bits 31:5 hold the address of the next data object; the object is 32-byte aligned.
pub const LINK_ADDRESS_BITS: u32 = !0x1F;

/// The offset of the endpoint characteristics word in a queue head.
///
/// [EHCI p:46 s:3.6] Figure 3-7 puts the endpoint characteristics at 07-04H of a queue head.
pub const QH_CHARACTERISTICS: u64 = 0x4;

/// The Nak Count Reload field of the endpoint characteristics, bits 31
/// to 28.
///
/// [EHCI p:47 s:3.6.2] Bits 31:28 are the Nak Count Reload (RL) value.
pub const QH_RL_BITS: u32 = 0xF000_0000;

/// The offset of the overlay token word in a queue head.
///
/// [EHCI p:46 s:3.6] Figure 3-7 puts the token of the transfer overlay at 1B-18H of a queue head.
pub const QH_TOKEN: u64 = 0x18;

/// The length of a queue head in the 32-bit layout.
///
/// [EHCI p:46 s:3.6] Figure 3-7 gives a queue head the words from 03-00H to 2F-2CH.
pub const QH_BYTES: u64 = 0x30;

/// The length of an iTD in the 32-bit layout.
///
/// [EHCI p:33 s:3.3] Figure 3-4 gives an iTD the words from 03-00H to 3F-3CH.
pub const ITD_BYTES: u64 = 0x40;

/// The page that no structure of a schedule may cross.
///
/// [EHCI p:31 s:3] Software must keep each data structure that the controller can reach inside one 4K page.
pub const SCHEDULE_PAGE_BYTES: u64 = 0x1000;

/// The Active bit of a token's status field.
///
/// [EHCI p:43 s:3.5.3] Bit 7 of the token is Active; software sets it to enable the execution of transactions.
pub const TOKEN_ACTIVE: u32 = 1 << 7;

/// The Halted bit of a token's status field.
///
/// [EHCI p:44 s:3.5.3] Bit 6 of the token is Halted; the controller sets it when a serious error occurs.
pub const TOKEN_HALTED: u32 = 1 << 6;

/// The initial value of USBSTS.
///
/// [EHCI p:21 s:2.3.2] The default value is 00001000h.
pub const USBSTS_RESET_VALUE: u32 = 0x0000_1000;

/// The initial value of USBINTR.
///
/// [EHCI p:22 s:2.3.3] The default value is 00000000h.
pub const USBINTR_RESET_VALUE: u32 = 0;

/// The reserved bits of USBINTR, bits 31 to 6.
///
/// [EHCI p:22 s:2.3.3] Bits 31:6 are reserved and should be zero. Bits 5:0 enable the interrupt of the USBSTS bit at the same position.
pub const USBINTR_RESERVED_BITS: u32 = 0xFFFF_FFC0;

/// The Frame List Rollover bit of USBSTS.
///
/// [EHCI p:21 s:2.3.2] Bit 3 is Frame List Rollover. The controller sets it when the Frame List Index rolls over to zero.
pub const USBSTS_FLR: u32 = 1 << 3;

/// The USB Interrupt (USBINT) bit of USBSTS.
///
/// [EHCI p:22 s:2.3.2] Bit 0 is USBINT. The controller sets it when a transaction retires a transfer descriptor whose IOC bit is set, or when it detects a short packet.
pub const USBSTS_USBINT: u32 = 1 << 0;

/// The USB Error Interrupt (USBERRINT) bit of USBSTS.
///
/// [EHCI p:22 s:2.3.2] Bit 1 is USBERRINT. The controller sets it when the completion of a USB transaction results in an error condition.
pub const USBSTS_USBERRINT: u32 = 1 << 1;

/// The Host System Error bit of USBSTS.
///
/// [EHCI p:21 s:2.3.2] Bit 4 is Host System Error. The controller sets it when a serious error occurs during a host system access.
pub const USBSTS_HSE: u32 = 1 << 4;

/// The Port Change Detect bit of USBSTS. The USBINTR bit at the same
/// position enables its interrupt.
///
/// [EHCI p:22 s:2.3.2] Bit 2 is Port Change Detect. The controller sets it when a port whose Port Owner bit is 0 has a change bit transition from 0 to 1.
/// [EHCI p:23 s:2.3.3] Bit 2 of USBINTR is Port Change Interrupt Enable.
pub const USBSTS_PCD: u32 = 1 << 2;

/// The offset of CONFIGFLAG from the operational base.
///
/// [EHCI p:25 s:2.3.8] CONFIGFLAG is at operational base + 40h. Only the first power-up and a host controller reset reset it.
pub const CONFIGFLAG: u64 = 0x40;

/// The initial value of CONFIGFLAG.
///
/// [EHCI p:25 s:2.3.8] The default value is 00000000h.
pub const CONFIGFLAG_RESET_VALUE: u32 = 0;

/// The Configure Flag bit of CONFIGFLAG. The other bits are reserved.
///
/// [EHCI p:25 s:2.3.8] Bit 0 is the Configure Flag: at 1, the port routing logic routes each port to this controller. Bits 31:1 should be set to 0.
pub const CONFIGFLAG_CF: u32 = 1;

/// The offset of PORTSC of port 1 from the operational base. PORTSC of
/// port n is at this offset plus 4 * (n - 1).
///
/// [EHCI p:26 s:2.3.9] PORTSC is at operational base + 44h + 4 * (Port Number - 1).
pub const PORTSC: u64 = 0x44;

/// The number of ports of each controller of [`EHCI_CONTROLLERS`]: the
/// N_PORTS field of HCSPARAMS.
///
/// The capture [`super::device_register::DEVICE_REGISTER_CAPTURE`] gives
/// the kernel's copy of the low 4 bits of HCSPARAMS as 2 for each
/// controller.
///
/// [EHCI p:15 s:2.2.3] Bits 3:0 of HCSPARAMS are N_PORTS, the number of physical downstream ports.
pub const EHCI_PORTS: usize = 2;

/// The Current Connect Status bit of PORTSC.
///
/// [EHCI p:30 s:2.3.9] Bit 0 is Current Connect Status: 1 when a device is present on the port. It is 0 while Port Power is 0.
pub const PORTSC_CCS: u32 = 1 << 0;

/// The Port Enabled bit of PORTSC.
///
/// [EHCI p:29 s:2.3.9] Bit 2 is Port Enabled. Only the host controller sets it, when the reset sequence finds a high-speed device.
pub const PORTSC_PED: u32 = 1 << 2;

/// The Over-current Active bit of PORTSC.
///
/// [EHCI p:29 s:2.3.9] Bit 4 is Over-current Active: 1 while the port has an over-current condition.
pub const PORTSC_OCA: u32 = 1 << 4;

/// The Suspend bit of PORTSC.
///
/// [EHCI p:28 s:2.3.9] Bit 7 is Suspend. A port is in the suspend state only while Port Enabled is 1.
pub const PORTSC_SUSPEND: u32 = 1 << 7;

/// The Port Reset bit of PORTSC.
///
/// [EHCI p:28 s:2.3.9] Bit 8 is Port Reset. Software writes 1 to start the bus reset sequence and 0 to end it.
pub const PORTSC_PR: u32 = 1 << 8;

/// The Line Status field of PORTSC.
///
/// [EHCI p:28 s:2.3.9] Bits 11:10 are Line Status, the logical levels of D+ and D-.
pub const PORTSC_LINE_STATUS: u32 = 0x0000_0C00;

/// The Port Power bit of PORTSC.
///
/// [EHCI p:27 s:2.3.9] Bit 12 is Port Power. It is a read-only 1 when HCSPARAMS gives PPC = 0, and the setting of the port's power switch when PPC = 1.
pub const PORTSC_PP: u32 = 1 << 12;

/// The Port Owner bit of PORTSC.
///
/// [EHCI p:27 s:2.3.9] Bit 13 is Port Owner. It goes to 0 when the Configure Flag changes from 0 to 1, and it is 1 whenever the Configure Flag is 0.
pub const PORTSC_PO: u32 = 1 << 13;

/// The value of PORTSC after a host controller reset, with Port Power 0.
/// Port Power is the inverse of PPC.
///
/// [EHCI p:26 s:2.3.9] A host controller reset resets PORTSC. Its default is 00002000h with PPC = 1 and 00003000h with PPC = 0.
pub const PORTSC_RESET_VALUE: u32 = 0x0000_2000;

/// A load of PORTSC of any port by one kernel instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciPortRead {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The effective address of the instruction that makes the load.
    pub reader: u64,
    /// The bits of the loaded word that the code uses.
    pub kept: u32,
}

/// The loads of PORTSC that the kernel makes at each port of each
/// controller of [`EHCI_CONTROLLERS`].
///
/// The function at [OFW-4.93 lv2_kernel a:0x8000000000243898] gets the
/// port number in the low byte of r4. It loads PORTSC of that port once
/// and builds a port status in the halfword at r5
/// [OFW-4.93 lv2_kernel a:0x80000000002438C4-0x8000000000243A64]. The
/// status takes one bit from each of Current Connect Status, Port
/// Enabled, Over-current Active, Suspend, Port Reset and Port Power.
pub const EHCI_PORT_READERS: &[EhciPortRead] = &[EhciPortRead {
    firmware: "4.93",
    // [OFW-4.93 lv2_kernel a:0x80000000002438DC] lwz r3,68(r9).
    reader: 0x8000_0000_0024_38DC,
    kept: PORTSC_CCS | PORTSC_PED | PORTSC_OCA | PORTSC_SUSPEND | PORTSC_PR | PORTSC_PP,
}];

/// The Connect Status Change bit of PORTSC.
///
/// [EHCI p:29 s:2.3.9] Bit 1 is Connect Status Change, R/WC: software clears it by writing a 1.
pub const PORTSC_CSC: u32 = 1 << 1;

/// The Port Enable/Disable Change bit of PORTSC.
///
/// [EHCI p:29 s:2.3.9] Bit 3 is Port Enable/Disable Change, R/WC: software clears it by writing a 1.
pub const PORTSC_PEC: u32 = 1 << 3;

/// The Over-current Change bit of PORTSC.
///
/// [EHCI p:29 s:2.3.9] Bit 5 is Over-current Change, R/WC: software clears it by writing a 1.
pub const PORTSC_OCC: u32 = 1 << 5;

/// The change bits of PORTSC. A store of 1 to one of them clears it.
pub const PORTSC_CHANGE_BITS: u32 = PORTSC_CSC | PORTSC_PEC | PORTSC_OCC;

/// A load of PORTSC of any port and the store that writes the loaded word
/// back with some bits set, by two kernel instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciPortBitSet {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The effective address of the instruction that makes the load.
    pub reader: u64,
    /// The effective address of the store instruction.
    pub store: u64,
    /// The bits that the code tests in the loaded word and sets before
    /// the store. The store writes each other bit back unchanged.
    pub bits: u32,
}

/// The loads of PORTSC that the kernel writes back with Port Power set, at
/// each port of each controller of [`EHCI_CONTROLLERS`].
///
/// The function at [OFW-4.93 lv2_kernel a:0x8000000000243BE8] gets the
/// port number in r4. It loads PORTSC of that port once. When Port Power
/// is 0, it stores the loaded word back with Port Power set
/// [OFW-4.93 lv2_kernel a:0x8000000000243C18-0x8000000000243C2C].
pub const EHCI_PORT_POWER_SETS: &[EhciPortBitSet] = &[EhciPortBitSet {
    firmware: "4.93",
    // [OFW-4.93 lv2_kernel a:0x8000000000243C18] lwz r9,68(r4).
    reader: 0x8000_0000_0024_3C18,
    // [OFW-4.93 lv2_kernel a:0x8000000000243C2C] stw r0,68(r4).
    store: 0x8000_0000_0024_3C2C,
    bits: PORTSC_PP,
}];

/// An EHCI host controller in the MMIO of a system bus device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciController {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the controller's device.
    pub bus: u64,
    /// The device id of the controller's device.
    pub device: u64,
    /// The bus address of the controller's MMIO region, as
    /// [`crate::lv1::device_bus::MMIO_REGIONS`] gives it.
    pub region: u64,
    /// The offset of the operational registers from the region: the
    /// capability length.
    pub operational: u64,
    /// The Port Power Control bit of the controller's HCSPARAMS, or
    /// `None` when no source gives it.
    pub port_power_control: Option<bool>,
}

/// The EHCI controllers whose registers the kernel's reset accesses.
///
/// The capture [`super::device_register::DEVICE_REGISTER_CAPTURE`] gives
/// the capability length 0x10 of each controller as the offset that the
/// kernel keeps. The capture [`EHCI_HCSPARAMS_CAPTURE`] gives PPC = 1 for
/// the controller of device 1. No source gives PPC for device 2.
pub const EHCI_CONTROLLERS: &[EhciController] = &[
    EhciController {
        firmware: "4.93",
        bus: 1,
        device: 1,
        region: 0x381_0000,
        operational: 0x10,
        port_power_control: Some(true),
    },
    EhciController {
        firmware: "4.93",
        bus: 1,
        device: 2,
        region: 0x382_0000,
        operational: 0x10,
        port_power_control: None,
    },
];

/// The Port Power Control bit of HCSPARAMS.
///
/// [EHCI p:15 s:2.2.3] Bit 4 of HCSPARAMS is Port Power Control (PPC). At 1 the ports have power switches, and at 0 they have none.
pub const HCSPARAMS_PPC: u32 = 1 << 4;

/// The console capture of the capability registers word that holds
/// HCSPARAMS, of the controller of device 1 of bus 1.
///
/// The value is the capture's ID in the microtest suite. Its README gives
/// the method.
pub const EHCI_HCSPARAMS_CAPTURE: &str = "lv2_ehci_hcsparams";

/// A load of an operational register by one kernel instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciRegisterRead {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The offset of the register from the operational base.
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

/// The loads of the operational registers that the kernel's controller
/// reset makes, at each controller of [`EHCI_CONTROLLERS`].
///
/// The function at [OFW-4.93 lv2_kernel a:0x80000000002422B4] holds the
/// operational base in r11. It does these steps in this order:
/// 1. It stores 0 to USBINTR [OFW-4.93 lv2_kernel a:0x80000000002422DC].
/// 2. It clears Run/Stop in USBCMD
///    [OFW-4.93 lv2_kernel a:0x80000000002422E0-0x80000000002422F0].
/// 3. It polls HCHalted in USBSTS
///    [OFW-4.93 lv2_kernel a:0x80000000002422F4-0x8000000000242334].
/// 4. It sets HCRESET in USBCMD
///    [OFW-4.93 lv2_kernel a:0x8000000000242338-0x8000000000242344].
/// 5. It polls HCRESET until it is 0
///    [OFW-4.93 lv2_kernel a:0x8000000000242348-0x8000000000242380].
///
/// The table holds the first load of each poll only. The load of USBCMD
/// before the HCRESET store keeps Run/Stop, so that load gets its word
/// only while Run/Stop is known.
///
/// The table also holds the load of USBCMD after the controller start,
/// which writes the word back with Periodic Schedule Enable set
/// [OFW-4.93 lv2_kernel a:0x8000000000245ECC-0x8000000000245ED4].
///
/// It also holds the load of CONFIGFLAG after the USBINTR store, which
/// writes the word back with the Configure Flag set
/// [OFW-4.93 lv2_kernel a:0x8000000000245EDC-0x8000000000245EE4].
pub const EHCI_RESET_READERS: &[EhciRegisterRead] = &[
    EhciRegisterRead {
        firmware: "4.93",
        register: USBCMD,
        // [OFW-4.93 lv2_kernel a:0x80000000002422E0] lwz r0,0(r11); the
        // rlwinm at +0x2E8 clears bit 0 and the stw at +0x2F0 stores r0.
        reader: 0x8000_0000_0024_22E0,
        kept: 0,
        passes: !USBCMD_RS,
        // [OFW-4.93 lv2_kernel a:0x80000000002422F0] stw r0,0(r11).
        writer: Some(0x8000_0000_0024_22F0),
    },
    EhciRegisterRead {
        firmware: "4.93",
        register: USBSTS,
        // [OFW-4.93 lv2_kernel a:0x80000000002422F4] lwz r9,4(r11); the
        // rlwinm at +0x300 keeps bit 12 only.
        reader: 0x8000_0000_0024_22F4,
        kept: USBSTS_HCHALTED,
        passes: 0,
        writer: None,
    },
    EhciRegisterRead {
        firmware: "4.93",
        register: USBCMD,
        // [OFW-4.93 lv2_kernel a:0x8000000000242338] lwz r0,0(r11); the
        // ori at +0x340 sets bit 1 and the stw at +0x344 stores r0.
        reader: 0x8000_0000_0024_2338,
        kept: USBCMD_RS,
        passes: !USBCMD_HCRESET,
        // [OFW-4.93 lv2_kernel a:0x8000000000242344] stw r0,0(r11).
        writer: Some(0x8000_0000_0024_2344),
    },
    EhciRegisterRead {
        firmware: "4.93",
        register: USBCMD,
        // [OFW-4.93 lv2_kernel a:0x8000000000242348] lwz r9,0(r11); the
        // rlwinm at +0x34C keeps bit 1 only.
        reader: 0x8000_0000_0024_2348,
        kept: USBCMD_HCRESET,
        passes: 0,
        writer: None,
    },
    EhciRegisterRead {
        firmware: "4.93",
        register: USBCMD,
        // [OFW-4.93 lv2_kernel a:0x8000000000245ECC] lwz r9,0(r10) after
        // the start store; the ori at +0xED0 sets bit 4 and the stw at
        // +0xED4 stores r9. The row keeps Run/Stop, as the load before
        // the HCRESET store does, so the load gets its word only while
        // Run/Stop is known and no store passes Run/Stop back.
        reader: 0x8000_0000_0024_5ECC,
        kept: USBCMD_RS,
        passes: !USBCMD_PSE,
        // [OFW-4.93 lv2_kernel a:0x8000000000245ED4] stw r9,0(r10).
        writer: Some(0x8000_0000_0024_5ED4),
    },
    EhciRegisterRead {
        firmware: "4.93",
        register: CONFIGFLAG,
        // [OFW-4.93 lv2_kernel a:0x8000000000245EDC] lwz r0,64(r10) after
        // the USBINTR store; the ori at +0xEE0 sets bit 0 and the stw at
        // +0xEE4 stores r0.
        reader: 0x8000_0000_0024_5EDC,
        kept: 0,
        passes: !CONFIGFLAG_CF,
        // [OFW-4.93 lv2_kernel a:0x8000000000245EE4] stw r0,64(r10).
        writer: Some(0x8000_0000_0024_5EE4),
    },
];

/// A store of a whole word to a PS3 setup register by one kernel
/// instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciSetupStore {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The offset of the register from the operational base.
    pub register: u64,
    /// The effective address of the store instruction.
    pub store: u64,
    /// The stored word.
    pub value: u32,
}

/// The stores to the PS3 setup registers that the kernel makes after its
/// controller reset, at each controller of [`EHCI_CONTROLLERS`].
///
/// The reset at [OFW-4.93 lv2_kernel a:0x80000000002422B4] returns to
/// the caller, which calls the register write helper at
/// [OFW-4.93 lv2_kernel a:0x800000000023F924] two times:
/// 1. with offset 0x94 and the word 0x01000020
///    [OFW-4.93 lv2_kernel a:0x8000000000245998-0x80000000002459AC];
/// 2. with offset 0x9C and the word 1
///    [OFW-4.93 lv2_kernel a:0x80000000002459B0-0x80000000002459C0].
///
/// The helper stores the word at the region's mapping plus the offset,
/// so each offset is the capability length plus the register's offset.
/// Linux `drivers/usb/host/ehci-ps3.c`, `ps3_ehci_setup_insnreg`, writes
/// the same two words to the same two registers in the same order.
pub const EHCI_SETUP_STORES: &[EhciSetupStore] = &[
    EhciSetupStore {
        firmware: "4.93",
        register: INSNREG01,
        // [OFW-4.93 lv2_kernel a:0x800000000023F964] stwx r6,r5,r9.
        store: 0x8000_0000_0023_F964,
        value: INSNREG01_BURST_COUNTS,
    },
    EhciSetupStore {
        firmware: "4.93",
        register: INSNREG03,
        // [OFW-4.93 lv2_kernel a:0x800000000023F964] stwx r6,r5,r9.
        store: 0x8000_0000_0023_F964,
        value: INSNREG03_BURST_ENABLE,
    },
];

/// A load of a PS3 setup register and the store that writes the loaded
/// word back with some bits set, by two kernel instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciSetupBitSet {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The offset of the register from the operational base.
    pub register: u64,
    /// The effective address of the instruction that makes the load.
    pub reader: u64,
    /// The effective address of the store instruction.
    pub store: u64,
    /// The bits that the code sets in the loaded word before the store.
    /// The store writes each other bit back unchanged.
    pub bits: u32,
}

/// The loads of the PS3 setup registers that the kernel writes back with
/// bits set, at each controller of [`EHCI_CONTROLLERS`].
///
/// The kernel does these steps when the word that it compares with
/// 0x300100 is greater
/// [OFW-4.93 lv2_kernel a:0x80000000002459C8-0x80000000002459DC]
/// [OFW-4.93 lv2_kernel a:0x8000000000245F00-0x8000000000245F34]:
/// 1. It calls the register read helper with offset 0x98. The helper
///    loads the word and stores it to a stack slot of the caller
///    [OFW-4.93 lv2_kernel a:0x800000000023F9E8-0x800000000023F9EC].
/// 2. It loads the slot and sets bit 0x800.
/// 3. It calls the register write helper with offset 0x98 and that word.
///
/// The code compares no bit of the loaded word. After step 3, the
/// function does not load the slot again. So the run can give the load
/// a word with no known bit, and the store writes that word back.
///
/// The reader keeps no bit, so it answers each load of the helper, from
/// any caller. The kernel calls the read helper only at step 1
/// [OFW-4.93 lv2_kernel a:0x8000000000245F10].
pub const EHCI_SETUP_BIT_SETS: &[EhciSetupBitSet] = &[EhciSetupBitSet {
    firmware: "4.93",
    register: INSNREG02,
    // [OFW-4.93 lv2_kernel a:0x800000000023F9E8] lwzx r0,r5,r11.
    reader: 0x8000_0000_0023_F9E8,
    // [OFW-4.93 lv2_kernel a:0x800000000023F964] stwx r6,r5,r9.
    store: 0x8000_0000_0023_F964,
    bits: INSNREG02_KERNEL_BIT,
}];

/// A store of the bus address of a schedule to a schedule address
/// register by one kernel instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EhciAddressStore {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The offset of the register from the operational base.
    pub register: u64,
    /// The effective address of the store instruction.
    pub store: u64,
}

/// The stores of a schedule address that the kernel makes after its
/// controller reset, at each controller of [`EHCI_CONTROLLERS`].
///
/// For each row, the kernel calls the function at
/// [OFW-4.93 lv2_kernel a:0x80000000002400E0] with a structure of its
/// DMA pool. With r5 = 0, that function returns the structure's offset in
/// the pool plus the pool's bus address
/// [OFW-4.93 lv2_kernel a:0x8000000000240104-0x8000000000240130]. The
/// kernel then stores the returned word to the row's register. So the
/// kernel computes each stored word from its own state.
///
/// Linux `drivers/usb/host/ehci-hcd.c`, `ehci_run`, also writes the DMA
/// address of the periodic frame list to PERIODICLISTBASE, and the DMA
/// address of the first queue head of the asynchronous list to
/// ASYNCLISTADDR.
pub const EHCI_ADDRESS_STORES: &[EhciAddressStore] = &[
    // The first of two queue heads that the kernel links to each other
    // [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245CDC].
    EhciAddressStore {
        firmware: "4.93",
        register: ASYNCLISTADDR,
        // [OFW-4.93 lv2_kernel a:0x8000000000245CEC] stw r3,24(r28). The
        // ld at [OFW-4.93 lv2_kernel a:0x8000000000245CC4] loads r28 from
        // +128 of the kernel's state, which holds the operational base
        // [OFW-4.93 lv2_kernel a:0x8000000000245914-0x8000000000245924].
        store: 0x8000_0000_0024_5CEC,
    },
    // The periodic frame list: the structure in r24 at the call
    // [OFW-4.93 lv2_kernel a:0x8000000000245E54-0x8000000000245E64].
    EhciAddressStore {
        firmware: "4.93",
        register: PERIODICLISTBASE,
        // [OFW-4.93 lv2_kernel a:0x8000000000245E6C] stw r3,20(r29). The
        // ld at [OFW-4.93 lv2_kernel a:0x8000000000245E4C] loads r29 from
        // +128 of the kernel's state, which holds the operational base.
        store: 0x8000_0000_0024_5E6C,
    },
];

#[cfg(test)]
#[path = "tests/ehci_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ehci_address_store_tests.rs"]
mod address_store_tests;

#[cfg(test)]
#[path = "tests/ehci_periodic_store_tests.rs"]
mod periodic_store_tests;

#[cfg(test)]
#[path = "tests/ehci_setup_tests.rs"]
mod setup_tests;

#[cfg(test)]
#[path = "tests/ehci_bit_set_tests.rs"]
mod bit_set_tests;

#[cfg(test)]
#[path = "tests/ehci_port_tests.rs"]
mod port_tests;

#[cfg(test)]
#[path = "tests/ehci_hcsparams_console_tests.rs"]
mod hcsparams_console_tests;
