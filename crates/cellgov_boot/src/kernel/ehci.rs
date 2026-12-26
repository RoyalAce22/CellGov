//! The operational registers of the EHCI host controllers in a kernel
//! run, and the rule that applies a store to them.
//!
//! The run models these registers of each controller of
//! [`EHCI_CONTROLLERS`] as register words:
//! - USBCMD, USBSTS and USBINTR;
//! - PERIODICLISTBASE and ASYNCLISTADDR;
//! - CONFIGFLAG;
//! - FRINDEX;
//! - PORTSC of each port;
//! - the PS3 setup registers `insnreg01`, `insnreg02` and `insnreg03`.
//!
//! No source gives their state when the kernel starts, so each word
//! starts with no known bit. The rule accepts only these stores, and a
//! refused store stops the run:
//! - a store of 0 to USBINTR, which disables every interrupt, and a store
//!   to USBINTR of the running controller that enables only interrupts
//!   whose USBSTS bit is a known 0;
//! - a store to USBCMD that clears Run/Stop: the controller halts at the
//!   store, so USBSTS gets HCHalted = 1;
//! - a store to USBCMD that sets Run/Stop while the controller is halted,
//!   when the schedule that it enables holds no active descriptor. The
//!   rule reads the schedule in guest memory through the controller's
//!   DMA windows;
//! - a store to USBCMD that sets Periodic Schedule Enable while the
//!   controller runs, when each entry of the frame list that the Frame
//!   List Size field selects reaches only idle queue heads and inactive
//!   isochronous descriptors;
//! - a store to USBCMD that sets HCRESET while HCHalted is 1: the reset
//!   ends at the store. It sets USBCMD, USBSTS, USBINTR, CONFIGFLAG and
//!   FRINDEX to their initial values. It sets PERIODICLISTBASE,
//!   ASYNCLISTADDR and the setup registers to unknown values. It sets each
//!   PORTSC word to its default under the machine configuration and the
//!   controller's PPC ([`port_after_reset`]);
//! - a store to CONFIGFLAG of 0 or of the Configure Flag alone. The
//!   register then holds the stored word, and the Port Owner bit of each
//!   PORTSC follows it ([`port_owner_after`]). No other word changes;
//! - a store to PERIODICLISTBASE by the instruction of a row of
//!   [`EHCI_ADDRESS_STORES`], while the periodic schedule is known to be
//!   disabled. The register then holds bits 31:12 of the stored word;
//! - a store to ASYNCLISTADDR by the instruction of a row of
//!   [`EHCI_ADDRESS_STORES`], while the asynchronous schedule is known
//!   to be disabled. The register then holds the stored word;
//! - a store to a setup register of the word that a row of
//!   [`EHCI_SETUP_STORES`] at the controller's firmware gives for it.
//!   The setup register then holds that word. The run declares the store
//!   instruction of each such row as a writer of the register;
//! - a store to a setup register that writes back the word that a row of
//!   [`EHCI_SETUP_BIT_SETS`] loads, with the row's bits set. This rule
//!   rests on an assumption that no source supports;
//! - a store to PORTSC that writes back the word that a row of
//!   [`EHCI_PORT_POWER_SETS`] loads, with Port Power set, while the ports
//!   are idle ([`store_port_bits`]). Port Power is then a known 1.
//!
//! The run declares the load of each [`EHCI_SETUP_BIT_SETS`] row as a
//! reader that keeps no bit. Each other load of a setup register stops
//! the run. The run declares the load of each [`EHCI_PORT_READERS`] row
//! as a reader of each PORTSC word, so the load gets its word only while
//! each bit that it keeps is known. It declares the load of each
//! [`EHCI_PORT_POWER_SETS`] row the same way, keeping the row's bits, and
//! its store as the writer that passes back each other bit.
//!
//! While the controller runs, FRINDEX counts the micro-frames in guest time
//! ([`frame_index`]). While it is halted, FRINDEX keeps its value. These
//! accesses stop the run:
//! - a store to FRINDEX. The specification permits one only while the
//!   controller is halted, and the kernel code that CellGov read makes none;
//! - each use of Frame List Rollover, which follows the same count. It
//!   stays unknown while the controller runs. The kernel clears it with a
//!   store to USBSTS and takes it as an interrupt, and the run models
//!   neither.
//!
//! Each accepted walk of a schedule records the real addresses of the
//! words that it read in record words of the file. When a write changes a
//! recorded byte, or the hypervisor changes the DMA windows of the
//! controller's device, the rule makes USB Interrupt, USB Error
//! Interrupt, Host System Error and HCHalted unknown in USBSTS, Run/Stop
//! unknown in USBCMD, and FRINDEX unknown.
//!
//! Facts: `topic:hw.ehci.frame_index`.

use std::cell::RefCell;
use std::collections::BTreeSet;

use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, MemError, RegisterChange, RegisterExpiry,
    RegisterPassBack, RegisterRule, RegisterStore, RegisterTick, RegisterWord,
};
use cellgov_ps3_abi::hw::ehci::{
    EhciPortBitSet, EhciSetupBitSet, EhciSetupStore, ASYNCLISTADDR, ASYNCLISTADDR_ZERO_BITS,
    CONFIGFLAG, CONFIGFLAG_CF, CONFIGFLAG_RESET_VALUE, EHCI_ADDRESS_STORES, EHCI_CONTROLLERS,
    EHCI_FRAME_INDEX_READERS, EHCI_PORTS, EHCI_PORT_POWER_SETS, EHCI_PORT_READERS,
    EHCI_RESET_READERS, EHCI_SETUP_BIT_SETS, EHCI_SETUP_STORES, FRAME_LIST_ENTRIES,
    FRAME_LIST_ENTRY_BYTES, FRAME_LIST_MAX_ENTRIES, FRINDEX, FRINDEX_INDEX_BITS,
    FRINDEX_RESET_VALUE, INSNREG01, INSNREG02, INSNREG03, ITD_ACTIVE, ITD_BYTES, ITD_TRANSACTIONS,
    LINK_ADDRESS_BITS, LINK_TERMINATE, LINK_TYPE_BITS, LINK_TYPE_ITD, LINK_TYPE_QH, LINK_TYPE_SITD,
    MICRO_FRAME_USEC, PERIODICLISTBASE, PERIODICLISTBASE_RESERVED_BITS, PORTSC, PORTSC_CHANGE_BITS,
    PORTSC_LINE_STATUS, PORTSC_PO, PORTSC_PP, PORTSC_PR, PORTSC_RESET_VALUE, QH_BYTES,
    QH_CHARACTERISTICS, QH_RL_BITS, QH_TOKEN, SCHEDULE_PAGE_BYTES, SITD_ACTIVE, SITD_C_MASK_BITS,
    SITD_SCHEDULE_CONTROL, SITD_S_MASK_BITS, SITD_TRANSFER_STATE, TOKEN_ACTIVE, TOKEN_HALTED,
    USBCMD, USBCMD_ASE, USBCMD_FLS_BITS, USBCMD_HCRESET, USBCMD_ITC_BITS, USBCMD_ITC_VALUES,
    USBCMD_PARK_BITS, USBCMD_PARK_COUNT_BITS, USBCMD_PARK_ENABLE, USBCMD_PSE, USBCMD_RESET_VALUE,
    USBCMD_RS, USBINTR, USBINTR_RESERVED_BITS, USBINTR_RESET_VALUE, USBSTS, USBSTS_ASS, USBSTS_FLR,
    USBSTS_HCHALTED, USBSTS_HSE, USBSTS_PSS, USBSTS_RECLAMATION, USBSTS_RESET_VALUE,
    USBSTS_USBERRINT, USBSTS_USBINT,
};

use super::machine_config::{PortState, MACHINE};
use super::mmio_real::{DeviceMmioError, MmioTables};

#[cfg(test)]
#[path = "tests/ehci_firmware_rule_tests.rs"]
mod firmware_rule_tests;

#[cfg(test)]
#[path = "tests/ehci_bit_set_rule_tests.rs"]
mod bit_set_rule_tests;

#[cfg(test)]
#[path = "tests/ehci_async_list_rule_tests.rs"]
mod async_list_rule_tests;

#[cfg(test)]
#[path = "tests/ehci_periodic_list_rule_tests.rs"]
mod periodic_list_rule_tests;

#[cfg(test)]
#[path = "tests/ehci_start_rule_tests.rs"]
mod start_rule_tests;

#[cfg(test)]
#[path = "tests/ehci_periodic_enable_rule_tests.rs"]
mod periodic_enable_rule_tests;

#[cfg(test)]
#[path = "tests/ehci_periodic_iso_rule_tests.rs"]
mod periodic_iso_rule_tests;

#[cfg(test)]
#[path = "tests/ehci_frame_list_size_tests.rs"]
mod frame_list_size_tests;

#[cfg(test)]
#[path = "tests/ehci_interrupt_enable_tests.rs"]
mod interrupt_enable_tests;

#[cfg(test)]
#[path = "tests/ehci_page_span_tests.rs"]
mod page_span_tests;

#[cfg(test)]
#[path = "tests/ehci_walk_record_tests.rs"]
mod walk_record_tests;

#[cfg(test)]
#[path = "tests/ehci_configflag_rule_tests.rs"]
mod configflag_rule_tests;

#[cfg(test)]
#[path = "tests/ehci_expiry_settle_tests.rs"]
mod expiry_settle_tests;
#[cfg(test)]
#[path = "tests/ehci_port_config_tests.rs"]
mod port_config_tests;

#[cfg(test)]
#[path = "tests/ehci_port_status_tests.rs"]
mod port_status_tests;

#[cfg(test)]
#[path = "tests/ehci_port_power_tests.rs"]
mod port_power_tests;

#[cfg(test)]
#[path = "tests/ehci_port_owner_tests.rs"]
mod port_owner_tests;

/// The memory of the controller of bus 1 device 1, as `mem` holds it.
/// Each call leaks one empty set of read windows.
#[cfg(test)]
fn test_memory(mem: &GuestMemory) -> ControllerMemory<'_> {
    ControllerMemory {
        dma: mem.dma_view(),
        bus: 1,
        device: 1,
        read: Box::leak(Box::default()),
    }
}

/// The index of each register in a controller's register file.
const CMD: usize = 0;
const STS: usize = 1;
const INTR: usize = 2;
const INSN01: usize = 3;
const INSN03: usize = 4;
const INSN02: usize = 5;
const ASYNC: usize = 6;
const PERIODIC: usize = 7;
const CFG: usize = 8;
const FRAME: usize = 9;
/// The index of PORTSC of port 1. PORTSC of port n is at `PORT + n - 1`.
const PORT: usize = 10;

/// The number of registers in a controller's register file.
const REGISTER_COUNT: usize = PORT + EHCI_PORTS;

/// The index of the first of two words that hold the guest tick of the
/// start: bits 63:32, then bits 31:0. Each store or change that ends the
/// count of FRINDEX makes both words 0.
const STARTED_AT: usize = REGISTER_COUNT;

/// The guest ticks of one micro-frame.
const MICRO_FRAME_TICKS: u64 = cellgov_time::usec_to_ticks(MICRO_FRAME_USEC);

/// The most byte ranges that the walk record holds.
///
/// A walk that the limits accept reads these ranges at most:
/// - one range of frame list entries;
/// - two ranges for each queue head or siTD, and one for each iTD;
/// - at most [`WALK_LIMIT`] elements of the asynchronous schedule and
///   [`PERIODIC_WALK_LIMIT`] elements of the periodic schedule.
const RECORD_SLOTS: usize = 1 + 2 * (WALK_LIMIT + PERIODIC_WALK_LIMIT);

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
const RECORD: usize = STARTED_AT + 2;

/// The number of words in a controller's register file: the registers, the
/// tick of the start, then the walk record.
const WORDS: usize = RECORD + SLOT_WORDS * RECORD_SLOTS;

/// The USBSTS interrupt bits that are known 0 only while the walked
/// schedules stay idle: USB Interrupt, USB Error Interrupt and Host
/// System Error.
const WALKED_SOURCES: u32 = USBSTS_USBINT | USBSTS_USBERRINT | USBSTS_HSE;

/// The offset of each register of the file from the operational base, in
/// the order of the indexes.
const REGISTERS: [u64; REGISTER_COUNT] = {
    let mut offsets = [0; REGISTER_COUNT];
    let named = [
        USBCMD,
        USBSTS,
        USBINTR,
        INSNREG01,
        INSNREG03,
        INSNREG02,
        ASYNCLISTADDR,
        PERIODICLISTBASE,
        CONFIGFLAG,
        FRINDEX,
    ];
    let mut index = 0;
    while index < PORT {
        offsets[index] = named[index];
        index += 1;
    }
    while index < REGISTER_COUNT {
        offsets[index] = port_offset(index - PORT);
        index += 1;
    }
    offsets
};

/// The offset of PORTSC of the port at index `port` (port number
/// `port + 1`) from the operational base.
const fn port_offset(port: usize) -> u64 {
    PORTSC + 4 * port as u64
}

/// The rule of each controller of [`EHCI_CONTROLLERS`], in the order of
/// the table. The array has the length of the table, so a new controller
/// row does not compile without its own rule.
const RULES: [RegisterRule; EHCI_CONTROLLERS.len()] =
    [store_operational::<0>, store_operational::<1>];

/// The expiry of each controller of [`EHCI_CONTROLLERS`], in the order of
/// the table.
const EXPIRIES: [RegisterExpiry; EHCI_CONTROLLERS.len()] = [expire_walk::<0>, expire_walk::<1>];

/// The real address of the operational registers of each EHCI controller
/// of `tables` at `firmware`, with the rule and the expiry of that
/// controller.
///
/// Each controller gets the rule and the expiry of its own device
/// ([`rule_of`]).
///
/// # Errors
///
/// Returns one of these for the first controller that fails:
/// - [`DeviceMmioError::NoEhciRule`] when the controller has no rule;
/// - [`DeviceMmioError::NoRealAddress`] when the controller's region has
///   no real address.
pub(super) fn controllers_of(
    tables: MmioTables<'_>,
    firmware: &str,
) -> Result<Vec<(u64, RegisterRule, RegisterExpiry)>, DeviceMmioError> {
    tables
        .controllers
        .iter()
        .filter(|c| c.firmware == firmware)
        .map(|c| {
            let (rule, expiry) =
                rule_of(firmware, c.bus, c.device).ok_or_else(|| DeviceMmioError::NoEhciRule {
                    firmware: firmware.to_owned(),
                    bus: c.bus,
                    device: c.device,
                })?;
            let real = tables.real(firmware, c.bus, c.device, c.region)?;
            Ok((real + c.operational, rule, expiry))
        })
        .collect()
}

/// The rule and the expiry of the EHCI controller of device `device` of
/// bus `bus` at `firmware`, or `None` when no controller of
/// [`EHCI_CONTROLLERS`] is that device.
///
/// They are the entries of [`RULES`] and [`EXPIRIES`] at the index of
/// that controller. The rule reads guest memory through the DMA windows
/// of that device only.
fn rule_of(firmware: &str, bus: u64, device: u64) -> Option<(RegisterRule, RegisterExpiry)> {
    EHCI_CONTROLLERS
        .iter()
        .zip(RULES.into_iter().zip(EXPIRIES))
        .find_map(|(c, pair)| {
            ((c.firmware, c.bus, c.device) == (firmware, bus, device)).then_some(pair)
        })
}

/// Declares the registers of each controller of `controllers` as a
/// register file of `mem`.
///
/// Each entry of `controllers` holds the real address of one controller's
/// operational registers, and the rule and the expiry of that controller.
/// The function also declares these:
/// - the clock of FRINDEX ([`count_frames`]);
/// - the readers of [`EHCI_RESET_READERS`] and of
///   [`EHCI_FRAME_INDEX_READERS`];
/// - the load of each row of [`EHCI_PORT_READERS`] at `firmware`, as a
///   reader of PORTSC of each port;
/// - the store instruction of each row of [`EHCI_SETUP_STORES`] at
///   `firmware`, as a writer of its setup register;
/// - for each row of [`EHCI_SETUP_BIT_SETS`] at `firmware`, its load as
///   a reader that keeps no bit, and its store as the writer that passes
///   back each bit outside the row's bits;
/// - the store instruction of each row of [`EHCI_ADDRESS_STORES`] at
///   `firmware`, as a writer of its register.
///
/// # Errors
///
/// Returns the refusal of [`GuestMemory::declare_registers_with_record`],
/// [`GuestMemory::declare_register_clock`],
/// [`GuestMemory::declare_register_reader`] or
/// [`GuestMemory::declare_register_writer`]. The memory refuses a
/// register outside the controller's unmodelled span.
pub(super) fn declare_ehci(
    mem: &mut GuestMemory,
    firmware: &str,
    controllers: &[(u64, RegisterRule, RegisterExpiry)],
) -> Result<(), MemError> {
    for &(base, rule, expiry) in controllers {
        let words = REGISTERS.map(|offset| (base + offset, RegisterWord::UNKNOWN));
        mem.declare_registers_with_record(&words, WORDS - REGISTER_COUNT, rule, Some(expiry))?;
        mem.declare_register_clock(base + FRINDEX, count_frames)?;
        let reads = EHCI_RESET_READERS
            .iter()
            .chain(EHCI_FRAME_INDEX_READERS)
            .filter(|r| r.firmware == firmware);
        for read in reads {
            let real = base + read.register;
            let pass_back = read.writer.map(|store| RegisterPassBack {
                store,
                bits: read.passes,
            });
            mem.declare_register_reader(real, read.reader, read.kept, pass_back)?;
        }
        let port_reads = EHCI_PORT_READERS.iter().filter(|r| r.firmware == firmware);
        for read in port_reads {
            for port in 0..EHCI_PORTS {
                mem.declare_register_reader(
                    base + port_offset(port),
                    read.reader,
                    read.kept,
                    None,
                )?;
            }
        }
        let power_sets = EHCI_PORT_POWER_SETS
            .iter()
            .filter(|s| s.firmware == firmware);
        for set in power_sets {
            for port in 0..EHCI_PORTS {
                let real = base + port_offset(port);
                let pass_back = RegisterPassBack {
                    store: set.store,
                    bits: !set.bits,
                };
                mem.declare_register_reader(real, set.reader, set.bits, Some(pass_back))?;
                mem.declare_register_writer(real, set.store)?;
            }
        }
        let stores = EHCI_SETUP_STORES.iter().filter(|s| s.firmware == firmware);
        for store in stores {
            mem.declare_register_writer(base + store.register, store.store)?;
        }
        let sets = EHCI_SETUP_BIT_SETS
            .iter()
            .filter(|s| s.firmware == firmware);
        for set in sets {
            let real = base + set.register;
            let pass_back = RegisterPassBack {
                store: set.store,
                bits: !set.bits,
            };
            mem.declare_register_reader(real, set.reader, 0, Some(pass_back))?;
            mem.declare_register_writer(real, set.store)?;
        }
        let addresses = EHCI_ADDRESS_STORES
            .iter()
            .filter(|s| s.firmware == firmware);
        for address in addresses {
            mem.declare_register_writer(base + address.register, address.store)?;
        }
    }
    Ok(())
}

/// The rule of the register file of the controller at index `C` of
/// [`EHCI_CONTROLLERS`]. A setup register takes only the stores of the
/// [`EHCI_SETUP_STORES`] and [`EHCI_SETUP_BIT_SETS`] rows at that
/// controller's firmware.
fn store_operational<const C: usize>(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let controller = const { EHCI_CONTROLLERS[C] };
    let read = RefCell::default();
    let memory = ControllerMemory {
        dma,
        bus: controller.bus,
        device: controller.device,
        read: &read,
    };
    apply_store(
        controller.firmware,
        EHCI_SETUP_STORES,
        EHCI_SETUP_BIT_SETS,
        words,
        index,
        store,
        memory,
    )
}

/// The clock of the register file of each controller: FRINDEX at `tick`,
/// or `None` while the controller is not known to run ([`frame_index`]).
fn count_frames(words: &[RegisterWord], tick: RegisterTick) -> Option<(usize, u32)> {
    let words = <&[RegisterWord; WORDS]>::try_from(words).ok()?;
    frame_index(words, tick).map(|index| (FRAME, index))
}

/// The Frame Index of the running controller at `tick`, or `None` when
/// Run/Stop is not a known 1.
///
/// The index is the FRINDEX word that the start found, plus one for each
/// whole micro-frame since the tick of the start. It wraps in its 14 bits.
/// It does not change before the start, for a thread whose clock is behind
/// the start.
///
/// The count needs no enabled schedule: the running controller sends the
/// start of each frame before software enables one, and the frame number
/// follows the index. Software can store an index only to a halted
/// controller, so CellGov takes it that a halted controller keeps the word
/// and that a start counts on from it.
///
/// CellGov chose the phase: the first micro-frame begins at the start, so
/// the first increment comes one whole micro-frame later. No source gives
/// the time from the start to the first increment. CellGov also counts in
/// guest time with no drift, but on the console the controller has a clock
/// of its own.
///
/// [EHCI p:24 s:2.3.4] The Frame Index increments at the end of each micro-frame.
/// [EHCI p:53 s:4.1] After software sets Run/Stop, enabled high-speed ports carry SOFs while the schedules are not yet enabled.
/// [EHCI p:65 s:4.5] The SOF value is coupled to bits 13:3 of FRINDEX.
/// [EHCI p:23 s:2.3.4] Software cannot write FRINDEX unless the controller is halted.
fn frame_index(words: &[RegisterWord; WORDS], tick: RegisterTick) -> Option<u32> {
    let cmd = words[CMD];
    if cmd.known & cmd.value & USBCMD_RS == 0 {
        return None;
    }
    let started_at =
        (u64::from(words[STARTED_AT].value) << 32) | u64::from(words[STARTED_AT + 1].value);
    let passed = tick.0.saturating_sub(started_at) / MICRO_FRAME_TICKS;
    // The mask keeps 14 bits, so the cast loses none of them.
    let passed = (passed & u64::from(FRINDEX_INDEX_BITS)) as u32;
    Some((words[FRAME].value + passed) & FRINDEX_INDEX_BITS)
}

/// Keeps `tick` as the tick of the start.
fn set_started_at(words: &mut [RegisterWord; WORDS], tick: RegisterTick) {
    // Each half of the tick fills one word.
    words[STARTED_AT] = RegisterWord::known((tick.0 >> 32) as u32);
    words[STARTED_AT + 1] = RegisterWord::known(tick.0 as u32);
}

/// Stops the count of FRINDEX at `tick`: the word then holds the index that
/// the controller reached. A word with an unknown bit keeps it unknown.
///
/// CellGov drops the part of the last micro-frame, so a new start begins a
/// whole micro-frame. No source gives what the controller does with it.
fn stop_frames(words: &mut [RegisterWord; WORDS], tick: RegisterTick) {
    if let Some(index) = frame_index(words, tick) {
        words[FRAME].value = index & words[FRAME].known;
    }
    set_started_at(words, RegisterTick(0));
}

/// The guest memory that a controller reads by DMA: the view of the
/// memory and the controller's bus id and device id.
#[derive(Clone, Copy)]
struct ControllerMemory<'a> {
    dma: DmaView<'a>,
    bus: u64,
    device: u64,
    /// The real address of each word that one rule call read.
    read: &'a RefCell<BTreeSet<u64>>,
}

impl ControllerMemory<'_> {
    /// Reads a big-endian descriptor word and records its real address.
    ///
    /// Returns `None` in these cases:
    ///
    /// - No DMA window of the controller holds the word.
    /// - A device owns a byte of the word.
    ///
    /// The memory cannot expire the record when a device writes its own bytes.
    ///
    /// The rule assumes that the controller reads its descriptors big-endian, because
    /// the kernel writes them big-endian.
    ///
    /// Facts: `topic:hw.ehci.schedule_that_the_kernel_builds`.
    fn word(&self, bus_address: u64) -> Option<u32> {
        let dma = self.dma;
        let real = dma.real_address(self.bus, self.device, bus_address)?;
        if dma.owned(real, 4) {
            return None;
        }
        let word = dma.read_be_u32(self.bus, self.device, bus_address)?;
        self.read.borrow_mut().insert(real);
        Some(word)
    }
}

/// Applies `store` to the word at `index` of a controller at `firmware`.
/// Its setup registers take only the stores of the `setup` and
/// `bit_sets` rows at `firmware`. The file holds the words of
/// [`REGISTERS`]; the rule refuses every store to a file of another
/// length. A store that starts the controller reads the schedule
/// through `memory`. Before each store, the rule expires a walk record
/// that no longer holds ([`expire_record`]).
fn apply_store(
    firmware: &str,
    setup: &[EhciSetupStore],
    bit_sets: &[EhciSetupBitSet],
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    memory: ControllerMemory<'_>,
) -> bool {
    let Ok(words) = <&mut [RegisterWord; WORDS]>::try_from(words) else {
        return false;
    };
    expire_record(words, memory);
    match index {
        CMD => {
            let ppc = port_power_control(firmware, memory.bus, memory.device);
            store_usbcmd(words, store, memory, ppc)
        }
        INTR => store_usbintr(words, store),
        INSN01 | INSN03 => store_setup(firmware, setup, words, index, store),
        INSN02 => store_setup_bits(firmware, bit_sets, words, index, store),
        ASYNC => store_async_list(words, store),
        PERIODIC => store_periodic_list(words, store),
        CFG => store_configflag(words, store, MACHINE.ports),
        port if (PORT..REGISTER_COUNT).contains(&port) => store_port_bits(
            firmware,
            EHCI_PORT_POWER_SETS,
            words,
            port,
            store,
            MACHINE.ports,
        ),
        _ => false,
    }
}

/// A store to PORTSC that writes back the word that a `sets` row at
/// `firmware` loads, with the row's bits set.
///
/// The rule accepts the store only when all of these hold:
/// - `ports` is idle;
/// - the code sets each bit of the row itself;
/// - each other bit that the code sets itself is known and equal to the
///   bit in the word;
/// - the code writes no 1 to a change bit, which the store would clear.
///
/// The word then holds the row's bits as known 1s. Each bit that the
/// store passes back keeps its state, so an unknown bit stays unknown.
/// With idle ports, power to a port connects no device, so no status or
/// change bit moves.
///
/// The result is the same under each PPC, so the rule does not read the
/// controller's PPC.
///
/// [EHCI p:27 s:2.3.9] Port Power is a read-only 1 when PPC = 0, and the port's power switch when PPC = 1. A store of 1 leaves it 1 under either PPC.
/// [EHCI p:29 s:2.3.9] Port Enable/Disable Change and Over-current Change are R/WC: a write of 1 clears them.
/// [EHCI p:29 s:2.3.9] Connect Status Change is R/WC: a write of 1 clears it.
/// [EHCI p:30 s:2.3.9] Current Connect Status is 1 only when a device is present on the port.
fn store_port_bits(
    firmware: &str,
    sets: &[EhciPortBitSet],
    words: &mut [RegisterWord; WORDS],
    index: usize,
    store: RegisterStore,
    ports: PortState,
) -> bool {
    let Some(set) = sets.iter().find(|s| s.firmware == firmware) else {
        return false;
    };
    let word = words[index];
    let others = store.own & !set.bits;
    let sets_bits = store.own & store.value & set.bits == set.bits;
    let clears_change = store.own & store.value & PORTSC_CHANGE_BITS != 0;
    let changes_other = others & !word.known != 0 || (store.value ^ word.value) & others != 0;
    if !ports.is_idle() || !sets_bits || clears_change || changes_other {
        return false;
    }
    words[index] = RegisterWord {
        value: word.value | set.bits,
        known: word.known | set.bits,
    };
    true
}

/// Returns true when `bit` of `word` is known and 0.
fn known_clear(word: RegisterWord, bit: u32) -> bool {
    word.known & bit != 0 && word.value & bit == 0
}

/// The ranges of real addresses that the walk record holds, in the order
/// of their start.
fn recorded(words: &[RegisterWord; WORDS]) -> impl Iterator<Item = ByteRange> + '_ {
    words[RECORD..]
        .as_chunks::<SLOT_WORDS>()
        .0
        .iter()
        .map(|slot| {
            let start = (u64::from(slot[0].value) << 32) | u64::from(slot[1].value);
            (start, u64::from(slot[2].value))
        })
        .take_while(|&(_, length)| length != 0)
        .filter_map(|(start, length)| ByteRange::new(GuestAddr::new(start), length))
}

/// Empties each slot of the walk record.
fn clear_record(words: &mut [RegisterWord; WORDS]) {
    words[RECORD..].fill(RegisterWord::known(0));
}

/// Adds the bytes of each word that the walk of a schedule read to the
/// walk record. The record joins the ranges that overlap or touch.
/// Returns `false` when the record would then hold more ranges than
/// [`RECORD_SLOTS`].
///
/// The record keeps the ranges of earlier walks. A periodic enable
/// leaves the asynchronous schedule of the start running, so the known 0s
/// still rest on the bytes that the start's walk read. [`expire_record`]
/// ran before the store, so no write changed a recorded byte since the
/// walk read it.
fn record_walk(words: &mut [RegisterWord; WORDS], memory: ControllerMemory<'_>) -> bool {
    let read = memory.read.borrow();
    let mut ranges: Vec<(u64, u64)> = recorded(words)
        .map(|r| (r.start().raw(), r.end().raw()))
        .chain(read.iter().map(|&real| (real, real.saturating_add(4))))
        .collect();
    ranges.sort_unstable();
    let mut joined: Vec<(u64, u64)> = Vec::new();
    for (start, end) in ranges {
        match joined.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => joined.push((start, end)),
        }
    }
    if joined.len() > RECORD_SLOTS {
        return false;
    }
    let mut slots = Vec::with_capacity(joined.len());
    for (start, end) in joined {
        let Ok(length) = u32::try_from(end - start) else {
            return false;
        };
        slots.push((start, length));
    }
    clear_record(words);
    for (slot, (start, length)) in words[RECORD..]
        .as_chunks_mut::<SLOT_WORDS>()
        .0
        .iter_mut()
        .zip(slots)
    {
        // Each half of the start fills one word.
        slot[0] = RegisterWord::known((start >> 32) as u32);
        slot[1] = RegisterWord::known(start as u32);
        slot[2] = RegisterWord::known(length);
    }
    true
}

/// Runs [`forget_walk`] when an earlier write of the batch in the view of
/// `memory` writes a recorded byte.
///
/// The check of a batch runs [`expire_walk`] for each write before the
/// store, so the record that the rule reads already holds. This check
/// also covers the earlier writes of the batch, in the view.
fn expire_record(words: &mut [RegisterWord; WORDS], memory: ControllerMemory<'_>) {
    if recorded(words).any(|range| memory.dma.written_earlier(range)) {
        forget_walk(words);
    }
}

/// The expiry of the register file of the controller at index `C` of
/// [`EHCI_CONTROLLERS`]. It runs [`forget_walk`] when the walk record
/// holds a range and one of these holds:
/// - a write of `change` writes a recorded byte;
/// - the hypervisor changed the DMA windows of the controller's device,
///   so a bus address that the walk read can map to other memory.
///
/// A write to a byte that the walk did not read keeps the walk. The walk
/// read each word that decides what the controller does with an idle
/// element, so such a write cannot change what the controller does.
///
/// The memory runs the expiry in the commit that makes the change, so a
/// load of USBCMD or USBSTS never gets a bit that the record no longer
/// supports. The expiry changes no file of another length.
///
/// The expiry returns `false` when it forgets the walk while USBINTR
/// enables, or may enable, a source of [`WALKED_SOURCES`]. That source
/// can then interrupt with no later load or store, and the model does
/// not deliver the interrupt. So the memory refuses the change.
///
/// [EHCI p:22 s:2.3.3] The host controller interrupts when a USBINTR enable bit and its USBSTS bit are both 1.
fn expire_walk<const C: usize>(words: &mut [RegisterWord], change: &RegisterChange<'_>) -> bool {
    let Ok(words) = <&mut [RegisterWord; WORDS]>::try_from(words) else {
        return true;
    };
    let controller = const { EHCI_CONTROLLERS[C] };
    let remapped = change
        .remapped
        .contains(&(controller.bus, controller.device));
    let rests =
        recorded(words).any(|range| remapped || change.written.iter().any(|w| w.overlaps(range)));
    if !rests {
        return true;
    }
    forget_walk(words);
    let enables = words[INTR];
    enables.known & WALKED_SOURCES == WALKED_SOURCES && enables.value & WALKED_SOURCES == 0
}

/// Makes FRINDEX, the bits of [`WALKED_SOURCES`], HCHalted and Run/Stop
/// unknown and empties the walk record.
///
/// Writes to recorded bytes or a remap of the controller's DMA windows invalidate the walk.
/// The controller can complete a transfer and clear its Active bit before the next store.
/// A second walk cannot establish that the controller stayed idle.
/// A fetch outside a DMA window can also halt the controller with a host system error.
///
/// [EHCI p:68 s:4.7.1] When a transaction of an iTD is complete, the host controller clears the Active bit and writes the status back.
/// [EHCI p:21 s:2.3.2] On a host system error, the controller clears Run/Stop and then sets HCHalted when it stops.
fn forget_walk(words: &mut [RegisterWord; WORDS]) {
    let (cmd, status) = (words[CMD], words[STS]);
    let stopped = WALKED_SOURCES | USBSTS_HCHALTED;
    words[STS] = RegisterWord {
        value: status.value & !stopped,
        known: status.known & !stopped,
    };
    words[CMD] = RegisterWord {
        value: cmd.value & !USBCMD_RS,
        known: cmd.known & !USBCMD_RS,
    };
    // The controller may have stopped at an unknown time, and FRINDEX with
    // it.
    words[FRAME] = RegisterWord::UNKNOWN;
    set_started_at(words, RegisterTick(0));
    clear_record(words);
}

/// A store to ASYNCLISTADDR: only while USBCMD holds a known 0
/// Asynchronous Schedule Enable bit and USBSTS a known 0 Asynchronous
/// Schedule Status bit.
///
/// The register then holds the stored word with bits 4:0 at 0. The
/// controller does not read the schedule while it is disabled. So the
/// store changes no other word, and the run starts no transfer. The rule
/// refuses a store with a bit that is not the code's own, because the
/// register would then hold an unknown bit as known.
///
/// [EHCI p:71 s:4.8] Software may write this register with defined results only when the schedule is disabled: Asynchronous Schedule Enable and Asynchronous Schedule Status are zero.
/// [EHCI p:71 s:4.8] When Asynchronous Schedule Enable is zero, the host controller does not access the asynchronous schedule through ASYNCLISTADDR.
fn store_async_list(words: &mut [RegisterWord; WORDS], store: RegisterStore) -> bool {
    if store.own != u32::MAX
        || !known_clear(words[CMD], USBCMD_ASE)
        || !known_clear(words[STS], USBSTS_ASS)
    {
        return false;
    }
    words[ASYNC] = RegisterWord::known(store.value & !ASYNCLISTADDR_ZERO_BITS);
    true
}

/// A store to PERIODICLISTBASE: only while USBCMD holds a known 0
/// Periodic Schedule Enable bit and USBSTS a known 0 Periodic Schedule
/// Status bit.
///
/// The rule also refuses these stores:
/// - a store with a bit that is not the code's own;
/// - a store with a bit of 11:0 set, which software must write as 0.
///
/// The register then holds bits 31:12 of the stored word. Bits 11:0 stay
/// unknown, because the specification gives no value for them. The
/// controller does not read the frame list while the schedule is
/// disabled. So the store changes no other word, and the run starts no
/// transfer. The specification does not limit the stores to this
/// register to a disabled schedule, as it does for ASYNCLISTADDR. The
/// rule refuses a store while the schedule can run, because the run does
/// not model a controller that reads the frame list.
///
/// [EHCI p:25 s:2.3.6] Software loads this register before the host controller starts the schedule. Bits 11:0 must be written as 0s, and during runtime their values are undefined.
/// [EHCI p:66 s:4.6] When Periodic Schedule Enable is zero, the host controller does not access the periodic frame list through PERIODICLISTBASE.
/// [EHCI p:21 s:2.3.2] When Periodic Schedule Status and Periodic Schedule Enable have the same value, the periodic schedule is enabled (1) or disabled (0).
fn store_periodic_list(words: &mut [RegisterWord; WORDS], store: RegisterStore) -> bool {
    if store.own != u32::MAX
        || store.value & PERIODICLISTBASE_RESERVED_BITS != 0
        || !known_clear(words[CMD], USBCMD_PSE)
        || !known_clear(words[STS], USBSTS_PSS)
    {
        return false;
    }
    words[PERIODIC] = RegisterWord {
        value: store.value,
        known: !PERIODICLISTBASE_RESERVED_BITS,
    };
    true
}

/// A store to a setup register that writes the word back with the bits
/// of a `bit_sets` row at `firmware` set.
///
/// The rule accepts the store when all of these hold:
/// - the store sets each bit of the row;
/// - each other bit that the code sets itself is known, and the store
///   does not change it.
///
/// Each other bit is a bit that the store passes back. It keeps its
/// state, so an unknown bit stays unknown, and the rule invents no value
/// for it. The rule assumes that the store changes nothing else. No
/// source gives the effect of the row's bits on the controller. The run
/// models no such effect, so no other word and no transfer changes.
fn store_setup_bits(
    firmware: &str,
    bit_sets: &[EhciSetupBitSet],
    words: &mut [RegisterWord; WORDS],
    index: usize,
    store: RegisterStore,
) -> bool {
    let Some(set) = bit_sets
        .iter()
        .find(|s| s.firmware == firmware && s.register == REGISTERS[index])
    else {
        return false;
    };
    let word = words[index];
    let others = store.own & !set.bits;
    let sets_bits = store.own & store.value & set.bits == set.bits;
    if !sets_bits || others & !word.known != 0 || (store.value ^ word.value) & others != 0 {
        return false;
    }
    words[index] = RegisterWord {
        value: word.value | set.bits,
        known: word.known | set.bits,
    };
    true
}

/// A store to a setup register: only a word that a `setup` row at
/// `firmware` stores to that register, set by the code itself. A
/// firmware with no such row has no setup word, so the rule refuses each
/// store. No source gives what the word does to the controller, so the
/// rule changes no other word.
fn store_setup(
    firmware: &str,
    setup: &[EhciSetupStore],
    words: &mut [RegisterWord; WORDS],
    index: usize,
    store: RegisterStore,
) -> bool {
    let sourced = setup.iter().any(|s| {
        s.firmware == firmware && s.register == REGISTERS[index] && s.value == store.value
    });
    if store.own != u32::MAX || !sourced {
        return false;
    }
    words[index] = RegisterWord::known(store.value);
    true
}

/// A store to USBINTR that the code sets itself.
///
/// The rule accepts a store of 0 in each state. It accepts a store that
/// enables an interrupt only when all of these hold:
/// - bits 31:6 of the store are 0;
/// - USBCMD holds a known 1 Run/Stop bit;
/// - the USBSTS bit of each enabled interrupt is a known 0.
///
/// So the enable raises no interrupt at the store. The start of the
/// controller makes Frame List Rollover unknown, so the rule refuses its
/// enable. USBINTR then holds the stored word.
///
/// [EHCI p:22 s:2.3.3] When an enable bit is 1 and the matching USBSTS interrupt is active, the controller generates an interrupt. The default value is 0.
fn store_usbintr(words: &mut [RegisterWord; WORDS], store: RegisterStore) -> bool {
    let enables = store.value;
    let status = words[STS];
    let accepted = store.own == u32::MAX
        && (enables == USBINTR_RESET_VALUE
            || (enables & USBINTR_RESERVED_BITS == 0
                && words[CMD].known & words[CMD].value & USBCMD_RS != 0
                && status.known & enables == enables
                && status.value & enables == 0));
    if !accepted {
        return false;
    }
    words[INTR] = RegisterWord::known(enables);
    true
}

/// A store to CONFIGFLAG that the code sets itself.
///
/// The rule accepts a store whose bits 31:1 are 0, in each state of
/// USBINTR, while `ports` is idle. CONFIGFLAG then holds the stored
/// word, the Port Owner bit of each PORTSC follows it
/// ([`port_owner_after`]), and USBSTS keeps Port Change Detect. The
/// rule refuses each store while `ports` has a device or an
/// over-current.
///
/// `ports` is the state that the machine configuration declares for each
/// port of the controller ([`MACHINE`]). With idle ports, a change of the
/// Configure Flag moves the ports between controllers and sets no source
/// of Port Change Detect:
/// - Connect Status Change needs a change of Current Connect Status, and
///   no port has a device;
/// - Port Enable/Disable Change needs an enabled port that a port error
///   disables, and only the reset of a high-speed device enables a port;
/// - Over-current Change needs a change of Over-current Active;
/// - the controller sets Force Port Resume only on a suspended port, and
///   a disabled port is not suspended.
///
/// [EHCI p:22 s:2.3.2] The controller sets Port Change Detect when a port whose Port Owner is 0 has a change bit transition from 0 to 1, or a Force Port Resume from a J-K transition.
/// [EHCI p:55 s:4.2.1] A change of the Configure Flag routes every port to this controller (from 0 to 1) or to the companion controllers (from 1 to 0).
/// [EHCI p:27 s:2.3.9] Port Owner goes to 0 when the Configure Flag changes from 0 to 1, and to 1 whenever the Configure Flag is 0.
/// [EHCI p:26 s:2.3.9] A host controller reset leaves each port with no device connected and disabled.
/// [EHCI p:29 s:2.3.9] The controller sets each change bit of PORTSC only on a change of its status bit, and Force Port Resume only on a J-to-K transition while the port is suspended.
/// [EHCI p:28 s:2.3.9] A port is in the suspend state only while Port Enabled is 1.
fn store_configflag(
    words: &mut [RegisterWord; WORDS],
    store: RegisterStore,
    ports: PortState,
) -> bool {
    if !ports.is_idle() || store.own != u32::MAX || store.value & !CONFIGFLAG_CF != 0 {
        return false;
    }
    let before = words[CFG];
    words[CFG] = RegisterWord::known(store.value);
    for port in &mut words[PORT..REGISTER_COUNT] {
        let owner = port_owner_after(before, store.value, *port);
        *port = RegisterWord {
            value: (port.value & !PORTSC_PO) | (owner.value & PORTSC_PO),
            known: (port.known & !PORTSC_PO) | (owner.known & PORTSC_PO),
        };
    }
    true
}

/// The Port Owner bit of a port that held `port` after a store of `flag`
/// to CONFIGFLAG, which held `before`, in bit [`PORTSC_PO`] of the result:
/// - a known 1 when `flag` is 0;
/// - a known 0 when `flag` is 1 and `before` held a known 0 Configure
///   Flag;
/// - the Port Owner of `port` when `flag` is 1 and `before` held a known
///   1 Configure Flag. The store does not change the flag;
/// - a known 0 when `flag` is 1, the Configure Flag was unknown and the
///   Port Owner of `port` is a known 0. Both values of the flag give 0;
/// - unknown in the other cases.
///
/// [EHCI p:27 s:2.3.9] Port Owner goes to 0 when the Configure Flag changes from 0 to 1, and it is 1 whenever the Configure Flag is 0.
fn port_owner_after(before: RegisterWord, flag: u32, port: RegisterWord) -> RegisterWord {
    let flag_known = before.known & CONFIGFLAG_CF != 0;
    let was_set = before.value & CONFIGFLAG_CF != 0;
    let owner_clear = port.known & PORTSC_PO != 0 && port.value & PORTSC_PO == 0;
    if flag & CONFIGFLAG_CF == 0 {
        RegisterWord::known(PORTSC_PO)
    } else if flag_known && !was_set {
        RegisterWord::known(0)
    } else if flag_known {
        RegisterWord {
            value: port.value & PORTSC_PO,
            known: port.known & PORTSC_PO,
        }
    } else if owner_clear {
        RegisterWord::known(0)
    } else {
        RegisterWord::UNKNOWN
    }
}

/// PORTSC of each port after a host controller reset while each port is
/// in the state `ports`, on a controller whose PPC is `ppc`.
///
/// The word gets its default value. Port Power is the inverse of `ppc`,
/// and it is unknown when `ppc` is `None`. These bits stay unknown too:
/// - Line Status, which follows the signal lines;
/// - while `ports` is not idle, each status and change bit of a
///   device or an over-current. Only Port Reset, Port Owner and a
///   Port Power that `ppc` gives stay known.
///
/// With idle ports, no device connects, so no port enables or suspends,
/// and no over-current occurs.
///
/// [EHCI p:26 s:2.3.9] A host controller reset resets PORTSC: no device connected and the port disabled. Its default is 00002000h with PPC = 1 and 00003000h with PPC = 0.
fn port_after_reset(ports: PortState, ppc: Option<bool>) -> RegisterWord {
    let mut known = if ports.is_idle() {
        !(PORTSC_PP | PORTSC_LINE_STATUS)
    } else {
        PORTSC_PR | PORTSC_PO
    };
    let mut value = PORTSC_RESET_VALUE & known;
    if let Some(switched) = ppc {
        known |= PORTSC_PP;
        if !switched {
            value |= PORTSC_PP;
        }
    }
    RegisterWord { value, known }
}

/// The PPC of the controller of [`EHCI_CONTROLLERS`] at `firmware` that
/// is device `device` of bus `bus`, or `None` when no row gives it.
fn port_power_control(firmware: &str, bus: u64, device: u64) -> Option<bool> {
    EHCI_CONTROLLERS
        .iter()
        .find(|c| (c.firmware, c.bus, c.device) == (firmware, bus, device))
        .and_then(|c| c.port_power_control)
}

/// A store to USBCMD.
///
/// A store may also hold bits that the code stores back unchanged. Those
/// bits keep their state. Only the store that a reader names as the store
/// of its loaded word passes a bit back; each 0 of any other store is the
/// code's own. A store whose own Run/Stop bit is 1 goes to one of these:
/// - [`store_periodic_enable`] when USBCMD holds a known 1 Run/Stop bit;
/// - [`store_start`] otherwise.
///
/// The rule refuses any other store when one of its
/// own bits outside Run/Stop and HCRESET is one of these in USBCMD:
/// - unknown;
/// - of another value.
///
/// A reset sets each PORTSC word to its default on a controller whose
/// PPC is `ppc` ([`port_after_reset`]).
///
/// [EHCI p:20 s:2.3.1] The controller halts within 16 micro-frames after Run/Stop clears.
/// The model starts the controller only with a schedule that holds no
/// active descriptor, so no transaction is in flight, and it halts at
/// once. The specification gives the reset no minimum time, so
/// HCRESET reads 0 at the first load after the store.
/// [EHCI p:20 s:2.3.1] Software should not set HCRESET while HCHalted is 0, as the result is undefined, and a write of 0 to HCRESET does not end a reset early.
fn store_usbcmd(
    words: &mut [RegisterWord; WORDS],
    store: RegisterStore,
    memory: ControllerMemory<'_>,
    ppc: Option<bool>,
) -> bool {
    let cmd = words[CMD];
    if store.own & store.value & USBCMD_RS != 0 {
        if cmd.known & cmd.value & USBCMD_RS != 0 {
            return store_periodic_enable(words, store, memory);
        }
        return store_start(words, store, memory);
    }
    let unmodelled = store.own & !(USBCMD_RS | USBCMD_HCRESET);
    if unmodelled & !cmd.known != 0 || (store.value ^ cmd.value) & unmodelled != 0 {
        return false;
    }
    let own = |bit: u32| store.own & bit != 0;
    let set = |bit: u32| store.value & bit != 0;
    if own(USBCMD_HCRESET) && set(USBCMD_HCRESET) {
        let status = words[STS];
        if status.known & status.value & USBSTS_HCHALTED == 0 {
            return false;
        }
        words[CMD] = RegisterWord {
            value: USBCMD_RESET_VALUE,
            known: !USBCMD_PARK_BITS,
        };
        words[STS] = RegisterWord::known(USBSTS_RESET_VALUE);
        words[INTR] = RegisterWord::known(USBINTR_RESET_VALUE);
        // [EHCI p:25 s:2.3.8] A host controller reset resets CONFIGFLAG to its default value of 0.
        words[CFG] = RegisterWord::known(CONFIGFLAG_RESET_VALUE);
        words[FRAME] = RegisterWord::known(FRINDEX_RESET_VALUE);
        set_started_at(words, RegisterTick(0));
        // [EHCI p:71 s:4.8] The default value of ASYNCLISTADDR after reset is undefined.
        words[ASYNC] = RegisterWord::UNKNOWN;
        // [EHCI p:53 s:4.1] Table 4-1 gives PERIODICLISTBASE an undefined value after reset.
        words[PERIODIC] = RegisterWord::UNKNOWN;
        // Linux `drivers/usb/host/ehci-ps3.c`, `ps3_ehci_setup_insnreg`,
        // says that a host controller reset returns the setup registers
        // to their chip defaults. No source gives those defaults.
        words[INSN01] = RegisterWord::UNKNOWN;
        words[INSN02] = RegisterWord::UNKNOWN;
        words[INSN03] = RegisterWord::UNKNOWN;
        words[PORT..REGISTER_COUNT].fill(port_after_reset(MACHINE.ports, ppc));
        clear_record(words);
        return true;
    }
    if own(USBCMD_RS) {
        // The halted controller reads no schedule, so later writes cannot
        // set a bit of the walked sources.
        clear_record(words);
        stop_frames(words, memory.dma.tick());
        words[CMD] = RegisterWord {
            value: cmd.value & !USBCMD_RS,
            known: cmd.known | USBCMD_RS,
        };
        let status = words[STS];
        words[STS] = RegisterWord {
            value: status.value | USBSTS_HCHALTED,
            known: status.known | USBSTS_HCHALTED,
        };
    }
    true
}

/// The bits of USBCMD that a store that starts the controller may change.
const START_BITS: u32 = USBCMD_RS
    | USBCMD_ASE
    | USBCMD_PSE
    | USBCMD_FLS_BITS
    | USBCMD_PARK_ENABLE
    | USBCMD_PARK_COUNT_BITS
    | USBCMD_ITC_BITS;

/// The bits of USBCMD that are unknown after a start. Each of them is R/W
/// only when a capability bit of HCCPARAMS is 1, and no source gives
/// HCCPARAMS.
///
/// The Frame List Size field keeps the value that the start stores. This
/// is an assumption: the controller uses the size that the kernel
/// programs, so the Programmable Frame List Flag of HCCPARAMS is 1. These
/// facts support it:
/// - the kernel programs a 256-entry list and does not read HCCPARAMS;
/// - in a boot of that kernel, entry 256 of the frame list links to an
///   address outside each DMA window of the controller;
/// - a controller that reads entry 256 gets a host system error, which
///   stops it;
/// - the reference console runs that kernel with working USB.
///
/// The rule assumes no other field of HCCPARAMS.
///
/// [EHCI p:21 s:2.3.2] On a host system error, the controller sets Host System Error and clears Run/Stop.
///
/// Facts: `topic:hw.ehci.schedule_that_the_kernel_builds`.
const START_UNKNOWN: u32 = USBCMD_PARK_ENABLE | USBCMD_PARK_COUNT_BITS;

/// The most queue heads that the walk of the asynchronous schedule reads.
///
/// Facts: `topic:hw.ehci.schedule_that_the_kernel_builds`.
const WALK_LIMIT: usize = 64;

/// A store to USBCMD that sets Run/Stop, which starts the controller.
///
/// The rule accepts the store only when all of these hold:
/// - each bit of the store is the code's own;
/// - USBCMD holds a known 0 Run/Stop bit, and USBSTS a known 1 HCHalted
///   bit;
/// - each bit outside [`START_BITS`] is known and keeps its value;
/// - the Interrupt Threshold Control field holds a valid value;
/// - the Frame List Size field does not hold the reserved value 11b;
/// - the Park Mode Count is not 0 while the store sets Park Mode Enable;
/// - the store holds a 0 Periodic Schedule Enable;
/// - the store may write each schedule enable bit
///   ([`schedule_enable_allowed`]);
/// - when the store sets Asynchronous Schedule Enable, each queue head of
///   the schedule is idle ([`async_schedule_idle`]), and the walk record
///   holds each word that the walk read ([`record_walk`]).
///
/// USBCMD then holds the stored word, with the bits of [`START_UNKNOWN`]
/// unknown. USBSTS gets HCHalted = 0. Frame List Rollover becomes unknown,
/// because the running controller sets it in each pass of the frame list.
/// The other interrupt status bits keep their state:
/// - USB Interrupt and USB Error Interrupt need a transaction, and each
///   schedule that the rules accept holds only idle elements;
/// - Host System Error needs a failed access, and the walks read each
///   word that the controller fetches inside a DMA window;
/// - these three bits stay known only while no change ends the walk
///   record ([`expire_walk`]). So do the known 1 Run/Stop and the known 0
///   HCHalted, which a host system error ends;
/// - Port Change Detect needs a change on a port with Port Owner 0, or a
///   store that sets the Port Owner bit of a connected port. The machine
///   configuration declares each port idle ([`MACHINE`]), so no port
///   changes ([`store_configflag`]). The only PORTSC store that the rule
///   accepts sets Port Power on an idle port, which changes no status
///   ([`store_port_bits`]);
/// - Interrupt on Async Advance needs the doorbell, which the rules
///   refuse.
///
/// A rule that makes one of these sources possible must make its bit
/// unknown. With the asynchronous schedule enabled, Asynchronous Schedule
/// Status and Reclamation become unknown too, and ASYNCLISTADDR keeps only
/// its bits 4:0 known, because the running controller moves it along the
/// list.
///
/// [EHCI p:21 s:2.3.2] HCHalted is 0 whenever Run/Stop is 1.
/// [EHCI p:22 s:2.3.2] Port Change Detect is set by a change on a port whose Port Owner is 0, or by a connect change after software writes 1 to a port's Port Owner bit.
/// [EHCI p:20 s:2.3.1] A host controller reset returns the ownership of each port to the companion host controllers.
/// [EHCI p:19 s:2.3.1] Frame List Size 11b is reserved.
/// [EHCI p:71 s:4.8] When the controller completes the asynchronous schedule, ASYNCLISTADDR keeps the horizontal pointer of the last queue head that it read.
/// [EHCI p:21 s:2.3.2] Asynchronous Schedule Status reports the real status of the schedule, which can lag the enable bit.
/// [EHCI p:18 s:2.3.1] Software must not change the Interrupt Threshold Control while HCHalted is 0, and only its valid values have defined results.
fn store_start(
    words: &mut [RegisterWord; WORDS],
    store: RegisterStore,
    memory: ControllerMemory<'_>,
) -> bool {
    let (cmd, status) = (words[CMD], words[STS]);
    let others = !START_BITS;
    let itc = (store.value & USBCMD_ITC_BITS) >> USBCMD_ITC_BITS.trailing_zeros();
    let parks = store.value & USBCMD_PARK_ENABLE != 0;
    let park_count = store.value & USBCMD_PARK_COUNT_BITS;
    let enables_async = store.value & USBCMD_ASE != 0;
    let accepted = store.own == u32::MAX
        && known_clear(cmd, USBCMD_RS)
        && status.known & status.value & USBSTS_HCHALTED != 0
        && others & !cmd.known == 0
        && (store.value ^ cmd.value) & others == 0
        && USBCMD_ITC_VALUES.contains(&itc)
        && store.value & USBCMD_FLS_BITS != USBCMD_FLS_BITS
        && !(parks && park_count == 0)
        && store.value & USBCMD_PSE == 0
        && schedule_enable_allowed(cmd, status, store.value, USBCMD_PSE, USBSTS_PSS)
        && schedule_enable_allowed(cmd, status, store.value, USBCMD_ASE, USBSTS_ASS)
        && (!enables_async || async_schedule_idle(words[ASYNC], memory));
    if !accepted {
        return false;
    }
    if !enables_async {
        clear_record(words);
    } else if !record_walk(words, memory) {
        return false;
    }
    set_started_at(words, memory.dma.tick());
    words[CMD] = RegisterWord {
        value: store.value & !START_UNKNOWN,
        known: !START_UNKNOWN,
    };
    let mut running = USBSTS_FLR | USBSTS_HCHALTED;
    if enables_async {
        running |= USBSTS_ASS | USBSTS_RECLAMATION;
        words[ASYNC] = RegisterWord {
            value: 0,
            known: ASYNCLISTADDR_ZERO_BITS,
        };
    }
    words[STS] = RegisterWord {
        value: status.value & !running,
        known: (status.known & !running) | USBSTS_HCHALTED,
    };
    true
}

/// Whether software may store `value` to USBCMD, for the schedule whose
/// enable bit is `enable` and whose USBSTS bit is `running`.
///
/// The enable bit must be known in `cmd`. One of these must also hold:
/// - the store keeps the enable bit;
/// - the `running` bit is known in `status` and equal to the enable bit.
///
/// [EHCI p:71 s:4.8] Software must not change Asynchronous Schedule Enable unless it equals Asynchronous Schedule Status.
/// [EHCI p:66 s:4.6] Software must not change Periodic Schedule Enable unless it equals Periodic Schedule Status.
fn schedule_enable_allowed(
    cmd: RegisterWord,
    status: RegisterWord,
    value: u32,
    enable: u32,
    running: u32,
) -> bool {
    let enabled = cmd.value & enable != 0;
    let keeps = (value & enable != 0) == enabled;
    let settled = status.known & running != 0 && (status.value & running != 0) == enabled;
    cmd.known & enable != 0 && (keeps || settled)
}

/// Whether the asynchronous schedule at ASYNCLISTADDR holds only idle
/// queue heads, so the running controller writes nothing to guest memory.
///
/// The walk starts at the known value of `list` and follows each
/// horizontal link until it meets an address that it read before. It
/// gives `false` when one of these holds:
/// - `list` has a bit that is not known;
/// - a word of a queue head is outside the controller's DMA windows;
/// - a device owns a byte of a word of a queue head;
/// - a queue head is not idle ([`idle_queue_head`]);
/// - a link does not reference a queue head;
/// - the list holds more than [`WALK_LIMIT`] queue heads.
///
/// [EHCI p:47 s:3.6.1] The controller ignores the Terminate bit of a queue head in the asynchronous schedule, so the walk follows each link.
fn async_schedule_idle(list: RegisterWord, memory: ControllerMemory<'_>) -> bool {
    if list.known != u32::MAX {
        return false;
    }
    let mut seen: Vec<u32> = Vec::new();
    let mut at = list.value & LINK_ADDRESS_BITS;
    while !seen.contains(&at) {
        if seen.len() == WALK_LIMIT {
            return false;
        }
        seen.push(at);
        let Some(link) = idle_queue_head(at, memory) else {
            return false;
        };
        if link & LINK_TYPE_BITS != LINK_TYPE_QH {
            return false;
        }
        at = link & LINK_ADDRESS_BITS;
    }
    true
}

/// The maximum number of distinct elements in a periodic schedule walk.
///
/// Facts: `topic:hw.ehci.schedule_that_the_kernel_builds`.
const PERIODIC_WALK_LIMIT: usize = 2 * FRAME_LIST_MAX_ENTRIES as usize;

/// A store to USBCMD that sets Periodic Schedule Enable while the
/// controller runs.
///
/// The rule accepts the store only when all of these hold:
/// - USBCMD holds a known 1 Run/Stop bit and a known 0 Periodic Schedule
///   Enable bit;
/// - USBSTS holds a known 0 HCHalted bit and a known 0 Periodic Schedule
///   Status bit;
/// - the store sets Periodic Schedule Enable as the code's own bit;
/// - each other own bit of the store is known and keeps its value;
/// - the frame list reaches only idle elements
///   ([`periodic_schedule_idle`]);
/// - the walk record holds each word that the walk read
///   ([`record_walk`]).
///
/// A bit that the store passes back keeps its state, so a bit of
/// [`START_UNKNOWN`] stays unknown. USBCMD then holds a known 1 Periodic
/// Schedule Enable bit. USBSTS gets an unknown Periodic Schedule Status
/// bit.
///
/// [EHCI p:66 s:4.6] Software must not change Periodic Schedule Enable unless it equals Periodic Schedule Status.
/// [EHCI p:21 s:2.3.2] The controller need not enable the periodic schedule at once when software sets Periodic Schedule Enable.
fn store_periodic_enable(
    words: &mut [RegisterWord; WORDS],
    store: RegisterStore,
    memory: ControllerMemory<'_>,
) -> bool {
    let (cmd, status) = (words[CMD], words[STS]);
    let others = store.own & !USBCMD_PSE;
    let accepted = cmd.known & cmd.value & USBCMD_RS != 0
        && known_clear(cmd, USBCMD_PSE)
        && known_clear(status, USBSTS_HCHALTED)
        && known_clear(status, USBSTS_PSS)
        && store.own & store.value & USBCMD_PSE != 0
        && others & !cmd.known == 0
        && (store.value ^ cmd.value) & others == 0
        && periodic_schedule_idle(cmd, words[PERIODIC], memory);
    if !accepted || !record_walk(words, memory) {
        return false;
    }
    words[CMD] = RegisterWord {
        value: cmd.value | USBCMD_PSE,
        known: cmd.known | USBCMD_PSE,
    };
    words[STS] = RegisterWord {
        value: status.value & !USBSTS_PSS,
        known: status.known & !USBSTS_PSS,
    };
    true
}

/// Whether the periodic frame list at `base` reaches only idle elements,
/// so the running controller writes nothing to guest memory.
///
/// The walk reads the entries that the Frame List Size field of `cmd`
/// selects ([`frame_list_entries`]). It gives `false` when one of these
/// holds:
/// - the Frame List Size field holds the reserved value 11b;
/// - a bit of 31:12 of `base` is not known;
/// - an entry is outside the controller's DMA windows;
/// - a device owns a byte of an entry;
/// - an entry reaches an element that is not idle ([`periodic_links_idle`]);
/// - the entries reach more than [`PERIODIC_WALK_LIMIT`] elements.
fn periodic_schedule_idle(
    cmd: RegisterWord,
    base: RegisterWord,
    memory: ControllerMemory<'_>,
) -> bool {
    let Some(entries) = frame_list_entries(cmd) else {
        return false;
    };
    if !base.known & !PERIODICLISTBASE_RESERVED_BITS != 0 {
        return false;
    }
    let base = u64::from(base.value & !PERIODICLISTBASE_RESERVED_BITS);
    let mut seen = BTreeSet::new();
    (0..entries).all(|entry| {
        memory
            .word(base + entry * FRAME_LIST_ENTRY_BYTES)
            .is_some_and(|link| periodic_links_idle(link, &mut seen, memory))
    })
}

/// The number of frame list entries that the controller reads, from the
/// Frame List Size field of `cmd`. It is `None` for the reserved value 11b.
///
/// When a bit of the field is unknown, the walk reads the largest list.
/// Each smaller list is a prefix of that list, so the walk holds for each
/// size.
fn frame_list_entries(cmd: RegisterWord) -> Option<u64> {
    if cmd.known & USBCMD_FLS_BITS != USBCMD_FLS_BITS {
        return Some(FRAME_LIST_MAX_ENTRIES);
    }
    let size = (cmd.value & USBCMD_FLS_BITS) >> USBCMD_FLS_BITS.trailing_zeros();
    usize::try_from(size)
        .ok()
        .and_then(|size| FRAME_LIST_ENTRIES.get(size).copied())
}

/// Whether the periodic link `link` reaches only idle elements.
///
/// The walk follows each next link until it meets a Terminate bit or a
/// link in `seen`. It adds the address and Typ of each element that it
/// reads to `seen`, so an address that a link references with a new Typ
/// is read again. It gives `false` when one of these holds:
/// - a link references an FSTN;
/// - a queue head is not idle ([`idle_queue_head`]);
/// - an iTD is not inactive ([`inactive_itd`]);
/// - an siTD is not inactive ([`inactive_sitd`]);
/// - a word of an element is unreadable;
/// - `seen` grows past [`PERIODIC_WALK_LIMIT`] elements.
fn periodic_links_idle(
    mut link: u32,
    seen: &mut BTreeSet<u32>,
    memory: ControllerMemory<'_>,
) -> bool {
    while link & LINK_TERMINATE == 0 {
        if !seen.insert(link & (LINK_ADDRESS_BITS | LINK_TYPE_BITS)) {
            return true;
        }
        if seen.len() > PERIODIC_WALK_LIMIT {
            return false;
        }
        let at = link & LINK_ADDRESS_BITS;
        let next = match link & LINK_TYPE_BITS {
            LINK_TYPE_QH => idle_queue_head(at, memory),
            LINK_TYPE_ITD => inactive_itd(at, memory),
            LINK_TYPE_SITD => inactive_sitd(at, memory),
            _ => None,
        };
        let Some(next) = next else {
            return false;
        };
        link = next;
    }
    true
}

/// Whether the structure of `bytes` bytes at `at` is inside one 4K page.
///
/// The walk reads only some words of a structure, so a structure that
/// crosses a page could hold a word that the walk does not read outside
/// each DMA window. The check uses the length of the 32-bit layout. The
/// 64-bit layout of each structure is longer, and no source gives which
/// layout the controller uses.
///
/// [EHCI p:31 s:3] Software must keep each data structure that the controller can reach inside one 4K page.
fn within_page(at: u32, bytes: u64) -> bool {
    u64::from(at) % SCHEDULE_PAGE_BYTES + bytes <= SCHEDULE_PAGE_BYTES
}

/// The next link of the iTD at `at`, or `None` when one of these holds:
/// - a transaction of the iTD is active;
/// - a word of the iTD is unreadable;
/// - the iTD crosses a 4K page ([`within_page`]).
///
/// The walk reads each of the eight transaction words, because the
/// controller indexes them by the micro-frame. An iTD with no Active bit
/// then makes the controller go to the next link in each micro-frame.
///
/// [EHCI p:67 s:4.7.1] When the Active bit of the indexed transaction description is 0, the host controller ignores the iTD and follows the Next pointer.
/// [EHCI p:68 s:4.7.1] The host controller writes status back to a transaction description only when it completes a transaction there.
fn inactive_itd(at: u32, memory: ControllerMemory<'_>) -> Option<u32> {
    if !within_page(at, ITD_BYTES) {
        return None;
    }
    let base = u64::from(at);
    let link = memory.word(base)?;
    for offset in ITD_TRANSACTIONS {
        if memory.word(base + offset)? & ITD_ACTIVE != 0 {
            return None;
        }
    }
    Some(link)
}

/// The next link of the siTD at `at`, or `None` when the siTD is not
/// inactive or a word of it is unreadable.
///
/// An siTD is inactive when all of these hold:
/// - its Status has Active = 0;
/// - its S-mask and its C-mask are 0.
///
/// The walk does not read the Back Pointer. The controller fetches its
/// target only for an siTD with Active = 1 in the Do Complete Split state.
/// The specification gives a zero S-mask undefined results. The rule
/// assumes that the controller tests the Active bit first, as the state
/// machine of the specification does.
///
/// [EHCI p:107 s:4.12.3.3] If the Active bit in the Status byte is 0, the host controller ignores the siTD and continues to traverse the periodic schedule.
/// [EHCI p:111 s:4.12.3.3.2.1] The rules for the use of the siTD Back Pointer apply only when the Active bit of the siTD is 1 and its SplitXState is Do Complete Split.
/// [EHCI p:38 s:3.4.2] The controller uses the S-mask and the C-mask together with the Active bit. A zero S-mask in an siTD of the periodic frame list has undefined results.
fn inactive_sitd(at: u32, memory: ControllerMemory<'_>) -> Option<u32> {
    let base = u64::from(at);
    let link = memory.word(base)?;
    let masks = memory.word(base + SITD_SCHEDULE_CONTROL)?;
    let state = memory.word(base + SITD_TRANSFER_STATE)?;
    let inactive = state & SITD_ACTIVE == 0 && masks & (SITD_S_MASK_BITS | SITD_C_MASK_BITS) == 0;
    inactive.then_some(link)
}

/// The horizontal link of the queue head at `at`, or `None` when one of
/// these holds:
/// - the queue head is not idle;
/// - a word of the queue head is unreadable;
/// - the queue head crosses a 4K page ([`within_page`]).
///
/// A queue head is idle when all of these hold:
/// - its overlay token has Halted = 1 and Active = 0, so the controller
///   goes from the fetch to the horizontal link at once;
/// - its Nak Count Reload is 0, so the controller writes no Nak counter
///   to it.
///
/// [EHCI p:80 s:4.10.1] Figure 4-14: from Fetch QH, a queue head whose Halted bit is 1 goes to Follow QH Horizontal Pointer.
/// [EHCI p:79 s:4.9] The controller reloads the Nak counter only of a queue head whose RL field is not zero.
fn idle_queue_head(at: u32, memory: ControllerMemory<'_>) -> Option<u32> {
    if !within_page(at, QH_BYTES) {
        return None;
    }
    let base = u64::from(at);
    let link = memory.word(base)?;
    let characteristics = memory.word(base + QH_CHARACTERISTICS)?;
    let token = memory.word(base + QH_TOKEN)?;
    let idle =
        characteristics & QH_RL_BITS == 0 && token & TOKEN_ACTIVE == 0 && token & TOKEN_HALTED != 0;
    idle.then_some(link)
}
