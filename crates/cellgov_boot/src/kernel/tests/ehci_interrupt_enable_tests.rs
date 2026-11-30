//! The interrupt enable of a running controller: a store to USBINTR lands
//! only when no interrupt that it enables can be active.

use cellgov_mem::{RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ehci::LINK_TERMINATE;

use super::periodic_enable_rule_tests::{enable, frame_list, running_words, KERNEL_ENABLE};
use super::{apply_store, test_memory, CMD, INTR, STS, WORDS};

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC0-0x8000000000245ED8] The kernel stores r11 = 23 to USBINTR after the periodic enable.
const KERNEL_INTERRUPTS: u32 = 0x17;

/// [EHCI p:21 s:2.3.2] Bit 3 of USBSTS is Frame List Rollover.
const FRAME_LIST_ROLLOVER: u32 = 0x08;

/// The words after the code's own store of `value` to USBINTR, or `None`
/// when the rule refuses it.
fn interrupts(mut words: [RegisterWord; WORDS], value: u32) -> Option<[RegisterWord; WORDS]> {
    let store = RegisterStore {
        value,
        own: u32::MAX,
    };
    let mem = frame_list(LINK_TERMINATE);
    apply_store("4.93", &[], &[], &mut words, INTR, store, test_memory(&mem)).then_some(words)
}

/// The words after the kernel's periodic enable.
fn enabled_words() -> [RegisterWord; WORDS] {
    enable(running_words(), &frame_list(LINK_TERMINATE), KERNEL_ENABLE).expect("the enable lands")
}

#[test]
fn the_kernels_interrupt_enable_after_the_periodic_enable_lands() {
    let words = interrupts(enabled_words(), KERNEL_INTERRUPTS).expect("the store lands");
    assert_eq!(words[INTR], RegisterWord::known(KERNEL_INTERRUPTS));
    assert_eq!(words[STS], enabled_words()[STS]);
}

#[test]
fn an_enable_of_frame_list_rollover_is_refused() {
    assert_eq!(interrupts(enabled_words(), FRAME_LIST_ROLLOVER), None);
}

#[test]
fn an_enable_whose_interrupt_could_be_active_is_refused() {
    type Change = fn(&mut [RegisterWord; WORDS]);
    let cases: [(&str, u32, Change); 6] = [
        ("reserved bit", KERNEL_INTERRUPTS | 0x40, |_| {}),
        ("halted controller", KERNEL_INTERRUPTS, |w| {
            w[CMD].value &= !1
        }),
        ("run/stop unknown", KERNEL_INTERRUPTS, |w| {
            w[CMD].known &= !1
        }),
        ("source unknown", KERNEL_INTERRUPTS, |w| {
            w[STS].known &= !0x04
        }),
        ("source set", KERNEL_INTERRUPTS, |w| w[STS].value |= 0x10),
        ("other source unknown", 0x01, |w| w[STS].known &= !0x01),
    ];
    assert_eq!(cases.len(), 6);
    for (what, value, change) in cases {
        let mut words = enabled_words();
        change(&mut words);
        assert_eq!(interrupts(words, value), None, "{what}");
    }
}

#[test]
fn a_store_that_disables_every_interrupt_lands_in_any_state() {
    let words = interrupts([RegisterWord::UNKNOWN; WORDS], 0).expect("the store lands");
    assert_eq!(words[INTR], RegisterWord::known(0));
}

#[test]
fn an_enable_with_a_bit_the_code_passes_back_is_refused() {
    let mut words = enabled_words();
    let store = RegisterStore {
        value: KERNEL_INTERRUPTS,
        own: !0x01,
    };
    let mem = frame_list(LINK_TERMINATE);
    assert!(!apply_store(
        "4.93",
        &[],
        &[],
        &mut words,
        INTR,
        store,
        test_memory(&mem)
    ));
}
