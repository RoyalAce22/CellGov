//! The controller's expiry settles a change to a walked byte only while
//! USBINTR enables none of the sources that the walk supported.

use cellgov_mem::{ByteRange, GuestAddr, RegisterChange, RegisterWord};
use cellgov_ps3_abi::hw::ehci::EHCI_CONTROLLERS;

use super::periodic_enable_rule_tests::running_words;
use super::{expire_walk, recorded, INTR, RECORD, WORDS};

const RECORDED: u64 = 0x1_0000_0100;

const RECORDED_LENGTH: u32 = 8;

const ENDED: u64 = 7;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC0-0x8000000000245ED8] The kernel stores r11 = 23 to USBINTR after the periodic enable.
const KERNEL_INTERRUPTS: u32 = 0x17;

/// [EHCI p:23 s:2.3.3] Bit 2 of USBINTR is Port Change Interrupt Enable, which no walk supports.
const PORT_CHANGE_ENABLE: u32 = 0x04;

/// The running words with `interrupts` in USBINTR and the range of
/// [`RECORDED`] in the record.
fn words(interrupts: RegisterWord) -> [RegisterWord; WORDS] {
    let mut words = running_words();
    words[INTR] = interrupts;
    words[RECORD] = RegisterWord::known((RECORDED >> 32) as u32);
    words[RECORD + 1] = RegisterWord::known(RECORDED as u32);
    words[RECORD + 2] = RegisterWord::known(RECORDED_LENGTH);
    words
}

fn range(start: u64, length: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(start), length).unwrap()
}

/// The expiry of the controller of bus 1 device 1 for a write over
/// `written` that ends [`ENDED`].
fn expire_write(words: &mut [RegisterWord; WORDS], written: ByteRange) -> bool {
    let change = RegisterChange {
        ended: &[ENDED],
        written: &[written],
        remapped: &[],
    };
    expire_walk::<0>(words, &change)
}

#[test]
fn a_write_to_a_recorded_byte_is_refused_while_usbintr_enables_a_walked_source() {
    let mut after = words(RegisterWord::known(KERNEL_INTERRUPTS));
    assert!(!expire_write(&mut after, range(RECORDED + 7, 1)));
    assert_eq!(recorded(&after).count(), 0);
}

#[test]
fn a_write_to_a_recorded_byte_is_refused_while_a_walked_enable_bit_is_unknown() {
    let mut after = words(RegisterWord {
        value: 0,
        known: !0x01,
    });
    assert!(!expire_write(&mut after, range(RECORDED, 4)));
}

#[test]
fn a_write_to_a_recorded_byte_settles_while_usbintr_enables_only_port_change() {
    let mut after = words(RegisterWord::known(PORT_CHANGE_ENABLE));
    assert!(expire_write(&mut after, range(RECORDED, 4)));
    assert_eq!(recorded(&after).count(), 0);
}

#[test]
fn a_write_beside_each_recorded_byte_settles_and_changes_nothing() {
    let before = words(RegisterWord::known(KERNEL_INTERRUPTS));
    let end = RECORDED + u64::from(RECORDED_LENGTH);
    let cases = [range(RECORDED - 8, 8), range(end, 8)];
    assert_eq!(cases.len(), 2);
    for written in cases {
        let mut after = before;
        assert!(expire_write(&mut after, written), "{written:?}");
        assert_eq!(after, before, "{written:?}");
    }
}

#[test]
fn a_remap_of_the_controllers_bus_and_device_is_refused_and_any_other_pair_settles() {
    let before = words(RegisterWord::known(KERNEL_INTERRUPTS));
    let controller = EHCI_CONTROLLERS[0];
    let cases = [
        (controller.bus, controller.device + 1, true),
        (controller.bus + 1, controller.device, true),
        (controller.bus, controller.device, false),
    ];
    assert_eq!(cases.len(), 3);
    for (bus, device, settles) in cases {
        let mut after = before;
        let change = RegisterChange {
            ended: &[ENDED],
            written: &[],
            remapped: &[(bus, device)],
        };
        let settled = expire_walk::<0>(&mut after, &change);
        assert_eq!(settled, settles, "{bus} {device}");
        assert_eq!(after == before, settles, "{bus} {device}");
    }
}
