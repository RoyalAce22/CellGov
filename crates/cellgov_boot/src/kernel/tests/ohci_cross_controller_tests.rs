//! The start of one companion controller against the HCCA bytes that the
//! other controller owns: a walk that would read them is refused, and a
//! start that claims bytes the other controller's walk read expires that
//! walk.

use cellgov_mem::{ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, MemError};
use cellgov_ps3_abi::hw::ohci::{
    HC_CONTROL, HC_INTERRUPT_DISABLE, HC_INTERRUPT_SO, HC_INTERRUPT_STATUS, HC_INTERRUPT_UE,
    HC_INTERRUPT_WDH,
};

use super::declare_device_mmio;
use super::ehci_setup_tests::store;
use super::ohci_declare_tests::{step, DISABLE_STORE};
use super::ohci_start_memory_tests::{prepare_at, start, window_at, HCCA_BUS};

/// The real address of the HCCA of the controller that starts second. The
/// HCCA of the controller that starts first is at real address 0.
const SECOND_HCCA: u64 = 0x800;

/// Each order of the starts: the index of the 4.93 controller that starts
/// first, as [`window_at`] counts them, then the index of the other one.
const ORDERS: [(usize, usize); 2] = [(0, 1), (1, 0)];

/// The kernel's start store [OFW-4.93 lv2_kernel a:0x800000000024ECD4].
const START_STORE: u64 = 0x8000_0000_0024_ECD4;

/// The bits that the kernel's ori sets in the loaded HcControl word before
/// the start [OFW-4.93 lv2_kernel a:0x800000000024ECD0].
const START_BITS: u32 = 0xBF;

/// The bus address of the second window of the second controller, which
/// maps the first controller's HCCA page.
const SECOND_WINDOW_BUS: u64 = 0xD000_0000;

/// The status bits that a walk keeps a known 0: SchedulingOverrun,
/// WritebackDoneHead and UnrecoverableError.
const WALKED: u32 = HC_INTERRUPT_SO | HC_INTERRUPT_WDH | HC_INTERRUPT_UE;

fn put(mem: &mut GuestMemory, real: u64, value: u32) {
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

/// A declared 4.93 memory of 4 KiB.
fn declared() -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    mem
}

/// The HcControl word of the kernel's start store on the controller at
/// register base `base`.
fn operational(mem: &GuestMemory, base: u64) -> u32 {
    mem.register_word(base + HC_CONTROL).unwrap().value | START_BITS
}

/// A memory whose controller `first` of [`ORDERS`] runs with its HCCA at
/// real address 0, and whose controller `second` is ready to start with
/// its HCCA at [`SECOND_HCCA`]. The first entry of the interrupt table of
/// `second` points at the zeroed, so idle, ED at the real address `ed` of
/// the HCCA page of `first`. Returns the memory and the register base of
/// `second`.
fn second_reads((first, second): (usize, usize), ed: u64) -> (GuestMemory, u64) {
    let mut mem = declared();
    let first = prepare_at(&mut mem, first, 0, 0x1000);
    start(&mut mem, first);
    let base = prepare_at(&mut mem, second, SECOND_HCCA, 0x800);
    let page = DmaWindow {
        bus_address: SECOND_WINDOW_BUS,
        real: 0,
        ..window_at(second, 0, 0x800)
    };
    mem.apply_dma_window_change(DmaWindowChange::Map(page))
        .unwrap();
    put(&mut mem, SECOND_HCCA, (SECOND_WINDOW_BUS + ed) as u32);
    (mem, base)
}

/// A memory whose controller `first` of [`ORDERS`] runs with its HCCA at
/// real address 0 over a schedule whose first interrupt list holds the
/// zeroed, so idle, ED at the real address `ed`. The controller `second`
/// is ready to start with its HCCA at [`SECOND_HCCA`]. When `quiet`
/// holds, the enables of `first` are each a known 0. Returns the memory
/// and the register bases of `first` and `second`.
fn first_reads((first, second): (usize, usize), ed: u64, quiet: bool) -> (GuestMemory, u64, u64) {
    let mut mem = declared();
    let first = prepare_at(&mut mem, first, 0, 0x1000);
    if quiet {
        let disable = first + HC_INTERRUPT_DISABLE;
        assert!(step(&mut mem, disable, u32::MAX, DISABLE_STORE));
    }
    put(&mut mem, 0, HCCA_BUS + ed as u32);
    start(&mut mem, first);
    let second = prepare_at(&mut mem, second, SECOND_HCCA, 0x800);
    (mem, first, second)
}

#[test]
fn a_walk_that_reads_an_hcca_byte_the_other_controller_owns_refuses_the_start() {
    // [OHCI p:34 s:4.4.1] the first controller owns 80h to FCh of its HCCA.
    for order in ORDERS {
        for (ed, accepted) in [(0x40, true), (0x70, true), (0x80, false), (0xF0, false)] {
            let (mut mem, second) = second_reads(order, ed);
            let control = second + HC_CONTROL;
            let value = operational(&mem, second);
            assert_eq!(
                step(&mut mem, control, value, START_STORE),
                accepted,
                "order {order:?} ed {ed:#x}"
            );
        }
    }
}

#[test]
fn a_start_that_claims_a_byte_the_other_walk_read_is_refused_while_its_sources_are_enabled() {
    // [OHCI p:34 s:4.4.1] the second controller owns 880h to 8FCh.
    for order in ORDERS {
        for (ed, accepted) in [(0x870, true), (0x880, false), (0x8F0, false), (0x900, true)] {
            let (mut mem, first, second) = first_reads(order, ed, false);
            let control = second + HC_CONTROL;
            let value = operational(&mem, second);
            assert_eq!(
                mem.register_store_accepted(control, value, START_STORE),
                accepted,
                "order {order:?} ed {ed:#x}"
            );
            let refusal = MemError::RegisterChangeUnsettled {
                real: first + HC_CONTROL,
                addr: control,
            };
            let expected = if accepted { Ok(()) } else { Err(refusal) };
            assert_eq!(
                store(&mut mem, control, value),
                expected,
                "order {order:?} ed {ed:#x}"
            );
            let status = mem.register_word(first + HC_INTERRUPT_STATUS).unwrap();
            assert_eq!(status.known & WALKED, WALKED, "order {order:?} ed {ed:#x}");
        }
    }
}

#[test]
fn a_start_that_claims_a_byte_the_other_walk_read_forgets_that_walk_while_its_sources_are_disabled()
{
    for order in ORDERS {
        for (ed, kept) in [(0x880, false), (0x900, true)] {
            let (mut mem, first, second) = first_reads(order, ed, true);
            let value = operational(&mem, second);
            assert!(step(&mut mem, second + HC_CONTROL, value, START_STORE));
            let status = mem.register_word(first + HC_INTERRUPT_STATUS).unwrap();
            let known = if kept { WALKED } else { 0 };
            assert_eq!(status.known & WALKED, known, "order {order:?} ed {ed:#x}");
        }
    }
}
