//! The controller's expiry settles a change to a walked DMA window only
//! while USBINTR enables none of the sources that the walk supported.

use cellgov_mem::RegisterWord;

use super::periodic_enable_rule_tests::running_words;
use super::{expire_walk, recorded, INTR, RECORD, WORDS};

/// A generation that the record holds.
const RECORDED: u64 = 0x1_0000_0007;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC0-0x8000000000245ED8] The kernel stores r11 = 23 to USBINTR after the periodic enable.
const KERNEL_INTERRUPTS: u32 = 0x17;

/// [EHCI p:22 s:2.3.3] Bit 2 of USBINTR is Port Change Interrupt Enable, which no walk supports.
const PORT_CHANGE_ENABLE: u32 = 0x04;

/// The running words with `interrupts` in USBINTR and [`RECORDED`] in
/// the record.
fn words(interrupts: RegisterWord) -> [RegisterWord; WORDS] {
    let mut words = running_words();
    words[INTR] = interrupts;
    words[RECORD] = RegisterWord::known((RECORDED >> 32) as u32);
    words[RECORD + 1] = RegisterWord::known(RECORDED as u32);
    words
}

#[test]
fn an_ended_recorded_generation_is_refused_while_usbintr_enables_a_walked_source() {
    let mut after = words(RegisterWord::known(KERNEL_INTERRUPTS));
    assert!(!expire_walk(&mut after, &[RECORDED]));
    assert_eq!(recorded(&after).count(), 0);
}

#[test]
fn an_ended_recorded_generation_is_refused_while_a_walked_enable_bit_is_unknown() {
    let mut after = words(RegisterWord {
        value: 0,
        known: !0x01,
    });
    assert!(!expire_walk(&mut after, &[RECORDED]));
}

#[test]
fn an_ended_recorded_generation_settles_while_usbintr_enables_only_port_change() {
    let mut after = words(RegisterWord::known(PORT_CHANGE_ENABLE));
    assert!(expire_walk(&mut after, &[RECORDED]));
    assert_eq!(recorded(&after).count(), 0);
}

#[test]
fn a_generation_that_the_record_does_not_hold_settles_and_changes_nothing() {
    let before = words(RegisterWord::known(KERNEL_INTERRUPTS));
    let mut after = before;
    assert!(expire_walk(&mut after, &[RECORDED + 1]));
    assert_eq!(after, before);
}
