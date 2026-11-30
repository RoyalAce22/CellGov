//! The kernel's stores to the pointer registers of each OpenHCI companion
//! controller at 4.93, through the declared device MMIO.

use cellgov_mem::{GuestMemory, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    HC_BULK_HEAD_ED, HC_COMMAND_STATUS, HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_CONTROL_HEAD_ED,
    HC_HCCA, HC_INTERRUPT_DISABLE,
};

use super::ohci_declare_tests::{
    bases, declared, step, DISABLE_STORE, LIST_STORE, RESET_STORE, STATE_STORE,
};

/// [OFW-4.93 lv2_kernel a:0x800000000024EAE0] stw r3,24(r29).
const HCCA_STORE: u64 = 0x8000_0000_0024_EAE0;
/// [OFW-4.93 lv2_kernel a:0x800000000024EBB8] stw r0,32(r27).
const CONTROL_HEAD_STORE: u64 = 0x8000_0000_0024_EBB8;
/// [OFW-4.93 lv2_kernel a:0x800000000024EBD8] stw r0,40(r26).
const BULK_HEAD_STORE: u64 = 0x8000_0000_0024_EBD8;

/// A bus address in the DMA window that the USB devices map.
const HCCA_BUS: u32 = 0xC001_B000;

/// The memory after the kernel's halt of the controller at `base`.
pub(super) fn halted(base: u64) -> GuestMemory {
    let mut mem = declared();
    assert!(step(
        &mut mem,
        base + HC_INTERRUPT_DISABLE,
        u32::MAX,
        DISABLE_STORE
    ));
    assert!(step(&mut mem, base + HC_CONTROL, 0, LIST_STORE));
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    assert!(step(&mut mem, base + HC_CONTROL, 0, STATE_STORE));
    mem
}

#[test]
fn each_pointer_register_starts_with_only_its_low_bits_known() {
    let mem = declared();
    let base = bases()[0];
    // [OHCI p:117 s:7.2.1] Bits 7:0 of HcHCCA always read 0.
    // [OHCI p:118 s:7.2.3] Bits 3:0 of HcControlHeadED read 0.
    // [OHCI p:119 s:7.2.5] Bits 3:0 of HcBulkHeadED read 0.
    let hcca = mem.register_word(base + HC_HCCA).unwrap();
    assert_eq!(
        hcca,
        RegisterWord {
            value: 0,
            known: 0xFF
        }
    );
    for head in [HC_CONTROL_HEAD_ED, HC_BULK_HEAD_ED] {
        let word = mem.register_word(base + head).unwrap();
        assert_eq!(
            word,
            RegisterWord {
                value: 0,
                known: 0xF
            },
            "{head:x}"
        );
    }
}

#[test]
fn the_kernel_pointer_stores_after_the_halt_land_on_each_companion_controller() {
    let bases = bases();
    assert_eq!(bases.len(), 2);
    for base in bases {
        let mut mem = halted(base);
        assert!(
            step(&mut mem, base + HC_HCCA, HCCA_BUS, HCCA_STORE),
            "{base:x}"
        );
        let hcca = mem.register_word(base + HC_HCCA).unwrap();
        // A bit written as 1 stays unknown; each 0 above bit 7 is known.
        let expected = RegisterWord {
            value: 0,
            known: !HCCA_BUS,
        };
        assert_eq!(hcca, expected, "{base:x}");
        let control_head = HCCA_BUS + 0x400;
        assert!(step(
            &mut mem,
            base + HC_CONTROL_HEAD_ED,
            control_head,
            CONTROL_HEAD_STORE
        ));
        let bulk_head = HCCA_BUS + 0x410;
        assert!(step(
            &mut mem,
            base + HC_BULK_HEAD_ED,
            bulk_head,
            BULK_HEAD_STORE
        ));
        let words = [HC_CONTROL_HEAD_ED, HC_BULK_HEAD_ED].map(|r| mem.register_word(base + r));
        let heads = [control_head, bulk_head].map(|v| Some(RegisterWord::known(v)));
        assert_eq!(words, heads, "{base:x}");
    }
}

#[test]
fn a_pointer_store_before_the_halt_is_refused() {
    let base = bases()[0];
    let mem = declared();
    assert!(!mem.register_store_accepted(base + HC_HCCA, HCCA_BUS, HCCA_STORE));
}

#[test]
fn a_pointer_store_by_an_undeclared_instruction_is_refused() {
    let base = bases()[0];
    let mem = halted(base);
    assert!(mem.register_store_accepted(base + HC_HCCA, HCCA_BUS, HCCA_STORE));
    assert!(!mem.register_store_accepted(base + HC_HCCA, HCCA_BUS, HCCA_STORE + 4));
    let head = base + HC_CONTROL_HEAD_ED;
    assert!(!mem.register_store_accepted(head, HCCA_BUS, HCCA_STORE));
}
