//! The kernel's stores to the frame timing registers of each OpenHCI
//! companion controller at 4.93, through the declared device MMIO.

use cellgov_mem::{GuestMemory, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    HC_COMMAND_STATUS, HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_FM_INTERVAL, HC_PERIODIC_START,
};

use super::ohci_declare_tests::{bases, declared, step, RESET_STORE, STATE_STORE};
use super::ohci_pointer_tests::halted;

/// [OFW-4.93 lv2_kernel a:0x800000000024ECC0] stw r0,52(r9).
const INTERVAL_STORE: u64 = 0x8000_0000_0024_ECC0;
/// [OFW-4.93 lv2_kernel a:0x800000000024ECC4] stw r10,64(r9).
const PERIODIC_STORE: u64 = 0x8000_0000_0024_ECC4;

/// [OFW-4.93 lv2_kernel a:0x800000000024ECA8-0x800000000024ECB0] lis and
/// ori: FSMPS 0x2778 and FI 0x2EDF.
const INTERVAL_VALUE: u32 = 0x2778_2EDF;
/// [OFW-4.93 lv2_kernel a:0x800000000024ECB4] li r10,10799.
const PERIODIC_VALUE: u32 = 0x2A2F;

/// The memory after the halt of the controller at `base` and the kernel's
/// two frame timing stores.
fn timed(base: u64) -> GuestMemory {
    let mut mem = halted(base);
    let interval = base + HC_FM_INTERVAL;
    assert!(step(&mut mem, interval, INTERVAL_VALUE, INTERVAL_STORE));
    let periodic = base + HC_PERIODIC_START;
    assert!(step(&mut mem, periodic, PERIODIC_VALUE, PERIODIC_STORE));
    mem
}

fn timing(mem: &GuestMemory, base: u64) -> [Option<RegisterWord>; 2] {
    [HC_FM_INTERVAL, HC_PERIODIC_START].map(|r| mem.register_word(base + r))
}

#[test]
fn the_kernel_frame_timing_stores_land_on_each_companion_controller() {
    let bases = bases();
    assert_eq!(bases.len(), 2);
    for base in bases {
        let unknown = Some(RegisterWord::UNKNOWN);
        assert_eq!(timing(&declared(), base), [unknown, unknown], "{base:x}");
        let mem = timed(base);
        // [OHCI p:120 s:7.3.1] Bits 15:14 of HcFmInterval are reserved.
        let interval = RegisterWord {
            value: INTERVAL_VALUE,
            known: 0xFFFF_3FFF,
        };
        // [OHCI p:122 s:7.3.4] Bits 31:14 of HcPeriodicStart are reserved.
        let periodic = RegisterWord {
            value: PERIODIC_VALUE,
            known: 0x3FFF,
        };
        assert_eq!(
            timing(&mem, base),
            [Some(interval), Some(periodic)],
            "{base:x}"
        );
    }
}

#[test]
fn a_frame_timing_store_keeps_the_reserved_bits_unknown() {
    let base = bases()[0];
    let mut mem = halted(base);
    let interval = base + HC_FM_INTERVAL;
    assert!(step(&mut mem, interval, u32::MAX, INTERVAL_STORE));
    let periodic = base + HC_PERIODIC_START;
    assert!(step(&mut mem, periodic, u32::MAX, PERIODIC_STORE));
    let expected = [0xFFFF_3FFF, 0x3FFF].map(|bits| {
        Some(RegisterWord {
            value: bits,
            known: bits,
        })
    });
    assert_eq!(timing(&mem, base), expected);
}

#[test]
fn a_frame_timing_store_outside_a_known_usbreset_is_refused() {
    let base = bases()[0];
    let interval = base + HC_FM_INTERVAL;
    let periodic = base + HC_PERIODIC_START;
    let mem = declared();
    assert!(!mem.register_store_accepted(interval, INTERVAL_VALUE, INTERVAL_STORE));
    assert!(!mem.register_store_accepted(periodic, PERIODIC_VALUE, PERIODIC_STORE));
    // The software reset moves the controller to USBSUSPEND.
    let mut mem = halted(base);
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    assert!(!mem.register_store_accepted(interval, INTERVAL_VALUE, INTERVAL_STORE));
    assert!(!mem.register_store_accepted(periodic, PERIODIC_VALUE, PERIODIC_STORE));
}

#[test]
fn a_frame_timing_store_by_an_undeclared_instruction_is_refused() {
    let base = bases()[0];
    let mem = halted(base);
    let interval = base + HC_FM_INTERVAL;
    assert!(mem.register_store_accepted(interval, INTERVAL_VALUE, INTERVAL_STORE));
    assert!(!mem.register_store_accepted(interval, INTERVAL_VALUE, PERIODIC_STORE));
    assert!(!mem.register_store_accepted(interval, INTERVAL_VALUE, INTERVAL_STORE + 8));
}

#[test]
fn a_software_reset_keeps_only_the_nominal_frame_interval_known() {
    let base = bases()[0];
    let mut mem = halted(base);
    // A FrameInterval other than the nominal one, so that a reset that
    // kept FI would leave 0x3FFF.
    assert!(step(
        &mut mem,
        base + HC_FM_INTERVAL,
        u32::MAX,
        INTERVAL_STORE
    ));
    assert!(step(
        &mut mem,
        base + HC_PERIODIC_START,
        u32::MAX,
        PERIODIC_STORE
    ));
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    // [OHCI p:121 s:7.3.1] A software reset sets FI to its nominal 11,999.
    let interval = RegisterWord {
        value: 0x2EDF,
        known: 0x3FFF,
    };
    let unknown = RegisterWord::UNKNOWN;
    assert_eq!(timing(&mem, base), [Some(interval), Some(unknown)]);
}

#[test]
fn a_store_of_usbreset_keeps_the_frame_timing() {
    let base = bases()[0];
    let mut mem = timed(base);
    let before = timing(&mem, base);
    assert!(step(&mut mem, base + HC_CONTROL, 0, STATE_STORE));
    assert_eq!(timing(&mem, base), before);
}
