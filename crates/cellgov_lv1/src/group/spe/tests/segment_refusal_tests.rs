//! The steps of a program segment request that the model does not cover, and
//! the texts that carry no byte of a segment.

use super::fixture::*;
use super::*;
use crate::group::spe::{EnabledSpe, RunTimeout};
use cellgov_mem::{DmaView, OwnedBytes, RegisterStore, RegisterWord};
use cellgov_ps3_abi::lv1::call::AUTHENTICATE_PROGRAM_SEGMENT;

const PC: u64 = 0x8000_0000_0004_EED8;

#[test]
fn a_step_that_the_model_does_not_cover_is_refused_and_lands_nothing() {
    let opened = || {
        let mut world = World::started(Inverts::default());
        world.step().expect("the start");
        world.take_mailbox();
        world
    };
    let with_parameter = |offset, value: u64| {
        let mut world = World::started(Inverts::default());
        world.store(BLOCK + offset, &value.to_be_bytes());
        world
    };
    let with_header_size = |size: u64| {
        let mut world = World::started(Inverts::default());
        world.store(HEADER + 16, &size.to_be_bytes());
        world
    };
    let mut no_service = World::new(None);
    no_service.call(AUTHENTICATE_PROGRAM_SEGMENT, [SPE, EA | BLOCK, 0]);
    let mut full = opened();
    full.queue(0, &[1; 0x10], false);
    full.step().expect("the first block");
    full.queue(1, &[1; 0x10], true);
    let mut long = opened();
    long.queue(0, &[1; PLAIN_LEN], true);
    long.store(COMMANDS + 4, &0x1000_0001u32.to_be_bytes());
    let mut owned = opened();
    owned.queue(0, &[1; PLAIN_LEN], true);
    give_to_device(&mut owned.memory, FIRST_PAGE + 0xFF0);
    // The area of the physical SPU 0; see `cellgov_ps3_abi::lv1::spe::area`.
    let mut spu_area = with_parameter(8, EA | 0x200_0030_0000);
    let enabled = EnabledSpe { spe: 12, spu: 0 };
    spu_area
        .hv
        .apply_change_unchecked(SpeChange::Enabled(enabled).into());
    // The service inverts each byte, so it gives as many bytes as the blocks.
    let with_data = |len: usize| {
        let mut world = opened();
        world.queue(0, &vec![1; len], true);
        world
    };
    // The service of these rows looks at no header.
    let with_header_field = |offset: usize, value: u64| {
        let mut world = World::started(Inverts {
            any_header: true,
            ..Inverts::default()
        });
        world.store(HEADER + offset as u64, &value.to_be_bytes());
        world
    };
    const SIZE: &str =
        "a program segment request whose SELF header gives a size below 24 bytes or above 0x2000 bytes";
    const NO_NUMBER: &str = "a program segment request whose SELF header gives no number of plain bytes for the segment, or more than the console's main memory";
    const OTHER_NUMBER: &str =
        "a program segment whose service gives another number of plain bytes than the program header";
    let rows = [
        (
            no_service,
            "the program segment request of a type 1 SPE in a run that has no segment service",
        ),
        (with_parameter(8, 0), "a constructed miss"),
        (
            with_parameter(8, u64::MAX),
            "a program segment request with a field past the end of the address space",
        ),
        (
            spu_area,
            "an SPE access to the area of a physical SPU that another SPE holds, in a program segment request",
        ),
        (with_limit(1), OVER_LIMIT.what),
        (with_header_size(0x2001), SIZE),
        (with_header_size(0x17), SIZE),
        (with_header_field(0x38, 0x1000), NO_NUMBER),
        (with_header_field(0x38, u64::MAX), NO_NUMBER),
        (with_header_field(PLAIN_LEN_AT, 0x1000_0001), NO_NUMBER),
        (with_data(0), OTHER_NUMBER),
        (with_data(PLAIN_LEN - 1), OTHER_NUMBER),
        (with_data(PLAIN_LEN + 1), OTHER_NUMBER),
        (
            long,
            "a program segment request with more encrypted bytes than the console's main memory",
        ),
        (
            owned,
            "a program segment request with a memory write that a device register file cannot settle",
        ),
        (
            full,
            "a second event of a program segment request before the partition reads the mailbox word of the first one and clears its interrupt",
        ),
    ];
    for (mut world, what) in rows {
        assert_refused(&mut world, what);
    }
}

/// A kernel whose request started on an SPE with the run time limit `limit`,
/// a time base count.
fn with_limit(limit: u64) -> World {
    let mut world = World::new(Some(Inverts::default()));
    let timeout = RunTimeout { spe: SPE, limit };
    world
        .hv
        .apply_change_unchecked(SpeChange::RunTimeoutSet(timeout).into());
    let answer = world.call(AUTHENTICATE_PROGRAM_SEGMENT, [SPE, EA | BLOCK, 0]);
    assert_eq!(answer.r3, 0);
    world
}

#[test]
fn a_wait_for_a_block_is_refused_at_the_run_time_limit() {
    // The start takes 100 us, which is 7,980 counts of the 79.8 MHz time base
    // of 40 ticks each.
    let mut world = with_limit(8_000);
    let start = world.now.raw();
    world.step().expect("the start");
    let find = |world: &mut World, tick| {
        let tick = GuestTicks::new(start + tick);
        world.hv.find_segment_commands(tick, &world.memory)
    };
    assert_eq!(find(&mut world, 8_000 * 40 - 1), Ok(()));
    let refusal = HypercallRefusal::UnmodelledInput {
        number: AUTHENTICATE_PROGRAM_SEGMENT,
        unit: UnitId::new(1),
        pc: PC,
        what:
            "a program segment request that passes the run time limit of its SPE, where lv1 ends it",
    };
    assert_eq!(find(&mut world, 8_000 * 40), Err(refusal));
    assert_eq!(world.hv.refusal(), Some(refusal));
}

/// Makes a constructed device own the 8 bytes at the real address `at`.
fn give_to_device(memory: &mut GuestMemory, at: u64) {
    const FILE: u64 = 0x240_0381_0010;
    fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
        false
    }
    fn at_word(words: &[RegisterWord]) -> OwnedBytes {
        ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 8)
            .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
    }
    let word = RegisterWord::known(u32::try_from(at).expect("a word"));
    memory
        .declare_unmodelled(FILE - 0x10, 0x1000)
        .expect("a span");
    memory
        .declare_registers(&[(FILE, word)], refuse_stores)
        .expect("a register");
    memory
        .declare_register_owner(FILE, at_word)
        .expect("an owner");
}

/// Asserts that the next step of `world` is the refusal `what` of the
/// request's hypercall 99, and changes no state and no memory.
fn assert_refused(world: &mut World, what: &'static str) {
    let before = world.hv.groups().clone();
    let refusal = HypercallRefusal::UnmodelledInput {
        number: AUTHENTICATE_PROGRAM_SEGMENT,
        unit: UnitId::new(1),
        pc: PC,
        what,
    };
    assert_eq!(world.step(), Err(refusal), "{what}");
    assert_eq!(world.hv.groups(), &before, "{what}");
    assert_eq!(world.hv.refusal(), Some(refusal), "{what}");
}

#[test]
fn a_destination_over_a_threads_bitmap_is_refused() {
    let mut world = World::new(Some(Inverts::default()));
    world.store(BLOCK + 32, &(EA | (BITMAP + 56)).to_be_bytes());
    world.call(AUTHENTICATE_PROGRAM_SEGMENT, [SPE, EA | BLOCK, 0]);
    world.step().expect("the start");
    world.take_mailbox();
    world.queue(0, &[1; PLAIN_LEN], true);
    assert_refused(
        &mut world,
        "a program segment request that writes an interrupt state bitmap of a thread",
    );
}

#[test]
fn the_debug_text_of_a_request_and_its_changes_holds_no_guest_byte() {
    // 0xA5 is 165 in the text of a byte vector.
    let request = SegmentRequest::new([0xA5; 128], vec![0xA5; 9]);
    assert_eq!(
        format!("{request:?}"),
        "SegmentRequest { segment: 42405, header_bytes: 9, .. }"
    );
    let taken = SegmentChange::BlockTaken {
        spe: SPE,
        data: HeldBytes(vec![0xA5; 9]),
    };
    assert_eq!(
        format!("{taken:?}"),
        "BlockTaken { spe: 11, data: 9 bytes }"
    );
    let start = super::super::segment_service::SegmentStart {
        record: Some([0xA5; 64]),
    };
    assert_eq!(format!("{start:?}"), "SegmentStart { writes_record: true }");
    let world = World::new(Some(Inverts {
        record: Some([0xA5; 64]),
        ..Inverts::default()
    }));
    let text = format!("{:?}", world.hv);
    assert!(text.contains("SegmentConfig { has_service: true, has_translate: true }"));
    assert!(!text.contains("165"));
}
