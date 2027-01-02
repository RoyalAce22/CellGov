//! FRINDEX of a 4.93 kernel run: its value after a reset, its count while
//! the controller runs, and the accesses that the model refuses.

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, MemError, RegisterTick};
use cellgov_ps3_abi::hw::ehci::{
    EHCI_FRAME_INDEX_READERS, FRINDEX, LINK_TERMINATE, PERIODICLISTBASE, USBCMD,
};

use super::ehci_setup_tests::store;
use super::ehci_start_tests::{before_start, registers, KERNEL_START, WINDOW};

/// The guest ticks of 125 microseconds at 3.192 GHz.
const MICRO_FRAME: u64 = 399_000;

/// The tick of the start in these tests, inside a micro-frame of a count
/// that would begin at tick 0.
const STARTED: u64 = 0x1_0000_0000 + 1234;

/// The store that starts the controller with no schedule. Its park bits are
/// 1, because the model takes an unknown 0 as a bit that a load gave.
const RUN: u32 = 0x0008_0B01;

/// The store that halts the controller.
const HALT: u32 = 0x0008_0000;

fn frindex() -> u64 {
    registers()[0] - USBCMD + FRINDEX
}

/// The word that the kernel's load for its caller gets at `tick`.
fn load_at(mem: &mut GuestMemory, tick: u64) -> Option<u32> {
    mem.set_register_tick(RegisterTick(tick));
    let (_, bytes) = mem.register_read(frindex(), EHCI_FRAME_INDEX_READERS[0].reader)?;
    Some(u32::from_be_bytes(bytes.try_into().unwrap()))
}

fn command_at(mem: &mut GuestMemory, tick: u64, value: u32) {
    mem.set_register_tick(RegisterTick(tick));
    store(mem, registers()[0], value).unwrap();
}

/// A controller that runs with no schedule since [`STARTED`].
fn running() -> GuestMemory {
    let mut mem = before_start(true);
    command_at(&mut mem, STARTED, RUN);
    mem
}

#[test]
fn the_running_controller_counts_one_for_each_whole_micro_frame_since_the_start() {
    let mut mem = running();
    // (ticks since the start, the index)
    let cases = [
        (0, 0),
        (MICRO_FRAME - 1, 0),
        (MICRO_FRAME, 1),
        (9 * MICRO_FRAME + 5, 9),
        (0x3FFF * MICRO_FRAME, 0x3FFF),
        (0x4000 * MICRO_FRAME, 0),
        (0x4003 * MICRO_FRAME, 3),
    ];
    for (passed, index) in cases {
        assert_eq!(
            load_at(&mut mem, STARTED + passed),
            Some(index),
            "{passed} ticks"
        );
    }
    // A thread whose clock is behind the start.
    assert_eq!(load_at(&mut mem, STARTED - MICRO_FRAME), Some(0));
}

#[test]
fn each_reader_of_the_table_gets_the_running_word() {
    let mut mem = running();
    mem.set_register_tick(RegisterTick(STARTED + 100 * MICRO_FRAME));
    // [OFW-4.93 lv2_kernel a:0x8000000000241FCC] The load for the caller.
    // [OFW-4.93 lv2_kernel a:0x8000000000246F54] The first load for the list.
    // [OFW-4.93 lv2_kernel a:0x8000000000247500] The second load for the list.
    // [OFW-4.93 lv2_kernel a:0x8000000000247A3C] The third load for the list.
    let readers: Vec<u64> = EHCI_FRAME_INDEX_READERS.iter().map(|r| r.reader).collect();
    assert_eq!(
        readers,
        [
            0x8000_0000_0024_1FCC,
            0x8000_0000_0024_6F54,
            0x8000_0000_0024_7500,
            0x8000_0000_0024_7A3C,
        ]
    );
    for row in EHCI_FRAME_INDEX_READERS {
        let (_, bytes) = mem.register_read(frindex(), row.reader).expect("a word");
        assert_eq!(bytes, 100u32.to_be_bytes(), "{row:?}");
    }
    assert_eq!(mem.register_read(frindex(), 0x8000_0000_0024_1FD0), None);
}

#[test]
fn a_halted_controller_keeps_its_index_and_a_new_start_counts_on_from_it() {
    let mut mem = before_start(true);
    assert_eq!(load_at(&mut mem, 50 * MICRO_FRAME), Some(0));
    command_at(&mut mem, STARTED, RUN);
    let halted = STARTED + 5 * MICRO_FRAME + 7;
    command_at(&mut mem, halted, HALT);
    assert_eq!(load_at(&mut mem, halted + 50 * MICRO_FRAME), Some(5));
    let again = halted + 60 * MICRO_FRAME;
    command_at(&mut mem, again, RUN);
    assert_eq!(load_at(&mut mem, again + MICRO_FRAME - 1), Some(5));
    assert_eq!(load_at(&mut mem, again + 2 * MICRO_FRAME), Some(7));
    // The count from 5 wraps in the 14 bits of the index.
    assert_eq!(load_at(&mut mem, again + 0x3FFF * MICRO_FRAME), Some(4));
    // The state holds the tick of a start only while the controller counts.
    let state = |started: u64, halts: bool| {
        let mut mem = before_start(true);
        command_at(&mut mem, started, RUN);
        if halts {
            command_at(&mut mem, started + 5 * MICRO_FRAME, HALT);
        }
        mem.content_hash()
    };
    assert_ne!(state(STARTED, false), state(STARTED + 1, false));
    assert_eq!(state(STARTED, true), state(STARTED + 1, true));
}

#[test]
fn the_periodic_enable_keeps_the_count_of_the_start() {
    let mut mem = before_start(true);
    // A frame list of 1024 entries that each end the periodic list.
    let page = ByteRange::new(GuestAddr::new(WINDOW.real), WINDOW.length).unwrap();
    let list = LINK_TERMINATE.to_be_bytes().repeat(1024);
    mem.apply_commit(page, &list).unwrap();
    let base = registers()[0] - USBCMD + PERIODICLISTBASE;
    store(&mut mem, base, WINDOW.bus_address as u32).unwrap();
    command_at(&mut mem, STARTED, RUN);
    // The write-back of the loaded word, in which the park bits are 0.
    let enabled = STARTED + 3 * MICRO_FRAME + 7;
    command_at(&mut mem, enabled, 0x0008_0011);
    assert_eq!(load_at(&mut mem, enabled), Some(3));
    assert_eq!(load_at(&mut mem, STARTED + 4 * MICRO_FRAME), Some(4));
}

#[test]
fn a_reset_makes_the_index_zero() {
    let mut mem = running();
    let halted = STARTED + 5 * MICRO_FRAME;
    command_at(&mut mem, halted, HALT);
    assert_eq!(load_at(&mut mem, halted), Some(5));
    command_at(&mut mem, halted, HALT | 2);
    assert_eq!(load_at(&mut mem, halted + MICRO_FRAME), Some(0));
}

#[test]
fn a_load_gets_no_index_while_the_controller_may_have_stopped() {
    let mut mem = before_start(true);
    command_at(&mut mem, STARTED, KERNEL_START);
    let tick = STARTED + 3 * MICRO_FRAME;
    assert_eq!(load_at(&mut mem, tick), Some(3));
    // A write to the overlay token of the first queue head.
    let range = ByteRange::new(GuestAddr::new(0x18), 4).unwrap();
    mem.apply_commit(range, &0x40u32.to_be_bytes()).unwrap();
    for row in EHCI_FRAME_INDEX_READERS {
        assert_eq!(mem.register_read(frindex(), row.reader), None, "{row:?}");
    }
    // The stop at an unknown time keeps no tick of the start.
    let stopped = |started: u64| {
        let mut mem = before_start(true);
        command_at(&mut mem, started, KERNEL_START);
        mem.apply_commit(range, &0x40u32.to_be_bytes()).unwrap();
        mem.content_hash()
    };
    assert_eq!(stopped(STARTED), stopped(STARTED + 1));
    // A halt gives no index. The reset does.
    let halt = KERNEL_START & !0x0B01;
    command_at(&mut mem, tick, halt);
    assert_eq!(load_at(&mut mem, tick), None);
    command_at(&mut mem, tick, halt | 2);
    assert_eq!(load_at(&mut mem, tick), Some(0));
}

#[test]
fn the_time_of_a_command_does_not_decide_its_acceptance() {
    // (the state, the command, whether the model accepts it)
    let cases = [
        (before_start(true), RUN, true),
        (before_start(true), HALT, true),
        (before_start(true), HALT | 2, true),
        (running(), HALT, true),
        (running(), HALT | 2, false),
        // The periodic enable with no frame list base.
        (running(), 0x0008_0011, false),
    ];
    for (before, command, accepted) in cases {
        for tick in [0, STARTED, STARTED + 5 * MICRO_FRAME, u64::MAX] {
            let mut mem = before.clone();
            mem.set_register_tick(RegisterTick(tick));
            let stored = store(&mut mem, registers()[0], command);
            let real = registers()[0];
            let expected = if accepted {
                Ok(())
            } else {
                Err(MemError::RegisterStoreRefused { real })
            };
            assert_eq!(stored, expected, "{command:#x} at tick {tick}");
        }
    }
}

#[test]
fn a_store_to_the_frame_index_is_refused_in_each_state() {
    let real = frindex();
    for mut mem in [before_start(true), running()] {
        assert_eq!(
            store(&mut mem, real, 0x11),
            Err(MemError::RegisterStoreRefused { real })
        );
    }
}
