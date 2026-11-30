//! The operational registers of the OpenHCI companion controllers in a
//! kernel run, and the rule that applies a store to them.
//!
//! The run models these registers of each controller of
//! [`OHCI_CONTROLLERS`] as register words:
//! - HcControl and HcCommandStatus;
//! - HcInterruptEnable and HcInterruptDisable, which hold the same word.
//!
//! No source gives their state when the kernel starts, so each word starts
//! with no known bit. No store or reset makes a reserved bit known. The
//! rule accepts only these stores, and a refused store stops the run:
//! - a store to HcInterruptDisable that the code sets itself. It makes
//!   each enable bit that it writes as 1 a known 0;
//! - a store to HcCommandStatus of HostControllerReset alone. The software
//!   reset ends at the store;
//! - a store to HcControl while each interrupt source enable is a known 0,
//!   when the store sets no list bit, keeps or writes USBRESET to the
//!   functional state, and sets none of the bits above it.
//!
//! [`OHCI_CONTROLLERS`]: cellgov_ps3_abi::hw::ohci::OHCI_CONTROLLERS

use cellgov_mem::{DmaView, GuestMemory, MemError, RegisterPassBack, RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    HCFS_USB_RESET, HCFS_USB_SUSPEND, HC_COMMAND_STATUS, HC_COMMAND_STATUS_DEFINED,
    HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_CONTROL_BLE, HC_CONTROL_CBSR, HC_CONTROL_CLE,
    HC_CONTROL_DEFINED, HC_CONTROL_HCFS, HC_CONTROL_IE, HC_CONTROL_IR, HC_CONTROL_PLE,
    HC_CONTROL_RWC, HC_CONTROL_RWE, HC_INTERRUPT_DISABLE, HC_INTERRUPT_ENABLE, HC_INTERRUPT_MIE,
    HC_INTERRUPT_SOURCES, OHCI_HALT_READERS, OHCI_HALT_STORES,
};

use super::mmio_real::{DeviceMmioError, MmioTables};

#[cfg(test)]
#[path = "tests/ohci_rule_tests.rs"]
mod rule_tests;

/// The index of each register in a controller's register file.
const CONTROL: usize = 0;
const COMMAND: usize = 1;
const ENABLE: usize = 2;
const DISABLE: usize = 3;

/// The number of registers in a controller's register file.
const REGISTER_COUNT: usize = 4;

/// The offset of each register of the file from the register base, in the
/// order of the indexes.
const REGISTERS: [u64; REGISTER_COUNT] = [
    HC_CONTROL,
    HC_COMMAND_STATUS,
    HC_INTERRUPT_ENABLE,
    HC_INTERRUPT_DISABLE,
];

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
/// The rule accepts a store to HcControl only while each interrupt source
/// enable is a known 0. A change of InterruptRouting then routes no
/// interrupt. No modelled behaviour reads RemoteWakeupConnected or a
/// reserved bit. So the rule keeps the state of each such bit, and that
/// state holds for the store that sets the bit.
const CONTROL_OVERWRITES: u32 = !CONTROL_RESET;

/// The real address of the registers of each OpenHCI controller of
/// `tables` at `firmware`.
///
/// # Errors
///
/// Returns [`DeviceMmioError::NoRealAddress`] for the first controller
/// whose region has no real address.
pub(super) fn controllers_of(
    tables: MmioTables<'_>,
    firmware: &str,
) -> Result<Vec<u64>, DeviceMmioError> {
    tables
        .ohci
        .iter()
        .filter(|c| c.firmware == firmware)
        .map(|c| tables.real(firmware, c.bus, c.device, c.region))
        .collect()
}

/// Declares the registers of each controller at the real addresses
/// `controllers` as a register file of `mem`.
///
/// The function also declares these at `firmware`:
/// - the readers of [`OHCI_HALT_READERS`];
/// - the store of each row of [`OHCI_HALT_STORES`], as a writer of its
///   register that overwrites [`CONTROL_OVERWRITES`] of HcControl.
///
/// # Errors
///
/// Returns the refusal of [`GuestMemory::declare_registers`],
/// [`GuestMemory::declare_register_reader`] or
/// [`GuestMemory::declare_register_overwriter`]. The memory refuses a
/// register outside the controller's unmodelled span.
pub(super) fn declare_ohci(
    mem: &mut GuestMemory,
    firmware: &str,
    controllers: &[u64],
) -> Result<(), MemError> {
    for &base in controllers {
        let words = REGISTERS.map(|offset| (base + offset, RegisterWord::UNKNOWN));
        mem.declare_registers(&words, store_register)?;
        let reads = OHCI_HALT_READERS.iter().filter(|r| r.firmware == firmware);
        for read in reads {
            let pass_back = read.writer.map(|store| RegisterPassBack {
                store,
                bits: read.passes,
            });
            mem.declare_register_reader(base + read.register, read.reader, read.kept, pass_back)?;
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
    }
    Ok(())
}

/// The rule of a controller's register file. The rule refuses every store
/// to a file of another length.
fn store_register(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    _: DmaView<'_>,
) -> bool {
    let Ok(words) = <&mut [RegisterWord; REGISTER_COUNT]>::try_from(words) else {
        return false;
    };
    match index {
        CONTROL => store_control(words, store),
        COMMAND => store_command(words, store),
        DISABLE => store_disable(words, store),
        _ => false,
    }
}

/// A store to HcInterruptDisable that the code sets itself.
///
/// Each enable bit that the store writes as 1 becomes a known 0 in
/// HcInterruptEnable, and each other enable bit keeps its state. A reserved
/// bit stays unknown. The store clears enables only, so it raises no
/// interrupt.
///
/// [OHCI p:116 s:7.1.6] A 1 written to a bit of HcInterruptDisable clears that bit of HcInterruptEnable, and a 0 leaves it unchanged. A read returns HcInterruptEnable.
fn store_disable(words: &mut [RegisterWord; REGISTER_COUNT], store: RegisterStore) -> bool {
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
/// 10 us, no source gives the time, and the kernel's next store follows
/// with no poll of HostControllerReset. The reset sets these words:
/// - HcControl: the list bits and RemoteWakeupEnable to 0, and the
///   functional state to USBSUSPEND. InterruptRouting and
///   RemoteWakeupConnected keep their state;
/// - HcCommandStatus: each defined bit to 0;
/// - HcInterruptEnable: each interrupt source enable to 0, and
///   MasterInterruptEnable to an unknown value.
///
/// [OHCI p:112 s:7.1.3] In any functional state, a software reset moves HC to USBSUSPEND and resets most operational registers. The bit clears when the reset completes, within 10 us.
/// [OHCI p:111 s:7.1.2] A software reset does not alter InterruptRouting or RemoteWakeupConnected.
/// [OHCI p:116 s:7.1.6] MIE has the reset value 0, but the text also says that the field is set after a software reset.
fn store_command(words: &mut [RegisterWord; REGISTER_COUNT], store: RegisterStore) -> bool {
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
    let enables = RegisterWord {
        value: 0,
        known: HC_INTERRUPT_SOURCES,
    };
    words[ENABLE] = enables;
    words[DISABLE] = enables;
    true
}

/// A store to HcControl.
///
/// The rule accepts the store when all of these hold:
/// - each interrupt source enable of HcInterruptEnable is a known 0;
/// - each list bit that the store sets itself is 0;
/// - the store passes the functional state back, or sets USBRESET itself
///   while HostControllerReset is a known 0;
/// - each other bit that the store sets itself is 0.
///
/// Each defined bit that the store sets itself becomes known, and each bit
/// that the store passes back keeps its state. A reserved bit stays
/// unknown. With every source disabled, no change of the word raises an
/// interrupt. In USBRESET the controller keeps the content of each
/// register except the Root Hub registers, and the run models no Root Hub
/// register. So the move to USBRESET changes no other modelled word.
///
/// [OHCI p:110 s:7.1.2] When HCD clears a list enable, HC does not process that list after the next SOF.
/// [OHCI p:111 s:7.1.2] HCD can read and write HCFS, and a write of it changes the functional state.
/// [OHCI p:89 s:6.2.2] HC can enter USBRESET from any state at any time, and in USBRESET it processes no list and sends no SOF.
/// [OHCI p:43 s:5.1.2.1] In USBRESET, HC keeps the content of each operational register except the Root Hub registers.
fn store_control(words: &mut [RegisterWord; REGISTER_COUNT], store: RegisterStore) -> bool {
    let enables = words[ENABLE];
    let disabled = enables.known & HC_INTERRUPT_SOURCES == HC_INTERRUPT_SOURCES
        && enables.value & HC_INTERRUPT_SOURCES == 0;
    let own = store.own;
    let state = own & HC_CONTROL_HCFS;
    let reset_done = words[COMMAND].known & HC_COMMAND_STATUS_HCR != 0
        && words[COMMAND].value & HC_COMMAND_STATUS_HCR == 0;
    let state_ok = state == 0
        || (state == HC_CONTROL_HCFS
            && store.value & HC_CONTROL_HCFS == HCFS_USB_RESET
            && reset_done);
    if !disabled || !state_ok || store.value & own & !HC_CONTROL_HCFS != 0 {
        return false;
    }
    let set = own & HC_CONTROL_DEFINED;
    let control = words[CONTROL];
    words[CONTROL] = RegisterWord {
        value: (control.value & !own) | (store.value & set),
        known: (control.known & !own) | set,
    };
    true
}
