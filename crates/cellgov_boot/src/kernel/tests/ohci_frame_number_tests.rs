//! HcFmNumber of each OpenHCI companion controller in a 4.93 kernel run.
//!
//! The tests cover its value after a software reset, its count while the
//! controller runs, and the accesses that the model refuses.

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, MemError, RegisterTick, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    FM_NUMBER_FN, HC_COMMAND_STATUS, HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_FM_INTERVAL,
    HC_FM_NUMBER, HC_HCCA, HC_INTERRUPT_DISABLE, HC_INTERRUPT_STATUS, HC_INTERRUPT_UE,
    OHCI_FRAME_NUMBER_READERS, OHCI_FRAME_STORES, OHCI_POINTER_STORES, OHCI_START_STORES,
    OHCI_STATUS_STORES,
};

use super::ehci_setup_tests::store;
use super::ohci_declare_tests::{bases, declared, step, DISABLE_STORE, RESET_STORE, STATE_STORE};
use super::ohci_start_memory_tests::{prepare, prepare_at, start, HCCA_BUS};

/// The guest ticks of 1 ms at 3.192 GHz, the length of a frame of 12,000
/// bit times.
const FRAME: u64 = 3_192_000;

/// The tick of the start in these tests. It is off the frame boundaries of a
/// count from tick 0.
const STARTED: u64 = 0x1_0000_0000 + 1234;

/// The word that the kernel's frame-number load gets at `tick`.
fn load_at(mem: &mut GuestMemory, base: u64, tick: u64) -> Option<u32> {
    mem.set_register_tick(RegisterTick(tick));
    let reader = OHCI_FRAME_NUMBER_READERS[1].reader;
    let (_, bytes) = mem.register_read(base + HC_FM_NUMBER, reader)?;
    Some(u32::from_be_bytes(bytes.try_into().unwrap()))
}

fn start_at(mem: &mut GuestMemory, base: u64, tick: u64) {
    mem.set_register_tick(RegisterTick(tick));
    start(mem, base);
}

/// Makes the controller take the store of 0 to HcControl, USBRESET, at
/// `tick`.
fn usbreset_at(mem: &mut GuestMemory, base: u64, tick: u64) {
    mem.set_register_tick(RegisterTick(tick));
    assert!(step(mem, base + HC_CONTROL, 0, STATE_STORE));
}

fn software_reset_at(mem: &mut GuestMemory, base: u64, tick: u64) {
    mem.set_register_tick(RegisterTick(tick));
    let command = base + HC_COMMAND_STATUS;
    assert!(step(mem, command, HC_COMMAND_STATUS_HCR, RESET_STORE));
}

/// The first controller, which started at [`STARTED`] with each interrupt
/// source disabled.
fn running() -> (GuestMemory, u64) {
    let mut mem = declared();
    let base = prepare(&mut mem, 0);
    let disable = base + HC_INTERRUPT_DISABLE;
    assert!(step(&mut mem, disable, u32::MAX, DISABLE_STORE));
    start_at(&mut mem, base, STARTED);
    (mem, base)
}

#[test]
fn the_number_is_one_in_the_first_frame_and_counts_each_frame_after_it() {
    // [OHCI p:88 s:6.2.1] The move to USBOPERATIONAL increments FrameNumber.
    // [OHCI p:90 s:6.3.1] Each frame boundary increments it again.
    // [OHCI p:122 s:7.3.3] It rolls over to 0h after ffffh.
    // (ticks since the start, the number)
    let cases = [
        (0, 1),
        (FRAME - 1, 1),
        (FRAME, 2),
        (9 * FRAME + 5, 10),
        (0xFFFE * FRAME, 0xFFFF),
        (0xFFFF * FRAME, 0),
        (0x1_0000 * FRAME, 1),
    ];
    for index in 0..2 {
        let mut mem = declared();
        let base = prepare(&mut mem, index);
        assert_eq!(load_at(&mut mem, base, 7 * FRAME), Some(0), "{index}");
        start_at(&mut mem, base, STARTED);
        for (passed, number) in cases {
            assert_eq!(
                load_at(&mut mem, base, STARTED + passed),
                Some(number),
                "controller {index}, {passed} ticks"
            );
        }
        // A thread whose clock is behind the start.
        assert_eq!(load_at(&mut mem, base, STARTED - FRAME), Some(1), "{index}");
    }
}

#[test]
fn each_controller_counts_from_its_own_start() {
    let mut mem = declared();
    let first = prepare_at(&mut mem, 0, 0, 0x800);
    let second = prepare_at(&mut mem, 1, 0x800, 0x800);
    start_at(&mut mem, first, STARTED);
    start_at(&mut mem, second, STARTED + 5 * FRAME + 100);
    let tick = STARTED + 7 * FRAME;
    assert_eq!(load_at(&mut mem, first, tick), Some(8));
    assert_eq!(load_at(&mut mem, second, tick), Some(2));
}

#[test]
fn each_reader_of_the_table_gets_the_running_word() {
    let (mut mem, base) = running();
    mem.set_register_tick(RegisterTick(STARTED + 100 * FRAME));
    let real = base + HC_FM_NUMBER;
    // [OFW-4.93 lv2_kernel a:0x800000000024A3C4] The load for micro-frames.
    // [OFW-4.93 lv2_kernel a:0x800000000024A428] The load for frames.
    let readers: Vec<u64> = OHCI_FRAME_NUMBER_READERS.iter().map(|r| r.reader).collect();
    assert_eq!(readers, [0x8000_0000_0024_A3C4, 0x8000_0000_0024_A428]);
    for row in OHCI_FRAME_NUMBER_READERS {
        let (_, bytes) = mem.register_read(real, row.reader).expect("a word");
        assert_eq!(bytes, 101u32.to_be_bytes(), "{row:?}");
    }
    // [OFW-4.93 lv2_kernel a:0x800000000024F1B8] The endpoint-reclaim function compares the whole word.
    assert_eq!(mem.register_read(real, 0x8000_0000_0024_F1B8), None);
}

#[test]
fn a_frame_lasts_one_bit_time_more_than_the_stored_frame_interval() {
    // [OHCI p:90 s:6.3.1] FrameInterval is the frame length minus 1, in 12-MHz bit times.
    // (HcFmInterval, the ticks of a frame): 266 ticks for each bit time.
    let cases = [
        (0x2EDF, FRAME),
        // Each bit of FSMPS and FIT is set, and neither is part of the length.
        (0xFFFF_2EDF, FRAME),
        (0x2EE0, FRAME + 266),
        (0x2EDE, FRAME - 266),
        (0, 266),
    ];
    for (interval, frame) in cases {
        let mut mem = declared();
        let base = prepare(&mut mem, 0);
        let writer = OHCI_FRAME_STORES[0].store;
        assert!(step(&mut mem, base + HC_FM_INTERVAL, interval, writer));
        start_at(&mut mem, base, STARTED);
        for (passed, number) in [(100 * frame - 1, 100), (100 * frame, 101)] {
            assert_eq!(
                load_at(&mut mem, base, STARTED + passed),
                Some(number),
                "interval {interval:#x}, {passed} ticks"
            );
        }
    }
}

#[test]
fn a_store_of_usbreset_keeps_the_number_and_the_next_start_counts_on_from_it() {
    let (mut mem, base) = running();
    let stopped = STARTED + 5 * FRAME + 7;
    usbreset_at(&mut mem, base, stopped);
    // [OHCI p:89 s:6.2.2] FrameNumber does not increment in USBRESET.
    assert_eq!(load_at(&mut mem, base, stopped + 50 * FRAME), Some(6));
    let again = stopped + 60 * FRAME;
    start_at(&mut mem, base, again);
    assert_eq!(load_at(&mut mem, base, again + FRAME - 1), Some(7));
    assert_eq!(load_at(&mut mem, base, again + FRAME), Some(8));
    // The start itself can wrap the number.
    let last = again + 0xFFF8 * FRAME;
    assert_eq!(load_at(&mut mem, base, last), Some(0xFFFF));
    usbreset_at(&mut mem, base, last);
    start_at(&mut mem, base, last);
    assert_eq!(load_at(&mut mem, base, last), Some(0));
    // The stored word wraps too, and holds no bit outside its known field.
    let wrapped = RegisterWord {
        value: 0,
        known: FM_NUMBER_FN,
    };
    assert_eq!(mem.register_word(base + HC_FM_NUMBER), Some(wrapped));
}

#[test]
fn a_software_reset_makes_the_number_zero_and_stops_the_count() {
    let (mut mem, base) = running();
    let reset = STARTED + 5 * FRAME;
    assert_eq!(load_at(&mut mem, base, reset), Some(6));
    software_reset_at(&mut mem, base, reset);
    // [OHCI p:89 s:6.2.3] FrameNumber does not increment in USBSUSPEND.
    assert_eq!(load_at(&mut mem, base, reset + 9 * FRAME), Some(0));
}

#[test]
fn a_load_gets_no_number_while_the_controller_may_have_stopped() {
    let (mut mem, base) = running();
    let tick = STARTED + 3 * FRAME;
    assert_eq!(load_at(&mut mem, base, tick), Some(4));
    // A write to the interrupt table, which the walk of the start read.
    let entry = ByteRange::new(GuestAddr::new(0), 4).unwrap();
    mem.apply_commit(entry, &[0; 4]).unwrap();
    assert_eq!(load_at(&mut mem, base, tick), None);
    // Neither a move to USBRESET nor a new start gives a number.
    usbreset_at(&mut mem, base, tick);
    assert_eq!(load_at(&mut mem, base, tick), None);
    // The stop leaves the unknown word with no value.
    assert_eq!(
        mem.register_word(base + HC_FM_NUMBER),
        Some(RegisterWord::UNKNOWN)
    );
    start_at(&mut mem, base, tick);
    assert_eq!(load_at(&mut mem, base, tick), None);
    // A software reset gives a number again. It keeps UnrecoverableError
    // unknown, so the next start loses the number again.
    software_reset_at(&mut mem, base, tick);
    assert_eq!(load_at(&mut mem, base, tick), Some(0));
    usbreset_at(&mut mem, base, tick);
    let hcca_store = OHCI_POINTER_STORES[0].store;
    assert!(step(&mut mem, base + HC_HCCA, HCCA_BUS, hcca_store));
    start_at(&mut mem, base, tick);
    assert_eq!(load_at(&mut mem, base, tick), None);

    // With UnrecoverableError cleared, the lost number alone keeps a start
    // from a new count.
    let (mut mem, base) = running();
    mem.apply_commit(entry, &[0; 4]).unwrap();
    usbreset_at(&mut mem, base, tick);
    let status = base + HC_INTERRUPT_STATUS;
    let writer = OHCI_STATUS_STORES[0].store;
    assert!(step(&mut mem, status, HC_INTERRUPT_UE, writer));
    let ue = mem.register_word(status).unwrap();
    assert_eq!(ue.known & HC_INTERRUPT_UE, HC_INTERRUPT_UE);
    start_at(&mut mem, base, tick);
    assert_eq!(
        mem.register_word(base + HC_FM_NUMBER),
        Some(RegisterWord::UNKNOWN)
    );
}

#[test]
fn the_time_of_a_store_to_hccontrol_or_hccommandstatus_does_not_decide_its_acceptance() {
    let mut prepared = declared();
    let base = prepare(&mut prepared, 0);
    let (running, _) = running();
    let (control, command) = (base + HC_CONTROL, base + HC_COMMAND_STATUS);
    let start = OHCI_START_STORES[0].store;
    let operational = |mem: &GuestMemory| mem.register_word(control).unwrap().value | 0xBF;
    let reset = HC_COMMAND_STATUS_HCR;
    // (the state, the register, the value, the store, whether the model accepts it)
    let cases = [
        (&prepared, control, operational(&prepared), start, true),
        (&prepared, command, reset, RESET_STORE, true),
        (&running, control, operational(&running), start, false),
        (&running, control, 0, STATE_STORE, true),
        (&running, command, reset, RESET_STORE, true),
    ];
    for (before, real, value, writer, accepted) in cases {
        for tick in [0, STARTED, STARTED + 5 * FRAME, u64::MAX] {
            let mut mem = before.clone();
            mem.set_register_tick(RegisterTick(tick));
            assert_eq!(
                step(&mut mem, real, value, writer),
                accepted,
                "{value:#x} to {real:#x} at tick {tick}"
            );
        }
    }
}

#[test]
fn a_store_to_the_frame_number_is_refused_in_each_state() {
    // [OHCI p:122 s:7.3.3] HCD can only read FN.
    let real = bases()[0] + HC_FM_NUMBER;
    let mut prepared = declared();
    prepare(&mut prepared, 0);
    for mut mem in [declared(), prepared, running().0] {
        assert_eq!(
            store(&mut mem, real, 0x11),
            Err(MemError::RegisterStoreRefused { real })
        );
    }
}

#[test]
fn a_load_before_the_software_reset_gets_no_number() {
    let mut mem = declared();
    let bases = bases();
    assert_eq!(bases.len(), 2);
    for base in bases {
        assert_eq!(load_at(&mut mem, base, STARTED), None, "{base:#x}");
    }
}
