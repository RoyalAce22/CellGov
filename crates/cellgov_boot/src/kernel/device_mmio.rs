//! The MMIO regions of the system bus devices, and the stop of an access
//! to one.
//!
//! The console has storage at each region's real address: the device's
//! registers. CellGov models few of them, so the run declares each region
//! an unmodelled span. A span holds no bytes, so it never reads as zeros,
//! and a store there never lands. An access there stops the run with the
//! device that holds the address, unless one of these words answers it:
//! - A source gives some register words for the loads of one kernel
//!   instruction each ([`DEVICE_REGISTER_READS`]). The run declares each
//!   such word a sourced word of its span, so that instruction's load
//!   gets the word.
//! - The run models some operational registers and the PS3 setup
//!   registers of each EHCI controller as register words ([`ehci`]).
//! - The run models some operational registers of each OpenHCI companion
//!   controller as register words ([`ohci`]).
//!
//! [`DEVICE_REGISTER_READS`]: cellgov_ps3_abi::hw::device_register::DEVICE_REGISTER_READS

use cellgov_effects::FaultKind;
use cellgov_exec::ExecutionStepResult;
use cellgov_mem::GuestMemory;
use cellgov_ppu::{
    FAULT_DEVICE_OWNED_STORAGE, FAULT_DEVICE_OWNED_TABLE, FAULT_REFUSED_REGISTER,
    FAULT_UNMODELLED_STORAGE,
};
use cellgov_ps3_abi::hw::device_register::DeviceRegisterRead;
use cellgov_ps3_abi::lv1::device_bus::MmioRegion;

pub use mmio_real::{DeviceMmioError, MmioRealRefusal};
use mmio_real::{MmioTables, SHIPPED};

#[cfg(test)]
#[path = "tests/device_mmio_register_tests.rs"]
mod register_tests;

#[cfg(test)]
#[path = "tests/device_mmio_real_tests.rs"]
mod real_tests;

#[cfg(test)]
#[path = "tests/device_mmio_no_region_tests.rs"]
mod no_region_tests;

#[cfg(test)]
#[path = "tests/ehci/device_mmio_ehci_rule_tests.rs"]
mod ehci_rule_tests;

#[path = "ehci.rs"]
mod ehci;

#[path = "machine_config.rs"]
mod machine_config;

#[path = "mmio_real.rs"]
mod mmio_real;

#[path = "ohci.rs"]
mod ohci;

#[path = "start_tick.rs"]
mod start_tick;

#[cfg(test)]
#[path = "tests/ohci/ohci_line_tests.rs"]
mod ohci_line_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_enable_rule_tests.rs"]
mod ohci_enable_rule_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_declare_tests.rs"]
mod ohci_declare_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_start_memory_tests.rs"]
mod ohci_start_memory_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_handler_read_tests.rs"]
mod ohci_handler_read_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_handler_disable_tests.rs"]
mod ohci_handler_disable_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_pointer_tests.rs"]
mod ohci_pointer_tests;

#[cfg(test)]
#[path = "tests/device_owned_tests.rs"]
mod device_owned_tests;

#[cfg(test)]
#[path = "tests/device_owned_overlap_tests.rs"]
mod device_owned_overlap_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_cross_controller_tests.rs"]
mod ohci_cross_controller_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_companion_owned_tests.rs"]
mod ehci_companion_owned_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_root_hub_tests.rs"]
mod ohci_root_hub_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_frame_tests.rs"]
mod ohci_frame_tests;

#[cfg(test)]
#[path = "tests/ohci/ohci_frame_number_tests.rs"]
mod ohci_frame_number_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_tests.rs"]
mod ehci_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_setup_tests.rs"]
mod ehci_setup_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_bit_set_tests.rs"]
mod ehci_bit_set_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_list_register_tests.rs"]
mod ehci_list_register_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_start_tests.rs"]
mod ehci_start_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_frame_index_tests.rs"]
mod ehci_frame_index_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_second_controller_tests.rs"]
mod ehci_second_controller_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_load_expiry_tests.rs"]
mod ehci_load_expiry_tests;

#[cfg(test)]
#[path = "tests/ehci/ehci_byte_record_tests.rs"]
mod ehci_byte_record_tests;

/// Why CellGov stops at an access to the MMIO of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceMmioCause {
    /// CellGov models no word that holds the stop byte, which is the first
    /// byte of the access that no register word answers. A register word
    /// can answer an earlier byte, and a register word can hold a later
    /// byte.
    Unmodelled,
    /// A register word that CellGov models holds the stop byte, and the
    /// word's model refuses the access
    /// ([`cellgov_ppu::FAULT_REFUSED_REGISTER`]).
    Refused,
}

impl DeviceMmioCause {
    /// The cause that `fault` gives, or `None` when `fault` is neither a stop
    /// at unmodelled storage nor a refusal by a register word.
    pub(super) fn of(fault: FaultKind) -> Option<Self> {
        match fault {
            FaultKind::Guest(FAULT_UNMODELLED_STORAGE) => Some(Self::Unmodelled),
            FaultKind::Guest(FAULT_REFUSED_REGISTER) => Some(Self::Refused),
            _ => None,
        }
    }
}

/// An access of a hardware thread to the MMIO of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceMmioAccess {
    /// Why CellGov stops at the access.
    pub cause: DeviceMmioCause,
    /// The PPE hardware thread that made the access.
    pub thread: u8,
    /// The address of the instruction that made the access, when the
    /// unit named it.
    pub pc: Option<u64>,
    /// The MMIO region that holds the access.
    pub region: MmioRegion,
    /// The bus address of the first byte that the access reaches.
    pub bus_address: u64,
    /// The real address of that byte.
    pub real: u64,
    /// The effective address of that byte.
    pub ea: u64,
}

/// Which access of a hardware thread reaches a byte that a device owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceOwnedCause {
    /// A load or a store of an instruction
    /// ([`cellgov_ppu::FAULT_DEVICE_OWNED_STORAGE`]).
    Storage {
        /// The effective address of the first owned byte of the access.
        ea: u64,
    },
    /// A page table search of the translation hardware
    /// ([`cellgov_ppu::FAULT_DEVICE_OWNED_TABLE`]). The search reads real
    /// storage, so it has no effective address.
    Table,
}

/// An access of a hardware thread to a byte of guest memory that a device
/// owns. The device writes the byte with no guest instruction behind the
/// write, so CellGov does not know its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceOwnedAccess {
    /// Which access reaches the byte.
    pub cause: DeviceOwnedCause,
    /// The PPE hardware thread that made the access.
    pub thread: u8,
    /// The address of the instruction that made the access, when the
    /// unit named it.
    pub pc: Option<u64>,
    /// The real address of the first owned byte of the access.
    pub real: u64,
    /// Each register file that owns the byte, in ascending order of bus
    /// address. The list is never empty. It holds more than one owner when
    /// the owned ranges of two register files overlap at the byte.
    pub owners: Vec<DeviceOwner>,
}

/// A register file that owns a byte of guest memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceOwner {
    /// The MMIO region of the device that holds the register file.
    pub region: MmioRegion,
    /// The bus address of the first word of the register file.
    pub bus_address: u64,
}

/// The MMIO regions of `tables` at `firmware`, each with its real address
/// or the refusal of that address.
fn regions_of<'a>(
    tables: MmioTables<'a>,
    firmware: &'a str,
) -> impl Iterator<Item = Result<(u64, &'a MmioRegion), DeviceMmioError>> + 'a {
    tables
        .regions
        .iter()
        .filter(move |region| region.firmware == firmware)
        .map(move |region| {
            let real = tables.real(firmware, region.bus, region.device, region.address)?;
            Ok((real, region))
        })
}

/// The register words of `tables` at `firmware`, each with its real
/// address.
///
/// # Errors
///
/// Returns [`DeviceMmioError::NoRealAddress`] for the first word whose
/// region has no real address.
fn words_of<'a>(
    tables: MmioTables<'a>,
    firmware: &str,
) -> Result<Vec<(u64, &'a DeviceRegisterRead)>, DeviceMmioError> {
    tables
        .reads
        .iter()
        .filter(|read| read.firmware == firmware)
        .map(|read| {
            let real = tables.real(firmware, read.bus, read.device, read.region)?;
            Ok((real + read.offset, read))
        })
        .collect()
}

/// Declares each MMIO region of the devices at `firmware` an unmodelled
/// span of `mem`. In those spans it declares these words:
/// - each register word that a source gives at `firmware`, as a sourced
///   word;
/// - some operational registers and the PS3 setup registers of each EHCI
///   controller at `firmware`, as register words;
/// - some operational registers of each OpenHCI controller at `firmware`,
///   as register words.
///
/// # Errors
///
/// Returns one of these:
/// - [`DeviceMmioError::NoRealAddress`] when a region, a word or a
///   controller has no real address. The function then declares nothing;
/// - [`DeviceMmioError::NoEhciRule`] when an EHCI controller is at a
///   firmware with no register rule. The function then declares nothing;
/// - [`DeviceMmioError::NoOhciExpiry`] when an OpenHCI controller has no
///   register expiry. The function then declares nothing;
/// - the refusal of [`GuestMemory::declare_unmodelled`] when a region
///   overlaps a region of `mem` or another span, or runs past the end of
///   the address space;
/// - the refusal of [`GuestMemory::declare_sourced_word`] when a word is
///   not an aligned word of one span, or repeats a word and reader;
/// - the refusal of a register file, reader or writer declaration.
pub(super) fn declare_device_mmio(
    mem: &mut GuestMemory,
    firmware: &str,
) -> Result<(), DeviceMmioError> {
    declare_from(mem, SHIPPED, firmware)
}

/// Declares the device MMIO of `tables` at `firmware` in `mem`, as
/// [`declare_device_mmio`] does.
fn declare_from(
    mem: &mut GuestMemory,
    tables: MmioTables<'_>,
    firmware: &str,
) -> Result<(), DeviceMmioError> {
    let regions: Vec<_> = regions_of(tables, firmware).collect::<Result<_, _>>()?;
    let words = words_of(tables, firmware)?;
    let controllers = ehci::controllers_of(tables, firmware)?;
    let companions = ohci::controllers_of(tables, firmware)?;
    for (real, region) in regions {
        mem.declare_unmodelled(real, region.size)?;
    }
    for (real, read) in words {
        mem.declare_sourced_word(real, read.value, read.reader)?;
    }
    ehci::declare_ehci(mem, firmware, &controllers)?;
    ohci::declare_ohci(mem, firmware, &companions)?;
    Ok(())
}

/// The device interrupt id of each register file line that
/// [`declare_device_mmio`] declares at `firmware`, by the real address of
/// the file's lowest word.
///
/// # Errors
///
/// Returns the refusal of [`declare_device_mmio`] for a controller with no
/// register expiry, no real address or no interrupt id.
pub(super) fn device_interrupt_routes(firmware: &str) -> Result<Vec<(u64, u64)>, DeviceMmioError> {
    let companions = ohci::controllers_of(SHIPPED, firmware)?;
    Ok(companions
        .iter()
        .map(|c| (c.line_base(), c.interrupt))
        .collect())
}

/// The MMIO region of `tables` at `firmware` that holds the real address
/// `real`, and the bus address of `real` in that region.
///
/// A region with no real address holds no address.
fn region_at<'a>(
    tables: MmioTables<'a>,
    firmware: &'a str,
    real: u64,
) -> Option<(&'a MmioRegion, u64)> {
    regions_of(tables, firmware)
        .filter_map(Result::ok)
        .find_map(|(base, region)| {
            let offset = real.checked_sub(base).filter(|&off| off < region.size)?;
            Some((region, region.address + offset))
        })
}

/// The device access that the fault `fault` of hardware thread `thread`
/// in `result` gives, or `None` for any other fault.
///
/// The fault counts when all of these hold:
/// - it is the PPU's stop at unmodelled storage, or at an access that a
///   register word's model refuses;
/// - the step's diagnostics hold the access's effective and real
///   addresses;
/// - an MMIO region of a device at `firmware` holds the real address.
pub(super) fn device_access(
    firmware: &str,
    thread: u8,
    fault: FaultKind,
    result: &ExecutionStepResult,
) -> Option<DeviceMmioAccess> {
    let cause = DeviceMmioCause::of(fault)?;
    let diag = &result.local_diagnostics;
    let (ea, real) = (diag.faulting_ea?, diag.faulting_ra?);
    let (region, bus_address) = region_at(SHIPPED, firmware, real)?;
    Some(DeviceMmioAccess {
        cause,
        thread,
        pc: diag.pc,
        region: *region,
        bus_address,
        real,
        ea,
    })
}

/// The access to a device-owned byte that the fault `fault` of hardware
/// thread `thread` in `result` gives, or `None` for any other fault.
///
/// The fault counts when all of these hold:
/// - it is the PPU's stop at a byte that a device owns, from an access or
///   from a page table search;
/// - the step's diagnostics hold the byte's real address;
/// - `mem` names a register file that owns the byte;
/// - an MMIO region of a device at `firmware` holds each register file
///   that owns the byte.
pub(super) fn device_owned(
    firmware: &str,
    thread: u8,
    fault: FaultKind,
    result: &ExecutionStepResult,
    mem: &GuestMemory,
) -> Option<DeviceOwnedAccess> {
    let diag = &result.local_diagnostics;
    let cause = match fault {
        FaultKind::Guest(FAULT_DEVICE_OWNED_STORAGE) => DeviceOwnedCause::Storage {
            ea: diag.faulting_ea?,
        },
        FaultKind::Guest(FAULT_DEVICE_OWNED_TABLE) => DeviceOwnedCause::Table,
        _ => return None,
    };
    let real = diag.faulting_ra?;
    let (byte, _) = mem.owned_in(real, 1)?;
    // Every owner must map to a region, so no owner drops out of the stop.
    let mut owners = mem
        .owners_of(byte)
        .into_iter()
        .map(|file| {
            let (region, bus_address) = region_at(SHIPPED, firmware, file)?;
            Some(DeviceOwner {
                region: *region,
                bus_address,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    owners.sort_unstable_by_key(|owner| owner.bus_address);
    Some(DeviceOwnedAccess {
        cause,
        thread,
        pc: diag.pc,
        real,
        owners,
    })
}
