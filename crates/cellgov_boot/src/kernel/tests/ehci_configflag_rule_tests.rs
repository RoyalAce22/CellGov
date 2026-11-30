//! CONFIGFLAG as a word of the controller's register file: the reset
//! value, the kernel's load, and the stores that the rule accepts.

use cellgov_mem::{
    ByteRange, GuestAddr, GuestMemory, MemError, RegisterStore, RegisterWord, StagedWrite,
    StagingMemory,
};
use cellgov_ps3_abi::hw::ehci::{
    CONFIGFLAG, EHCI_CONTROLLERS, LINK_TERMINATE, PORTSC_PO, USBCMD, USBINTR, USBSTS,
    USBSTS_RESET_VALUE,
};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::super::declare_device_mmio;
use super::periodic_enable_rule_tests::{enable, frame_list, running_words, KERNEL_ENABLE};
use super::{apply_store, test_memory, CFG, INTR, PORT, REGISTER_COUNT, STS, WORDS};

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC0-0x8000000000245ED8] The kernel stores r11 = 23 to USBINTR before its CONFIGFLAG store.
const KERNEL_INTERRUPTS: u32 = 0x17;

/// [EHCI p:23 s:2.3.3] USBINTR bits 0 and 1 enable USB Interrupt and USB Error Interrupt; bit 2 enables Port Change Detect.
/// [EHCI p:22 s:2.3.3] USBINTR bit 4 enables Host System Error.
const NO_PORT_CHANGE: u32 = 0x13;

/// [EHCI p:22 s:2.3.2] Bit 2 of USBSTS is Port Change Detect.
const PORT_CHANGE: u32 = 0x04;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EDC] lwz r0,64(r10): the kernel's load of CONFIGFLAG.
const CFG_LOAD: u64 = 0x8000_0000_0024_5EDC;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EE4] stw r0,64(r10): the store that writes the word of [`CFG_LOAD`] back.
const CFG_STORE: u64 = 0x8000_0000_0024_5EE4;

/// The words after the code's own store of `value` to the word at
/// `index`, or `None` when the rule refuses it.
fn stored(
    mut words: [RegisterWord; WORDS],
    index: usize,
    value: u32,
    own: u32,
) -> Option<[RegisterWord; WORDS]> {
    let store = RegisterStore { value, own };
    let mem = frame_list(LINK_TERMINATE);
    apply_store(
        "4.93",
        &[],
        &[],
        &mut words,
        index,
        store,
        test_memory(&mem),
    )
    .then_some(words)
}

/// The words of the running controller after the periodic enable and the
/// code's store of `enables` to USBINTR, with CONFIGFLAG a known 0.
fn enabled(enables: u32) -> [RegisterWord; WORDS] {
    let mut words = enable(running_words(), &frame_list(LINK_TERMINATE), KERNEL_ENABLE)
        .expect("the enable lands");
    words[CFG] = RegisterWord::known(0);
    let words = owned_by(words, PORTSC_PO);
    stored(words, INTR, enables, u32::MAX).expect("the interrupt enable lands")
}

/// `words` with the Port Owner bit of each PORTSC a known `owner`, and
/// every other PORTSC bit unknown.
///
/// [EHCI p:27 s:2.3.9] Port Owner goes to 0 when the Configure Flag changes from 0 to 1, and it is 1 whenever the Configure Flag is 0.
fn owned_by(mut words: [RegisterWord; WORDS], owner: u32) -> [RegisterWord; WORDS] {
    words[PORT..REGISTER_COUNT].fill(RegisterWord {
        value: owner,
        known: PORTSC_PO,
    });
    words
}

#[test]
fn the_kernels_configflag_store_after_its_interrupt_enable_keeps_port_change_detect_a_known_0_and_takes_the_ports(
) {
    let before = enabled(KERNEL_INTERRUPTS);
    assert_eq!(before[STS].known & before[STS].value & PORT_CHANGE, 0);
    assert_ne!(before[STS].known & PORT_CHANGE, 0);
    let words = stored(before, CFG, 1, u32::MAX).expect("the store lands");
    let mut expected = before;
    expected[CFG] = RegisterWord::known(1);
    let expected = owned_by(expected, 0);
    assert_eq!(words, expected);
}

#[test]
fn a_store_of_0_over_a_known_0_changes_no_other_word() {
    let before = enabled(NO_PORT_CHANGE);
    let words = stored(before, CFG, 0, u32::MAX).expect("the store lands");
    assert_eq!(words, before);
}

#[test]
fn a_clear_of_a_set_configure_flag_changes_only_configflag_and_the_port_owners() {
    let mut before = enabled(KERNEL_INTERRUPTS);
    before[CFG] = RegisterWord::known(1);
    let before = owned_by(before, 0);
    let words = stored(before, CFG, 0, u32::MAX).expect("the store lands");
    let mut expected = before;
    expected[CFG] = RegisterWord::known(0);
    let expected = owned_by(expected, PORTSC_PO);
    assert_eq!(words, expected);
}

#[test]
fn a_set_of_the_configure_flag_leaves_an_unknown_port_change_detect_and_usbintr_unknown() {
    let mut before = enabled(KERNEL_INTERRUPTS);
    before[STS].known &= !PORT_CHANGE;
    before[INTR] = RegisterWord::UNKNOWN;
    let words = stored(before, CFG, 1, u32::MAX).expect("the store lands");
    let mut expected = before;
    expected[CFG] = RegisterWord::known(1);
    let expected = owned_by(expected, 0);
    assert_eq!(words, expected);
}

#[test]
fn a_configflag_store_with_a_bit_outside_the_configure_flag_is_refused() {
    // (what the case is, the stored value, the store's own bits)
    let cases: [(&str, u32, u32); 2] = [
        ("reserved bit", 0x3, u32::MAX),
        ("passed-back bit", 1, !0x2),
    ];
    assert_eq!(cases.len(), 2);
    for (what, value, own) in cases {
        assert_eq!(
            stored(enabled(KERNEL_INTERRUPTS), CFG, value, own),
            None,
            "{what}"
        );
    }
}

#[test]
fn after_a_set_of_the_configure_flag_an_enable_of_port_change_detect_lands() {
    let words = stored(enabled(NO_PORT_CHANGE), CFG, 1, u32::MAX).expect("the store lands");
    let words = stored(words, INTR, KERNEL_INTERRUPTS, u32::MAX).expect("the enable lands");
    assert_eq!(words[INTR], RegisterWord::known(KERNEL_INTERRUPTS));
}

/// The real address of CONFIGFLAG, USBCMD, USBSTS and USBINTR of the
/// first 4.93 controller.
fn registers() -> [u64; 4] {
    let c = EHCI_CONTROLLERS
        .iter()
        .find(|c| c.firmware == "4.93")
        .expect("a 4.93 controller");
    let base = MMIO_REAL_BASE + c.region + c.operational;
    [
        base + CONFIGFLAG,
        base + USBCMD,
        base + USBSTS,
        base + USBINTR,
    ]
}

/// Commits a store of `value` to the register at `real` through the
/// staging drain, as the commit pipeline does.
fn commit(mem: &mut GuestMemory, real: u64, value: u32) -> Result<(), MemError> {
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range, &value.to_be_bytes()));
    let drained = staging.drain_into(mem).map(|_| ());
    staging.clear();
    drained
}

/// A 4.93 memory with the device MMIO declared and the controller halted
/// and reset by stores, as the kernel's reset leaves it.
fn reset_memory() -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    let [_, cmd, _, _] = registers();
    commit(&mut mem, cmd, 0).unwrap();
    commit(&mut mem, cmd, 2).unwrap();
    mem
}

#[test]
fn configflag_has_no_known_bit_before_the_reset() {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    let [cfg, _, _, _] = registers();
    assert_eq!(mem.register_word(cfg), Some(RegisterWord::UNKNOWN));
    assert!(!mem.register_store_accepted(cfg, 1, CFG_STORE));
}

#[test]
fn the_reset_makes_configflag_a_known_0_that_the_kernels_load_reads() {
    let mem = reset_memory();
    let [cfg, _, _, _] = registers();
    assert_eq!(mem.register_word(cfg), Some(RegisterWord::known(0)));
    let (at, bytes) = mem.register_read(cfg, CFG_LOAD).expect("the load answers");
    assert_eq!((at, bytes), (cfg, &[0u8; 4][..]));
}

#[test]
fn the_kernels_store_after_the_reset_sets_the_configure_flag_and_keeps_usbsts() {
    let mut mem = reset_memory();
    let [cfg, _, sts, intr] = registers();
    assert_eq!(mem.register_word(intr), Some(RegisterWord::known(0)));
    assert!(mem.register_store_accepted(cfg, 1, CFG_STORE));
    commit(&mut mem, cfg, 1).unwrap();
    assert_eq!(mem.register_word(cfg), Some(RegisterWord::known(1)));
    assert_eq!(
        mem.register_word(sts),
        Some(RegisterWord::known(USBSTS_RESET_VALUE))
    );
}

#[test]
fn a_configflag_store_with_a_reserved_bit_is_refused_by_its_address() {
    let mut mem = reset_memory();
    let [cfg, _, _, _] = registers();
    assert_eq!(
        commit(&mut mem, cfg, 3),
        Err(MemError::RegisterStoreRefused { real: cfg })
    );
    assert_eq!(mem.register_word(cfg), Some(RegisterWord::known(0)));
}
