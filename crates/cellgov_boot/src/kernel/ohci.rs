//! The operational registers of the OpenHCI companion controllers in a
//! kernel run, and the rule that applies a store to them.
//!
//! The run models these registers of each controller of
//! [`OHCI_CONTROLLERS`] as register words:
//! - HcControl and HcCommandStatus;
//! - HcInterruptStatus;
//! - HcInterruptEnable and HcInterruptDisable, which hold the same word;
//! - HcHCCA, HcControlHeadED and HcBulkHeadED, the pointer registers;
//! - HcRhDescriptorA and HcRhDescriptorB, the Root Hub descriptor;
//! - HcFmInterval and HcPeriodicStart, the frame timing registers;
//! - HcFmNumber, the frame number, which moves with guest time while the
//!   controller runs ([`frame`]).
//!
//! No source gives their state when the kernel starts. So each word starts
//! with no known bit, except these bits:
//! - the low bits of a pointer register, which always read as 0;
//! - DeviceType of HcRhDescriptorA, which always reads as 0;
//! - NumberDownstreamPorts of HcRhDescriptorA, when
//!   [`OHCI_ROOT_HUB_PORTS`] gives the controller's count;
//! - UnrecoverableError of HcInterruptStatus, a known 0 by the declared
//!   configuration of the machine ([`initial_words`]).
//!
//! No store or reset makes a reserved bit known. The rule accepts only
//! these stores, and a refused store stops the run:
//! - a store to HcInterruptStatus that the code sets itself. It makes each
//!   status bit that it writes as 1 a known 0, or unknown when the
//!   controller can set the bit again;
//! - a store to HcInterruptEnable that the code sets itself. It makes
//!   each enable bit that it writes as 1 a known 1;
//! - a store to HcInterruptDisable that the code sets itself. It makes
//!   each enable bit that it writes as 1 a known 0;
//! - a store to HcCommandStatus of HostControllerReset alone. The software
//!   reset ends at the store;
//! - a store to HcControl while each interrupt source enable is a known 0,
//!   when the store sets no list bit, keeps or writes USBRESET to the
//!   functional state, and sets none of the bits above it;
//! - the start: a store to HcControl that moves the controller from
//!   USBRESET to USBOPERATIONAL over an idle periodic schedule
//!   ([`start_controller`]);
//! - a store to a pointer register, a Root Hub descriptor register or a
//!   frame timing register that the code sets itself, while the functional
//!   state is a known USBRESET.
//!
//! [`request`] is the line of each controller's register file, which the
//! run routes to the controller's device interrupt.
//!
//! The count of HcFmNumber also decides these values. The run does not
//! model them, and each use of one stops the run:
//! - StartofFrame and FrameNumberOverflow of HcInterruptStatus stay
//!   unknown while the controller runs. Their interrupts need an event at a
//!   frame boundary, and the run has no such event;
//! - HccaFrameNumber in guest memory. The controller owns its bytes, so no
//!   load gets a number that differs from HcFmNumber;
//! - HcFmRemaining, which is no word of the file.
//!
//! A load of HcFmNumber that uses its reserved bits also stops the run
//! ([`OHCI_FRAME_NUMBER_READERS`]).
//!
//! After the registers, two words hold the guest tick of the start. After
//! them, each file holds a walk record: the bytes that a walk of the
//! periodic schedule read. Each of these changes forgets the walk and makes
//! HcFmNumber unknown:
//! - a write to a recorded byte, also one that stores the same value;
//! - a start of another controller that claims a recorded byte.
//!
//! The memory refuses a change to the DMA windows of a running controller.
//! A software reset, or a store that sets USBRESET, empties the record.
//!
//! After the record, two words name the HCCA of a running controller. The
//! start sets them, and no later store changes them. The controller owns
//! the HCCA bytes that it writes as it runs, and the memory refuses each
//! guest load or store and each host write that touches them ([`owned`]).
//!
//! Facts: `topic:hw.ohci.frame_number`.
//!
//! [`OHCI_CONTROLLERS`]: cellgov_ps3_abi::hw::ohci::OHCI_CONTROLLERS
//! [`OHCI_ROOT_HUB_PORTS`]: cellgov_ps3_abi::hw::ohci::OHCI_ROOT_HUB_PORTS

use std::collections::BTreeSet;

use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, Line, MemError, OwnedBytes, RegisterExpiry,
    RegisterPassBack, RegisterRule, RegisterStore, RegisterWord,
};
use cellgov_ps3_abi::hw::ohci::{
    FM_INTERVAL_FI, FM_INTERVAL_FI_NOMINAL, FM_INTERVAL_WRITABLE, HCCA_FRAME_NUMBER, HCCA_RESERVED,
    HCCA_RESERVED_BYTES, HCFS_USB_OPERATIONAL, HCFS_USB_RESET, HCFS_USB_SUSPEND, HC_BULK_HEAD_ED,
    HC_COMMAND_STATUS, HC_COMMAND_STATUS_BLF, HC_COMMAND_STATUS_CLF, HC_COMMAND_STATUS_DEFINED,
    HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_CONTROL_BLE, HC_CONTROL_CBSR, HC_CONTROL_CLE,
    HC_CONTROL_DEFINED, HC_CONTROL_HCFS, HC_CONTROL_HEAD_ED, HC_CONTROL_IE, HC_CONTROL_IR,
    HC_CONTROL_PLE, HC_CONTROL_RWC, HC_CONTROL_RWE, HC_FM_INTERVAL, HC_FM_NUMBER, HC_HCCA,
    HC_HCCA_BASE, HC_HEAD_ED_POINTER, HC_INTERRUPT_DISABLE, HC_INTERRUPT_ENABLE, HC_INTERRUPT_FNO,
    HC_INTERRUPT_MIE, HC_INTERRUPT_OC, HC_INTERRUPT_RD, HC_INTERRUPT_RHSC, HC_INTERRUPT_SF,
    HC_INTERRUPT_SOURCES, HC_INTERRUPT_STATUS, HC_INTERRUPT_STATUS_DEFINED, HC_INTERRUPT_UE,
    HC_INTERRUPT_WDH, HC_PERIODIC_START, HC_RH_DESCRIPTOR_A, HC_RH_DESCRIPTOR_B, OHCI_CONTROLLERS,
    OHCI_ENABLE_STORES, OHCI_FRAME_NUMBER_READERS, OHCI_FRAME_STORES, OHCI_HALT_READERS,
    OHCI_HALT_STORES, OHCI_INTERRUPT_READERS, OHCI_OPERATIONAL_READERS, OHCI_POINTER_STORES,
    OHCI_RECLAIM_ENABLE_STORES, OHCI_ROOT_HUB_PORTS, OHCI_ROOT_HUB_READERS, OHCI_ROOT_HUB_STORES,
    OHCI_START_STORES, OHCI_STATUS_STORES, PERIODIC_START_WRITABLE, RH_A_DT, RH_A_NDP,
    RH_A_WRITABLE, RH_B_WRITABLE,
};
use cellgov_ps3_abi::lv1::partition::LPAR_ID_PME;
use cellgov_ps3_abi::lv1::repository::{field, first_field, lookup, RepositoryKey, SecondValue};

use super::machine_config::{MachineConfiguration, PortState, MACHINE};
use super::mmio_real::{DeviceMmioError, MmioTables};
use super::start_tick::START_TICK_WORDS;

#[path = "ohci_frame.rs"]
mod frame;

#[path = "ohci_walk.rs"]
mod walk;

use walk::CompanionMemory;

#[path = "ohci_record.rs"]
mod record;

#[cfg(test)]
#[path = "tests/ohci/ohci_rule_tests.rs"]
mod rule_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_pointer_rule_tests.rs"]
mod pointer_rule_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_status_rule_tests.rs"]
mod status_rule_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_routing_line_tests.rs"]
mod routing_line_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_owned_tests.rs"]
mod owned_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_status_clear_tests.rs"]
mod status_clear_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_reset_record_tests.rs"]
mod reset_record_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_start_tests.rs"]
mod start_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_port_config_tests.rs"]
mod port_config_tests;

/// The index of each register in a controller's register file.
const CONTROL: usize = 0;
const COMMAND: usize = 1;
const ENABLE: usize = 2;
const DISABLE: usize = 3;
const HCCA: usize = 4;
const CONTROL_HEAD: usize = 5;
const BULK_HEAD: usize = 6;
const RH_A: usize = 7;
const RH_B: usize = 8;
const FM_INTERVAL: usize = 9;
const PERIODIC_START: usize = 10;
const STATUS: usize = 11;
const FM_NUMBER: usize = 12;

/// The number of registers in a controller's register file.
const REGISTER_COUNT: usize = 13;

/// The index of the first word that holds the guest tick of the start. Each
/// store or change that ends the count of HcFmNumber makes the tick 0.
const STARTED_AT: usize = REGISTER_COUNT;

/// The most byte ranges that the walk record holds: one range for the
/// interrupt table, and one for each ED that a walk can reach
/// ([`walk::ED_WALK_LIMIT`]).
const RECORD_SLOTS: usize = 1 + walk::ED_WALK_LIMIT;

/// The words of one slot of the walk record.
const SLOT_WORDS: usize = 3;

/// The index of the first word of the walk record in a controller's
/// register file.
///
/// Each slot of the record holds one range of real addresses that a walk
/// read, in [`SLOT_WORDS`] words: bits 63:32 of the start, bits 31:0 of
/// the start, then the length. A slot of length 0 is empty. The filled
/// slots come first, in the order of their start, and no two of them
/// overlap or touch.
const RECORD: usize = STARTED_AT + START_TICK_WORDS;

/// The index of the first owned-range word of a controller's register
/// file, after the walk record.
///
/// The two words hold bits 63:32 and bits 31:0 of the real address of the
/// controller's HCCA. While both are wholly known, the controller owns the
/// HCCA bytes that it writes as it runs ([`owned`]). They start with no
/// known bit, so the controller starts owning no byte.
const OWNED: usize = RECORD + SLOT_WORDS * RECORD_SLOTS;

/// The number of words in a controller's register file: the registers,
/// the tick of the start, the walk record, then the two owned-range words.
const WORDS: usize = OWNED + 2;

/// The offset of each register of the file from the register base, in the
/// order of the indexes.
const REGISTERS: [u64; REGISTER_COUNT] = [
    HC_CONTROL,
    HC_COMMAND_STATUS,
    HC_INTERRUPT_ENABLE,
    HC_INTERRUPT_DISABLE,
    HC_HCCA,
    HC_CONTROL_HEAD_ED,
    HC_BULK_HEAD_ED,
    HC_RH_DESCRIPTOR_A,
    HC_RH_DESCRIPTOR_B,
    HC_FM_INTERVAL,
    HC_PERIODIC_START,
    HC_INTERRUPT_STATUS,
    HC_FM_NUMBER,
];

/// The state of each word of the file when the run declares it, in the
/// order of the indexes, under the machine configuration ([`MACHINE`]).
const INITIAL: [RegisterWord; WORDS] = initial_words(MACHINE);

/// The state of each word of the file when the run declares it under
/// `machine`. These bits are a known 0, and every other bit is unknown:
/// - the low bits of each pointer register;
/// - DeviceType of HcRhDescriptorA;
/// - UnrecoverableError of HcInterruptStatus, only while `machine`
///   declares that no unrecoverable error is pending before the kernel's
///   software reset.
///
/// [`declare_ohci`] also makes NumberDownstreamPorts known when a source
/// gives the controller's count.
///
/// The kernel's software reset does not clear UnrecoverableError, so the
/// state that `machine` declares is also the state after that reset.
///
/// The record words start with no known bit and a value of 0, so each slot
/// of the walk record is empty.
///
/// [OHCI p:124 s:7.4.1] DT has the reset value 0b and should always read 0.
/// [OHCI p:114 s:7.1.4] HCD clears UE after HC has been reset.
const fn initial_words(machine: MachineConfiguration) -> [RegisterWord; WORDS] {
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[HCCA] = RegisterWord {
        value: 0,
        known: !HC_HCCA_BASE,
    };
    words[CONTROL_HEAD] = RegisterWord {
        value: 0,
        known: !HC_HEAD_ED_POINTER,
    };
    words[BULK_HEAD] = words[CONTROL_HEAD];
    words[RH_A] = RegisterWord {
        value: 0,
        known: RH_A_DT,
    };
    if !machine.companion_error_before_reset {
        words[STATUS] = RegisterWord {
            value: 0,
            known: HC_INTERRUPT_UE,
        };
    }
    words
}

/// The list bits of HcControl: ControlBulkServiceRatio and the four list
/// enables.
const LIST_BITS: u32 =
    HC_CONTROL_CBSR | HC_CONTROL_PLE | HC_CONTROL_IE | HC_CONTROL_CLE | HC_CONTROL_BLE;

/// The bits of HcControl that a software reset sets to known values: the
/// list bits, the functional state and RemoteWakeupEnable.
const CONTROL_RESET: u32 = LIST_BITS | HC_CONTROL_HCFS | HC_CONTROL_RWE;

/// The bits of HcControl that a software reset leaves as they are:
/// InterruptRouting and RemoteWakeupConnected.
const CONTROL_KEPT: u32 = HC_CONTROL_IR | HC_CONTROL_RWC;

/// The bits of HcControl that a whole-word store of the code's own sets
/// while the commit can give them to the rule as passed back:
/// InterruptRouting, RemoteWakeupConnected and the reserved bits.
///
/// The rule accepts a store to HcControl only while no enabled source can
/// be pending:
/// - each interrupt source enable is a known 0;
/// - or the store is the start, after which each enabled source has a
///   known 0 status bit ([`start_controller`]).
///
/// A change of InterruptRouting then routes no interrupt. No modelled
/// behaviour reads RemoteWakeupConnected or a reserved bit. So the rule
/// keeps the state of each such bit, and that state holds for the store
/// that sets the bit.
const CONTROL_OVERWRITES: u32 = !CONTROL_RESET;

/// An OpenHCI controller whose registers the run declares.
#[derive(Debug, Clone, Copy)]
pub(super) struct Companion {
    /// The real address of the registers.
    pub(super) base: u64,
    /// The NumberDownstreamPorts value of the Root Hub, or `None` when no
    /// source gives it.
    pub(super) ports: Option<u32>,
    /// The device interrupt id of the controller.
    pub(super) interrupt: u64,
    /// The rule of the controller's register file, which reads the DMA
    /// windows of the controller's own device.
    pub(super) rule: RegisterRule,
    /// The expiry of the controller's register file, which reads the DMA
    /// windows of the controller's own device.
    pub(super) expiry: RegisterExpiry,
}

impl Companion {
    /// The real address of the lowest word of the controller's register
    /// file, which names the file's line.
    pub(super) fn line_base(&self) -> u64 {
        self.base + LOWEST_REGISTER
    }
}

/// The lowest offset of [`REGISTERS`].
const LOWEST_REGISTER: u64 = {
    let mut lowest = REGISTERS[0];
    let mut i = 1;
    while i < REGISTER_COUNT {
        if REGISTERS[i] < lowest {
            lowest = REGISTERS[i];
        }
        i += 1;
    }
    lowest
};

/// Each OpenHCI controller of `tables` at `firmware`, with these values:
/// - its port count from [`OHCI_ROOT_HUB_PORTS`];
/// - its interrupt id, the value v2 of the repository node of interrupt
///   0 of its device;
/// - its rule and its expiry, the entries of [`RULES`] and
///   `record::EXPIRIES` for its row of
///   [`OHCI_CONTROLLERS`].
///
/// # Errors
///
/// Returns the first of these that holds for the first controller that
/// has no such value:
/// - [`DeviceMmioError::NoOhciExpiry`] when no row of
///   [`OHCI_CONTROLLERS`] is its device at `firmware`;
/// - [`DeviceMmioError::NoRealAddress`] when its region has no real
///   address;
/// - [`DeviceMmioError::NoInterrupt`] when no repository node gives its
///   interrupt id.
pub(super) fn controllers_of(
    tables: MmioTables<'_>,
    firmware: &str,
) -> Result<Vec<Companion>, DeviceMmioError> {
    tables
        .ohci
        .iter()
        .filter(|c| c.firmware == firmware)
        .map(|c| {
            let no_row = || DeviceMmioError::NoOhciExpiry {
                firmware: firmware.to_owned(),
                bus: c.bus,
                device: c.device,
            };
            let expiry = record::expiry_of(firmware, c.bus, c.device).ok_or_else(no_row)?;
            let rule = rule_of(firmware, c.bus, c.device).ok_or_else(no_row)?;
            let base = tables.real(firmware, c.bus, c.device, c.region)?;
            let ports = OHCI_ROOT_HUB_PORTS
                .iter()
                .find(|p| (p.firmware, p.bus, p.device) == (firmware, c.bus, c.device))
                .map(|p| p.ports);
            let interrupt = device_interrupt(firmware, c.bus, c.device).ok_or_else(|| {
                DeviceMmioError::NoInterrupt {
                    firmware: firmware.to_owned(),
                    bus: c.bus,
                    device: c.device,
                }
            })?;
            Ok(Companion {
                base,
                ports,
                interrupt,
                rule,
                expiry,
            })
        })
        .collect()
}

/// The interrupt id of interrupt 0 of device `device` of bus `bus` in the
/// repository at `firmware`, or `None` when no node gives it. The bus nodes
/// are nodes of the policy module's partition.
fn device_interrupt(firmware: &str, bus: u64, device: u64) -> Option<u64> {
    let key = RepositoryKey {
        lpar: LPAR_ID_PME,
        n1: first_field(b"bus", bus),
        n2: field(b"dev", device),
        n3: field(b"intr", 0),
        n4: 0,
    };
    match lookup(&key, firmware)?.v2 {
        SecondValue::Given(id) => Some(id),
        SecondValue::Unobserved { .. } => None,
    }
}

/// Declares the registers of each controller of `controllers` as a
/// register file of `mem`, whose line is [`request`] and whose owner is
/// [`owned`]. After the registers, the file holds the tick of the start,
/// the walk record words and the owned-range words. The controller's expiry
/// forgets the walk ([`Companion::expiry`]).
///
/// The function also declares the clock of HcFmNumber
/// ([`frame::count_frames`]), and these at `firmware`:
/// - the readers of [`OHCI_HALT_READERS`], [`OHCI_ROOT_HUB_READERS`],
///   [`OHCI_OPERATIONAL_READERS`], [`OHCI_INTERRUPT_READERS`] and
///   [`OHCI_FRAME_NUMBER_READERS`], each with its gate when the row names
///   one;
/// - the store of each row of [`OHCI_HALT_STORES`], as a writer of its
///   register that overwrites [`CONTROL_OVERWRITES`] of HcControl;
/// - the store of each row of [`OHCI_POINTER_STORES`],
///   [`OHCI_ROOT_HUB_STORES`], [`OHCI_FRAME_STORES`],
///   [`OHCI_STATUS_STORES`], [`OHCI_ENABLE_STORES`],
///   [`OHCI_RECLAIM_ENABLE_STORES`] and [`OHCI_START_STORES`], as a writer of
///   its register.
///
/// # Errors
///
/// Returns the refusal of [`GuestMemory::declare_registers_with_line`],
/// [`GuestMemory::declare_register_owner`],
/// [`GuestMemory::declare_register_clock`],
/// [`GuestMemory::declare_register_reader`],
/// [`GuestMemory::declare_register_reader_gated`],
/// [`GuestMemory::declare_register_overwriter`] or
/// [`GuestMemory::declare_register_writer`]. The memory refuses a
/// register outside the controller's unmodelled span.
pub(super) fn declare_ohci(
    mem: &mut GuestMemory,
    firmware: &str,
    controllers: &[Companion],
) -> Result<(), MemError> {
    for &Companion {
        base,
        ports,
        rule,
        expiry,
        ..
    } in controllers
    {
        let mut initial = INITIAL;
        if let Some(ports) = ports {
            let word = &mut initial[RH_A];
            word.value |= ports & RH_A_NDP;
            word.known |= RH_A_NDP;
        }
        let words: [(u64, RegisterWord); REGISTER_COUNT] =
            std::array::from_fn(|i| (base + REGISTERS[i], initial[i]));
        mem.declare_registers_with_line(
            &words,
            WORDS - REGISTER_COUNT,
            rule,
            Some(expiry),
            request,
        )?;
        mem.declare_register_owner(base + REGISTERS[0], owned)?;
        mem.declare_register_clock(base + HC_FM_NUMBER, frame::count_frames)?;
        let reads = OHCI_HALT_READERS
            .iter()
            .chain(OHCI_ROOT_HUB_READERS)
            .chain(OHCI_OPERATIONAL_READERS)
            .chain(OHCI_INTERRUPT_READERS)
            .chain(OHCI_FRAME_NUMBER_READERS)
            .filter(|r| r.firmware == firmware);
        for read in reads {
            let real = base + read.register;
            let pass_back = read.writer.map(|store| RegisterPassBack {
                store,
                bits: read.passes,
            });
            match read.gate {
                Some(gate) => mem.declare_register_reader_gated(
                    real,
                    read.reader,
                    read.kept,
                    pass_back,
                    (base + gate.register, gate.bits),
                )?,
                None => mem.declare_register_reader(real, read.reader, read.kept, pass_back)?,
            }
        }
        let stores = OHCI_HALT_STORES.iter().filter(|s| s.firmware == firmware);
        for store in stores {
            let overwrites = if store.register == HC_CONTROL {
                CONTROL_OVERWRITES
            } else {
                0
            };
            mem.declare_register_overwriter(base + store.register, store.store, overwrites)?;
        }
        let writers = OHCI_POINTER_STORES
            .iter()
            .chain(OHCI_ROOT_HUB_STORES)
            .chain(OHCI_FRAME_STORES)
            .chain(OHCI_STATUS_STORES)
            .chain(OHCI_ENABLE_STORES)
            .chain(OHCI_RECLAIM_ENABLE_STORES)
            .chain(OHCI_START_STORES)
            .filter(|s| s.firmware == firmware);
        for store in writers {
            mem.declare_register_writer(base + store.register, store.store)?;
        }
    }
    Ok(())
}

/// The owner of a controller's register file: the bytes of its HCCA from
/// HccaFrameNumber to the end of the area reserved for the controller,
/// while the owned-range words name the HCCA ([`OWNED`]).
///
/// A running controller writes these bytes with no store by the code:
/// - HccaFrameNumber and HccaPad1 each frame;
/// - HccaDoneHead at the start of a frame after TDs retire;
/// - the reserved area, for its own use, which no source describes.
///
/// The run writes none of these bytes, so the memory never holds the
/// controller's values. Of these bytes, the count of HcFmNumber determines
/// only HccaFrameNumber. The controller first writes that number at the
/// first frame boundary. It writes no number at the start.
///
/// [OHCI p:35 s:4.4.2.2] At each frame the controller writes HccaFrameNumber before it reads an ED.
/// [OHCI p:91 s:6.3.3] The controller writes FrameNumber to HccaFrameNumber after the increment at each frame boundary.
/// [OHCI p:34 s:4.4.1] The controller sets HccaPad1 to 0 when it updates HccaFrameNumber, and writes its HcDoneHead to HccaDoneHead at the end of a frame.
///
/// The result is:
/// - [`OwnedBytes::Nothing`] while neither owned-range word has a known
///   bit, as the file declares them;
/// - the range while both words are wholly known;
/// - [`OwnedBytes::Unnamed`] otherwise, and for words of another length.
///   The memory refuses each change to such words.
fn owned(words: &[RegisterWord]) -> OwnedBytes {
    let Ok(words) = <&[RegisterWord; WORDS]>::try_from(words) else {
        return OwnedBytes::Unnamed;
    };
    let (high, low) = (words[OWNED], words[OWNED + 1]);
    if high.known == 0 && low.known == 0 {
        return OwnedBytes::Nothing;
    }
    if high.known != u32::MAX || low.known != u32::MAX {
        return OwnedBytes::Unnamed;
    }
    let hcca = u64::from(high.value) << 32 | u64::from(low.value);
    let length = HCCA_RESERVED + HCCA_RESERVED_BYTES - HCCA_FRAME_NUMBER;
    hcca.checked_add(HCCA_FRAME_NUMBER)
        .and_then(|start| ByteRange::new(GuestAddr::new(start), length))
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// The rule of each controller of
/// [`OHCI_CONTROLLERS`], in the
/// order of the table.
const RULES: [RegisterRule; OHCI_CONTROLLERS.len()] = [store_register::<0>, store_register::<1>];

/// The rule of the companion controller of device `device` of bus `bus` at
/// `firmware`, or `None` when no controller of
/// [`OHCI_CONTROLLERS`] is that
/// device.
///
/// It is the entry of [`RULES`] at the index of that controller, so it
/// reads guest memory through the DMA windows of that device only.
fn rule_of(firmware: &str, bus: u64, device: u64) -> Option<RegisterRule> {
    OHCI_CONTROLLERS.iter().zip(RULES).find_map(|(c, rule)| {
        ((c.firmware, c.bus, c.device) == (firmware, bus, device)).then_some(rule)
    })
}

/// The rule of the register file of the controller at index `C` of
/// [`OHCI_CONTROLLERS`]. The
/// rule refuses every store to a file of another length. Before each
/// store, the rule expires a walk record that no longer holds
/// ([`record::expire_record`]). The rule reads the machine configuration
/// of the run ([`MACHINE`]).
fn store_register<const C: usize>(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    store_register_under::<C>(words, index, store, dma, MACHINE)
}

/// The rule of [`store_register`] under the machine configuration
/// `machine`.
fn store_register_under<const C: usize>(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
    machine: MachineConfiguration,
) -> bool {
    let Ok(words) = <&mut [RegisterWord; WORDS]>::try_from(words) else {
        return false;
    };
    let controller = const { OHCI_CONTROLLERS[C] };
    let memory = CompanionMemory {
        dma,
        bus: controller.bus,
        device: controller.device,
    };
    record::expire_record(words, dma);
    match index {
        CONTROL => store_control(words, store, memory, machine),
        COMMAND => store_command(words, store, machine),
        ENABLE => store_enable(words, store),
        DISABLE => store_disable(words, store),
        HCCA | CONTROL_HEAD | BULK_HEAD => store_pointer(words, index, store),
        RH_A | RH_B => store_root_hub(words, index, store),
        FM_INTERVAL | PERIODIC_START => store_frame(words, index, store),
        STATUS => store_status(words, store, machine),
        _ => false,
    }
}

/// A store to HcInterruptStatus that the code sets itself.
///
/// Each defined status bit that the store writes as 1 becomes a known 0,
/// unless the controller can set it again with no later store
/// ([`settable_status`]). Such a bit becomes unknown. Each other bit keeps
/// its state, and a reserved bit stays unknown. The store clears status
/// bits only, so it raises no interrupt.
///
/// [OHCI p:113 s:7.1.4] HCD clears a bit by a write of 1 to it, and HCD cannot set a bit.
fn store_status(
    words: &mut [RegisterWord; WORDS],
    store: RegisterStore,
    machine: MachineConfiguration,
) -> bool {
    if store.own != u32::MAX {
        return false;
    }
    let cleared = store.value & HC_INTERRUPT_STATUS_DEFINED;
    let settable = settable_status(words, machine);
    let status = words[STATUS];
    words[STATUS] = RegisterWord {
        value: status.value & !cleared,
        known: (status.known | cleared) & !(cleared & settable),
    };
    true
}

/// The status bits that the frame counter sets as frames pass:
/// StartofFrame and FrameNumberOverflow.
///
/// [OHCI p:114 s:7.1.4] SF is set at the start of each frame, and FNO when the MSb of HcFmNumber toggles.
const FRAME_SOURCES: u32 = HC_INTERRUPT_SF | HC_INTERRUPT_FNO;

/// The status bits that the controller can set with no store by the code,
/// under the machine configuration `machine`. They are:
/// - no bit, while the functional state is a known USBRESET or a known
///   USBSUSPEND. The controller then processes no list and sends no SOF;
/// - otherwise, [`FRAME_SOURCES`];
/// - otherwise, while the walk record holds no range, also the walked
///   sources ([`record::WALKED_SOURCES`]). A walk on record shows that
///   the periodic schedule is idle and does not change;
/// - otherwise, while ControlListFilled or BulkListFilled is not a known
///   0, also the sources that a Control or Bulk list sets
///   ([`LIST_SOURCES`]). The walk covers only the periodic schedule;
/// - in each functional state, RD and RHSC while the ports of `machine`
///   are not idle ([`port_sources`]);
/// - in each functional state, UE while `machine` declares that an
///   unrecoverable error can occur before the kernel's software reset,
///   and the words show no software reset yet ([`reset_seen`]).
///
/// The controller does not set OC: OC follows only a store that sets
/// OwnershipChangeRequest, and the HcCommandStatus rule accepts
/// HostControllerReset alone.
///
/// [OHCI p:114 s:7.1.4] HC sets OC when HCD sets OwnershipChangeRequest in HcCommandStatus.
/// [OHCI p:89 s:6.2.2] In USBRESET, HC processes no list and sends no SOF.
/// [OHCI p:89 s:6.2.3] In USBSUSPEND, list processing is off.
/// [OHCI p:113 s:7.1.4] HC sets a status bit when its event occurs.
fn settable_status(words: &[RegisterWord; WORDS], machine: MachineConfiguration) -> u32 {
    let error_before_reset = if machine.companion_error_before_reset && !reset_seen(words) {
        HC_INTERRUPT_UE
    } else {
        0
    };
    let frame_sources = if processes_no_list(words) {
        0
    } else if !record::holds_walk(words) {
        FRAME_SOURCES | record::WALKED_SOURCES
    } else if known_zero(words[COMMAND], FILLED_LISTS) {
        FRAME_SOURCES
    } else {
        FRAME_SOURCES | LIST_SOURCES
    };
    frame_sources | port_sources(machine.ports) | error_before_reset
}

/// The status bits that the Root Hub ports in the state `ports` can set:
/// [`PORT_SOURCES`] while a port is not idle, and no bit otherwise.
const fn port_sources(ports: PortState) -> u32 {
    if ports.is_idle() {
        0
    } else {
        PORT_SOURCES
    }
}

/// Whether the words show a software reset of the controller.
///
/// HostControllerReset starts unknown, and only the software reset makes
/// it a known 0. The HcCommandStatus rule accepts no other store, so no
/// later store makes it unknown again.
fn reset_seen(words: &[RegisterWord; WORDS]) -> bool {
    known_zero(words[COMMAND], HC_COMMAND_STATUS_HCR)
}

/// The `HcCommandStatus` bits that let the controller process its Control and Bulk lists.
/// A known 0 from a software reset holds until a store sets it.
///
/// [OHCI p:112 s:7.1.3] As long as ControlListFilled is 0, HC does not start to process the Control list. HC sets it to 1 only when it finds a TD on the list.
/// [OHCI p:113 s:7.1.3] As long as BulkListFilled is 0, HC does not start to process the Bulk list. HC sets it to 1 only when it finds a TD on the list.
const FILLED_LISTS: u32 = HC_COMMAND_STATUS_CLF | HC_COMMAND_STATUS_BLF;

/// The status bits that the processing of a Control or Bulk list can set:
/// WritebackDoneHead, after a TD of the list retires, and
/// UnrecoverableError, after a fetch of the list meets a system error.
///
/// [OHCI p:114 s:7.1.4] HC sets WDH after it writes HcDoneHead to HccaDoneHead, and UE when it detects a system error not related to USB.
const LIST_SOURCES: u32 = HC_INTERRUPT_WDH | HC_INTERRUPT_UE;

/// The status bits that a Root Hub port with a device or an over-current
/// can set. A change of the port's status sets RootHubStatusChange, and
/// only a device's resume signaling sets ResumeDetected. An idle port
/// signals no resume and changes no Root Hub status.
///
/// [OHCI p:114 s:7.1.4] HC sets RD when a device on the USB starts to assert resume signaling.
/// [OHCI p:107 s:6.5.7] HC sets RHSC on each change of a bit of HcRhStatus or HcRhPortStatus.
const PORT_SOURCES: u32 = HC_INTERRUPT_RD | HC_INTERRUPT_RHSC;

/// Whether the functional state of HcControl is a known USBRESET or a
/// known USBSUSPEND. The controller then processes no list, sends no SOF
/// and writes no HCCA byte.
fn processes_no_list(words: &[RegisterWord; WORDS]) -> bool {
    let control = words[CONTROL];
    let state = control.value & HC_CONTROL_HCFS;
    control.known & HC_CONTROL_HCFS == HC_CONTROL_HCFS
        && (state == HCFS_USB_RESET || state == HCFS_USB_SUSPEND)
}

/// The interrupt sources that can raise the host bus interrupt: every
/// source except OwnershipChange, which always raises the System
/// Management Interrupt.
///
/// [OHCI p:114 s:7.1.4] OC, when unmasked, always generates a System Management Interrupt immediately.
const HOST_BUS_SOURCES: u32 = HC_INTERRUPT_SOURCES & !HC_INTERRUPT_OC;

/// The host bus interrupt request line that the words of a controller's
/// register file give. It is the line of the file.
///
/// The result is:
/// - [`Line::Low`] when MasterInterruptEnable is a known 0;
/// - [`Line::Low`] when each source other than OwnershipChange has a
///   known 0 in its status bit or its enable bit;
/// - [`Line::Low`] when InterruptRouting is a known 1, because each
///   interrupt then goes to the System Management Interrupt;
/// - [`Line::High`] when InterruptRouting is a known 0, and
///   MasterInterruptEnable and the status and enable bits of one source
///   other than OwnershipChange are each a known 1;
/// - [`Line::Unknown`] otherwise, and for words of another length.
///
/// [OHCI p:113 s:7.1.4] A set status bit generates an interrupt when its enable bit and MIE are set.
/// [OHCI p:115 s:7.1.5] HC requests an interrupt only when a status bit, its enable bit and MIE are all set.
/// [OHCI p:111 s:7.1.2] IR clear routes interrupts to the host bus interrupt, and IR set routes them to the System Management Interrupt.
pub(super) fn request(words: &[RegisterWord]) -> Line {
    let Ok(words) = <&[RegisterWord; WORDS]>::try_from(words) else {
        return Line::Unknown;
    };
    let (status, enable, control) = (words[STATUS], words[ENABLE], words[CONTROL]);
    let zero = |word: RegisterWord, bits: u32| word.known & !word.value & bits;
    let one = |word: RegisterWord, bits: u32| word.known & word.value & bits;
    if zero(enable, HC_INTERRUPT_MIE) != 0 {
        return Line::Low;
    }
    let quiet = zero(status, HOST_BUS_SOURCES) | zero(enable, HOST_BUS_SOURCES);
    if quiet == HOST_BUS_SOURCES || one(control, HC_CONTROL_IR) != 0 {
        return Line::Low;
    }
    let pending = one(status, HOST_BUS_SOURCES) & one(enable, HOST_BUS_SOURCES);
    let host_bus = zero(control, HC_CONTROL_IR) != 0;
    if host_bus && one(enable, HC_INTERRUPT_MIE) != 0 && pending != 0 {
        return Line::High;
    }
    Line::Unknown
}

/// The fields of the frame timing register at `index` that software can
/// write.
const fn frame_writable(index: usize) -> u32 {
    if index == FM_INTERVAL {
        FM_INTERVAL_WRITABLE
    } else {
        PERIODIC_START_WRITABLE
    }
}

/// A store to HcFmInterval or HcPeriodicStart that the code sets itself.
///
/// The rule accepts the store only while the functional state is a known
/// USBRESET. Each field that software can write takes the stored bits, and
/// the controller writes none of them. A reserved bit stays unknown. In
/// USBRESET the controller sends no SOF and processes no list, so it uses
/// neither register, and the store changes no other modelled word.
///
/// [OHCI p:89 s:6.2.2] In USBRESET, HC processes no list and sends no SOF.
/// [OHCI p:121 s:7.3.1] HCD can read and write FI, FSMPS and FIT, and HC can only read them.
/// [OHCI p:122 s:7.3.4] HCD can read and write PS, and HC can only read it.
fn store_frame(words: &mut [RegisterWord; WORDS], index: usize, store: RegisterStore) -> bool {
    if store.own != u32::MAX || !in_usb_reset(words) {
        return false;
    }
    let writable = frame_writable(index);
    words[index] = RegisterWord {
        value: store.value & writable,
        known: writable,
    };
    true
}

/// Whether the functional state of HcControl is a known USBRESET.
fn in_usb_reset(words: &[RegisterWord; WORDS]) -> bool {
    let control = words[CONTROL];
    control.known & HC_CONTROL_HCFS == HC_CONTROL_HCFS
        && control.value & HC_CONTROL_HCFS == HCFS_USB_RESET
}

/// The fields of the Root Hub descriptor register at `index` that software
/// can write.
const fn root_hub_writable(index: usize) -> u32 {
    if index == RH_A {
        RH_A_WRITABLE
    } else {
        RH_B_WRITABLE
    }
}

/// A store to HcRhDescriptorA or HcRhDescriptorB that the code sets
/// itself.
///
/// The rule accepts the store only while the functional state is a known
/// USBRESET. Each field that software can write takes the stored bits.
/// NumberDownstreamPorts and DeviceType can only be read, so they keep
/// their state. A reserved bit stays unknown. The run models no Root Hub
/// port, so the store changes no other modelled word.
///
/// [OHCI p:123 s:7.4] HCD can write HcRhDescriptorA and HcRhDescriptorB in any HC USB state.
/// [OHCI p:124 s:7.4.1] HCD can only read NDP and DT.
fn store_root_hub(words: &mut [RegisterWord; WORDS], index: usize, store: RegisterStore) -> bool {
    if store.own != u32::MAX || !in_usb_reset(words) {
        return false;
    }
    let writable = root_hub_writable(index);
    let word = words[index];
    words[index] = RegisterWord {
        value: (word.value & !writable) | (store.value & writable),
        known: word.known | writable,
    };
    true
}

/// Makes each field of the Root Hub descriptor that software can write
/// unknown. Each other bit keeps its state.
///
/// The reset value of each such field is specific to the implementation.
/// NumberDownstreamPorts and DeviceType can only be read, so a reset does
/// not change them.
///
/// [OHCI p:124 s:7.4.1] NDP, NPS and PSM have implementation-specific reset values.
/// [OHCI p:125 s:7.4.1] OCPM, NOCP and POTPGT have implementation-specific reset values.
/// [OHCI p:126 s:7.4.2] DR and PPCM have implementation-specific reset values.
fn reset_root_hub(words: &mut [RegisterWord; WORDS]) {
    for index in [RH_A, RH_B] {
        let writable = root_hub_writable(index);
        let word = words[index];
        words[index] = RegisterWord {
            value: word.value & !writable,
            known: word.known & !writable,
        };
    }
}

/// A store to HcInterruptEnable that the code sets itself.
///
/// Each enable bit that the store writes as 1 becomes a known 1, and each
/// other enable bit keeps its state. A reserved bit stays unknown. The
/// line of the file ([`request`]) gives whether an interrupt follows: it
/// stays low while each enabled source has a known 0 in its status bit.
///
/// [OHCI p:115 s:7.1.5] A 1 written to a bit of HcInterruptEnable sets that enable bit, and a 0 leaves it unchanged.
fn store_enable(words: &mut [RegisterWord; WORDS], store: RegisterStore) -> bool {
    if store.own != u32::MAX {
        return false;
    }
    let set = store.value & (HC_INTERRUPT_SOURCES | HC_INTERRUPT_MIE);
    let enables = words[ENABLE];
    let word = RegisterWord {
        value: enables.value | set,
        known: enables.known | set,
    };
    words[ENABLE] = word;
    words[DISABLE] = word;
    true
}

/// A store to HcInterruptDisable that the code sets itself.
///
/// Each enable bit that the store writes as 1 becomes a known 0 in
/// HcInterruptEnable, and each other enable bit keeps its state. A reserved
/// bit stays unknown. The store clears enables only, so it raises no
/// interrupt.
///
/// [OHCI p:116 s:7.1.6] A 1 written to a bit of HcInterruptDisable clears that bit of HcInterruptEnable, and a 0 leaves it unchanged. A read returns HcInterruptEnable.
fn store_disable(words: &mut [RegisterWord; WORDS], store: RegisterStore) -> bool {
    if store.own != u32::MAX {
        return false;
    }
    let cleared = store.value & (HC_INTERRUPT_SOURCES | HC_INTERRUPT_MIE);
    let enables = words[ENABLE];
    let word = RegisterWord {
        value: enables.value & !cleared,
        known: enables.known | cleared,
    };
    words[ENABLE] = word;
    words[DISABLE] = word;
    true
}

/// A store to HcCommandStatus of HostControllerReset alone, that the code
/// sets itself.
///
/// The software reset ends at the store. The specification gives it up to
/// 10 us, and no source gives the time. The kernel's halt does not poll
/// HostControllerReset before its next store. The reset sets these words:
/// - HcControl: the list bits and RemoteWakeupEnable to 0, and the
///   functional state to USBSUSPEND. InterruptRouting and
///   RemoteWakeupConnected keep their state;
/// - HcCommandStatus: each defined bit to 0;
/// - HcInterruptStatus: each defined bit except UnrecoverableError to 0.
///   UnrecoverableError keeps its state. Each bit that the controller can
///   set after the reset becomes unknown ([`settable_status`]). The reset
///   does not reset the Root Hub, so a port that is not idle can set RD
///   and RHSC again;
/// - HcInterruptEnable: each interrupt source enable to 0, and
///   MasterInterruptEnable to an unknown value;
/// - each pointer register: back to its declared state, with only the
///   bits that always read as 0 known. The reset value of each pointer is
///   0, but no modelled behaviour reads a pointer register;
/// - HcRhDescriptorA and HcRhDescriptorB: each field that software can
///   write to an unknown value ([`reset_root_hub`]). The reset text names
///   no Root Hub register that the reset keeps;
/// - HcFmInterval: FrameInterval to its nominal value, and each other bit
///   to an unknown value. The reset text names no other field of the word;
/// - HcPeriodicStart: each bit to an unknown value. The PeriodicStart text
///   says that a hardware reset clears it, and no source says what a
///   software reset does to it;
/// - HcFmNumber: FrameNumber to 0 ([`frame::reset_frames`]);
/// - the walk record: empty. In USBSUSPEND the controller processes no
///   list, so it reads no recorded byte. The owned-range words keep their
///   state.
///
/// [OHCI p:89 s:6.2.3] In USBSUSPEND, list processing is off.
/// [OHCI p:112 s:7.1.3] In any functional state, a software reset moves HC to USBSUSPEND and resets most operational registers. The bit clears when the reset completes, within 10 us.
/// [OHCI p:112 s:7.1.3] A software reset should not reset the Root Hub or signal reset on its downstream ports.
/// [OHCI p:114 s:7.1.4] Each status bit has the reset value 0b, and HCD clears UE after HC has been reset.
/// [OHCI p:107 s:6.5.7] HC sets RHSC on each change of a bit of HcRhStatus or HcRhPortStatus.
/// [OHCI p:117 s:7.2.1] HCCA has the reset value 0h.
/// [OHCI p:118 s:7.2.3] CHED has the reset value 0h.
/// [OHCI p:119 s:7.2.5] BHED has the reset value 0h.
/// [OHCI p:111 s:7.1.2] A software reset does not alter InterruptRouting or RemoteWakeupConnected.
/// [OHCI p:116 s:7.1.6] MIE has the reset value 0, but the text also says that the field is set after a software reset.
/// [OHCI p:121 s:7.3.1] A set HostControllerReset resets FI to its nominal value.
/// [OHCI p:122 s:7.3.4] PS is cleared after a hardware reset.
///
/// Facts: `topic:hw.ohci.controller_halt`.
fn store_command(
    words: &mut [RegisterWord; WORDS],
    store: RegisterStore,
    machine: MachineConfiguration,
) -> bool {
    if store.own != u32::MAX || store.value != HC_COMMAND_STATUS_HCR {
        return false;
    }
    let control = words[CONTROL];
    words[CONTROL] = RegisterWord {
        value: (control.value & CONTROL_KEPT) | HCFS_USB_SUSPEND,
        known: (control.known & CONTROL_KEPT) | CONTROL_RESET,
    };
    words[COMMAND] = RegisterWord {
        value: 0,
        known: HC_COMMAND_STATUS_DEFINED,
    };
    let status = words[STATUS];
    let reset = HC_INTERRUPT_STATUS_DEFINED & !HC_INTERRUPT_UE;
    let settable = settable_status(words, machine);
    words[STATUS] = RegisterWord {
        value: status.value & HC_INTERRUPT_UE & !settable,
        known: ((status.known & HC_INTERRUPT_UE) | reset) & !settable,
    };
    let enables = RegisterWord {
        value: 0,
        known: HC_INTERRUPT_SOURCES,
    };
    words[ENABLE] = enables;
    words[DISABLE] = enables;
    for pointer in [HCCA, CONTROL_HEAD, BULK_HEAD] {
        words[pointer] = INITIAL[pointer];
    }
    reset_root_hub(words);
    record::clear_record(words);
    words[FM_INTERVAL] = RegisterWord {
        value: FM_INTERVAL_FI_NOMINAL,
        known: FM_INTERVAL_FI,
    };
    words[PERIODIC_START] = RegisterWord::UNKNOWN;
    frame::reset_frames(words);
    true
}

/// A store to a pointer register that the code sets itself.
///
/// The rule accepts the store only while the functional state is a known
/// USBRESET. In USBRESET the controller reads no pointer register, so the
/// store changes no other modelled word. The only move out of USBRESET
/// that the HcControl rule accepts is the start, which walks the schedule
/// that HcHCCA names ([`start_controller`]). A software reset moves to
/// USBSUSPEND, which also processes no list.
///
/// The store sets the word as follows:
/// - HcControlHeadED or HcBulkHeadED: bits 31 to 4 to the stored bits, and
///   bits 3 to 0 to 0;
/// - HcHCCA with bits 7 to 0 written as 0: each bit to the stored bit;
/// - HcHCCA with a bit of 7 to 0 written as 1: bits 7 to 0 to 0, and each
///   bit above that the store writes as 0 to a known 0. Each bit above
///   that the store writes as 1 becomes unknown.
///
/// No source gives the alignment of this controller's HCCA. For a stored
/// value whose low 8 bits are 0, CellGov chose the minimum alignment that
/// the specification permits. The value that the kernel stores has its low
/// 12 bits at 0, so each alignment up to 4096 bytes gives the same word. A
/// store with a low bit set is a probe of the alignment, and the rule
/// assumes nothing about its result.
///
/// [OHCI p:89 s:6.2.2] In USBRESET, HC processes no list and sends no SOF.
/// [OHCI p:89 s:6.2.3] In USBSUSPEND, which a software reset enters, list processing is off.
/// [OHCI p:117 s:7.2.1] HCD finds the alignment of HcHCCA from the low bits that read as 0 after a write of all ones; the minimum is 256 bytes.
/// [OHCI p:118 s:7.2.3] HC traverses the Control list from HcControlHeadED.
/// [OHCI p:119 s:7.2.5] HC traverses the Bulk list from HcBulkHeadED.
///
/// Facts: `topic:hw.ohci.controller_setup`.
fn store_pointer(words: &mut [RegisterWord; WORDS], index: usize, store: RegisterStore) -> bool {
    if store.own != u32::MAX || !in_usb_reset(words) {
        return false;
    }
    words[index] = if index == HCCA && store.value & !HC_HCCA_BASE == 0 {
        RegisterWord::known(store.value)
    } else if index == HCCA {
        RegisterWord {
            value: 0,
            known: !HC_HCCA_BASE | (!store.value & HC_HCCA_BASE),
        }
    } else {
        RegisterWord::known(store.value & HC_HEAD_ED_POINTER)
    };
    true
}

/// A store to HcControl.
///
/// A store that moves the controller to USBOPERATIONAL is the start, and
/// [`start_controller`] decides it. The rule accepts each other store when
/// all of these hold:
/// - each interrupt source enable of HcInterruptEnable is a known 0;
/// - each list bit that the store sets itself is 0;
/// - the store passes the functional state back, or sets USBRESET itself
///   while HostControllerReset is a known 0;
/// - each other bit that the store sets itself is 0.
///
/// The store makes each defined bit that it sets known. Bits that the store passes back
/// keep their state. Reserved bits stay unknown. If the store sets `USBRESET`, it clears
/// the walk record and makes the writable Root Hub fields unknown ([`reset_root_hub`]).
/// It also stops the count of HcFmNumber ([`frame::stop_frames`]).
/// The owned-range words keep their state. With every source disabled, the store raises no interrupt.
///
/// [OHCI p:110 s:7.1.2] When HCD clears a list enable, HC does not process that list after the next SOF.
/// [OHCI p:111 s:7.1.2] HCD can read and write HCFS, and a write of it changes the functional state.
/// [OHCI p:89 s:6.2.2] HC can enter USBRESET from any state at any time, and in USBRESET it processes no list and sends no SOF.
/// [OHCI p:43 s:5.1.2.1] In USBRESET, HC keeps the content of each operational register except the Root Hub registers.
fn store_control(
    words: &mut [RegisterWord; WORDS],
    store: RegisterStore,
    memory: CompanionMemory<'_>,
    machine: MachineConfiguration,
) -> bool {
    let own = store.own;
    let state = own & HC_CONTROL_HCFS;
    if state == HC_CONTROL_HCFS && store.value & HC_CONTROL_HCFS == HCFS_USB_OPERATIONAL {
        return start_controller(words, store, memory, machine);
    }
    let enables = words[ENABLE];
    let disabled = enables.known & HC_INTERRUPT_SOURCES == HC_INTERRUPT_SOURCES
        && enables.value & HC_INTERRUPT_SOURCES == 0;
    let reset_done = reset_seen(words);
    let state_ok = state == 0
        || (state == HC_CONTROL_HCFS
            && store.value & HC_CONTROL_HCFS == HCFS_USB_RESET
            && reset_done);
    if !disabled || !state_ok || store.value & own & !HC_CONTROL_HCFS != 0 {
        return false;
    }
    if state == HC_CONTROL_HCFS {
        frame::stop_frames(words, memory.dma.tick());
    }
    let set = own & HC_CONTROL_DEFINED;
    let control = words[CONTROL];
    words[CONTROL] = RegisterWord {
        value: (control.value & !own) | (store.value & set),
        known: (control.known & !own) | set,
    };
    if state == HC_CONTROL_HCFS {
        reset_root_hub(words);
        record::clear_record(words);
    }
    true
}

/// Whether each bit of `bits` is a known 0 in `word`.
fn known_zero(word: RegisterWord, bits: u32) -> bool {
    word.known & bits == bits && word.value & bits == 0
}

/// The start: a store to HcControl that moves the controller from
/// USBRESET to USBOPERATIONAL.
///
/// The rule accepts the start when all of these hold:
/// - HostControllerReset, ControlListFilled and BulkListFilled are each a
///   known 0, so the controller does not process the Control or Bulk
///   list;
/// - the functional state is a known USBRESET;
/// - each bit that the store sets itself outside the list bits and the
///   functional state is 0;
/// - the walk of the periodic schedule finds each ED idle and reads no
///   byte that a device owns ([`walk::walk_periodic`]), and the walk
///   record can hold each word that the walk read;
/// - the device's DMA windows map the owned HCCA bytes after the HCCA
///   ([`hcca_real`]);
/// - no word that the walk read is an owned HCCA byte
///   ([`reads_owned_bytes`]);
/// - the owned-range words name no HCCA yet, or name this HCCA;
/// - each interrupt source whose enable is not a known 0 has a known 0
///   status bit after the start.
///
/// The start sets these words, and no other modelled word:
/// - HcControl: each defined bit that the store sets itself takes the
///   stored bit. Each bit that the store passes back keeps its state;
/// - HcFmNumber: the number of the first frame ([`frame::start_frames`]);
/// - HcInterruptStatus: StartofFrame and FrameNumberOverflow become
///   unknown, because the controller sets them at a later frame boundary
///   and the run has no event there ([`FRAME_SOURCES`]). RD and RHSC also
///   become unknown while the ports of `machine` are not idle
///   ([`port_sources`]);
/// - the walk record: the words that the walk read;
/// - the owned-range words: the real address of the HCCA. The controller
///   owns its bytes from this store on ([`owned`]).
///
/// [OHCI p:112 s:7.1.3] As long as ControlListFilled is 0, HC does not start to process the Control list.
/// [OHCI p:113 s:7.1.3] As long as BulkListFilled is 0, HC does not start to process the Bulk list.
/// [OHCI p:111 s:7.1.2] A move to USBOPERATIONAL starts SOF generation 1 ms later.
fn start_controller(
    words: &mut [RegisterWord; WORDS],
    store: RegisterStore,
    memory: CompanionMemory<'_>,
    machine: MachineConfiguration,
) -> bool {
    let idle_lists = HC_COMMAND_STATUS_HCR | FILLED_LISTS;
    let other_bits = store.value & store.own & !(LIST_BITS | HC_CONTROL_HCFS);
    if !known_zero(words[COMMAND], idle_lists) || !in_usb_reset(words) || other_bits != 0 {
        return false;
    }
    let Ok(read) = walk::walk_periodic(words[HCCA], memory) else {
        return false;
    };
    let Some(hcca) = hcca_real(words[HCCA], memory) else {
        return false;
    };
    if reads_owned_bytes(&read, hcca) {
        return false;
    }
    let mut started = *words;
    record::clear_record(&mut started);
    if !record::record_walk(&mut started, &read) || !own_hcca(&mut started, hcca) {
        return false;
    }
    let set = store.own & HC_CONTROL_DEFINED;
    let control = started[CONTROL];
    started[CONTROL] = RegisterWord {
        value: (control.value & !store.own) | (store.value & set),
        known: (control.known & !store.own) | set,
    };
    frame::start_frames(&mut started, memory.dma.tick());
    let status = started[STATUS];
    let unknown = FRAME_SOURCES | port_sources(machine.ports);
    started[STATUS] = RegisterWord {
        value: status.value & !unknown,
        known: status.known & !unknown,
    };
    if !enabled_sources_quiet(&started) {
        return false;
    }
    *words = started;
    true
}

/// The real address of the HCCA at the bus address `hcca`.
///
/// Returns `None` when one of these holds:
/// - a bit of `hcca` is not known;
/// - a DMA window of the device does not map a word of the owned HCCA
///   bytes ([`owned`]) to the HCCA's real address plus the word's offset.
///   The owned-range words name one run of real bytes.
fn hcca_real(hcca: RegisterWord, memory: CompanionMemory<'_>) -> Option<u64> {
    if hcca.known != u32::MAX {
        return None;
    }
    let (dma, bus, device) = (memory.dma, memory.bus, memory.device);
    let base = u64::from(hcca.value);
    let real = dma.real_address(bus, device, base)?;
    (HCCA_FRAME_NUMBER..HCCA_RESERVED + HCCA_RESERVED_BYTES)
        .step_by(4)
        .all(|offset| dma.real_address(bus, device, base + offset) == real.checked_add(offset))
        .then_some(real)
}

/// Whether a word that the walk read, at a real address of `read`,
/// overlaps the owned bytes of the HCCA at the real address `hcca`
/// ([`owned`]).
///
/// The running controller writes those bytes with no store by the code,
/// and the memory refuses each guest write to them. So no write expires a
/// walk that rests on them, and an ED there does not stay as the walk read
/// it.
///
/// [OHCI p:35 s:4.4.2.2] At each frame the controller writes HccaFrameNumber before it reads an ED.
/// [OHCI p:34 s:4.4.1] The controller sets HccaPad1 to 0 when it updates HccaFrameNumber, and the area after HccaDoneHead is for its own use.
fn reads_owned_bytes(read: &BTreeSet<u64>, hcca: u64) -> bool {
    let start = hcca.saturating_add(HCCA_FRAME_NUMBER);
    let end = hcca.saturating_add(HCCA_RESERVED + HCCA_RESERVED_BYTES);
    // A 4-byte word overlaps the bytes when it starts less than 4 bytes
    // before them. `start - 3 <= start <= end`, so the range is valid.
    read.range(start.saturating_sub(3)..end).next().is_some()
}

/// Makes the owned-range words name the HCCA at the real address `real`.
///
/// Returns `false`, and leaves the words unchanged, when they already
/// have a known bit and name another HCCA. The controller owns its bytes
/// for the rest of the run, so a later start does not move them.
fn own_hcca(words: &mut [RegisterWord; WORDS], real: u64) -> bool {
    // Each half of the address fills one word.
    let named = [
        RegisterWord::known((real >> 32) as u32),
        RegisterWord::known(real as u32),
    ];
    let free = words[OWNED..].iter().all(|word| word.known == 0);
    if !free && words[OWNED..] != named {
        return false;
    }
    words[OWNED..].copy_from_slice(&named);
    true
}

/// Whether each interrupt source whose enable is not a known 0 has a known
/// 0 status bit. No such source can then interrupt with no later store.
fn enabled_sources_quiet(words: &[RegisterWord; WORDS]) -> bool {
    let (enable, status) = (words[ENABLE], words[STATUS]);
    let live = HC_INTERRUPT_SOURCES & !(enable.known & !enable.value);
    let quiet = status.known & !status.value;
    live & !quiet == 0
}
