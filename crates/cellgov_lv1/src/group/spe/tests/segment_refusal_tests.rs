//! The steps of a program segment request that the model does not cover, and
//! the texts that carry no byte of a segment.

use super::fixture::*;
use super::*;
use crate::answer::unmodelled;
use crate::group::interrupt::bitmap::IrqStateBitmapKey;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::{EnabledSpe, RunTimeout};
use cellgov_mem::{DmaView, OwnedBytes, RegisterStore, RegisterWord};
use cellgov_ps3_abi::lv1::call::{AUTHENTICATE_PROGRAM_SEGMENT, LOGICAL_SPU_GET_MFC_CONTROL};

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
    // The partition reads the mailbox word and does not clear the interrupt.
    let mut uncleared = World::started(Inverts::default());
    uncleared.step().expect("the start");
    uncleared.call(LOGICAL_SPU_GET_MFC_CONTROL, [SPE, 0x4000, 0]);
    uncleared.queue(0, &[1; PLAIN_LEN], true);
    let with_command_size = |size: u32| {
        let mut world = opened();
        world.queue(0, &[1; PLAIN_LEN], true);
        world.store(COMMANDS + 4, &size.to_be_bytes());
        world
    };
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
    // The header may give as many plain bytes as the console's main memory
    // holds, so the request starts.
    let mut most_plain = with_header_field(PLAIN_LEN_AT, 0x1000_0000);
    most_plain.step().expect("the start");
    most_plain.take_mailbox();
    most_plain.queue(0, &[1; PLAIN_LEN], true);
    const SIZE: &str =
        "a program segment request whose SELF header gives a size below 24 bytes or above 0x2000 bytes";
    const NO_NUMBER: &str = "a program segment request whose SELF header gives no number of plain bytes for the segment, or more than the console's main memory";
    const OTHER_NUMBER: &str =
        "a program segment whose service gives another number of plain bytes than the program header";
    const NO_MEMORY: &str = "a program segment whose plain bytes the host has no memory for";
    const NO_BITMAP: &str =
        "an event on a plug of a thread that registered no interrupt state bitmap";
    const FORM: &str = "the program segment request of an NPDRM program";
    const BUSY: &str = "a second event of a program segment request before the partition reads the mailbox word of the first one and clears its interrupt";
    let refused_at_start = |reason| {
        World::started(Inverts {
            refuses_start: Some(reason),
            ..Inverts::default()
        })
    };
    let refused_at_end = |reason| {
        let mut world = World::started(Inverts {
            refuses_data: Some(reason),
            ..Inverts::default()
        });
        world.step().expect("the start");
        world.take_mailbox();
        world.queue(0, &[1; PLAIN_LEN], true);
        world
    };
    let form = SegmentRefusal::Unsupported { what: FORM };
    // The missing key ends the program, and the notifier's port leads to a
    // thread with no bitmap.
    let mut no_bitmap = refused_at_start(SegmentRefusal::NoKey);
    let port = EventReceivePort {
        id: PORT,
        connection: Some(IrqStateBitmapKey {
            ppe_id: 1,
            thread: 0,
        }),
        plug: 10,
    };
    no_bitmap
        .hv
        .apply_change_unchecked(InterruptChange::PlugConnect(port).into());
    let rows = [
        (refused_at_start(SegmentRefusal::NoHostMemory), NO_MEMORY),
        (refused_at_end(SegmentRefusal::NoHostMemory), NO_MEMORY),
        (refused_at_start(form), FORM),
        (refused_at_end(form), FORM),
        (no_bitmap, NO_BITMAP),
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
        (with_limit(1), OVER_LIMIT.what.thing),
        (with_header_size(0x2001), SIZE),
        (with_header_size(0x17), SIZE),
        // A header of 24 bytes holds its size and no program header offset.
        (with_header_field(16, 24), NO_NUMBER),
        (with_header_field(0x38, 0x1000), NO_NUMBER),
        (with_header_field(0x38, u64::MAX), NO_NUMBER),
        (with_header_field(PLAIN_LEN_AT, 0x1000_0001), NO_NUMBER),
        (with_data(0), OTHER_NUMBER),
        (with_data(PLAIN_LEN - 1), OTHER_NUMBER),
        (with_data(PLAIN_LEN + 1), OTHER_NUMBER),
        (most_plain, OTHER_NUMBER),
        // As many encrypted bytes as main memory holds are not too many. The
        // read then passes the end of the constructed memory.
        (
            with_command_size(0x1000_0000),
            "an SPE read of a byte that no storage holds or that a device owns, in a program segment request",
        ),
        (
            with_command_size(0x1000_0001),
            "a program segment request with more encrypted bytes than the console's main memory",
        ),
        (
            owned,
            "a program segment request with a memory write that a device register file cannot settle",
        ),
        (full, BUSY),
        (uncleared, BUSY),
    ];
    for (mut world, what) in rows {
        assert_refused(&mut world, what);
        // The hypervisor names the request when another host can give it
        // another result: more memory, or the key that this host lacks.
        let reason = match what {
            NO_MEMORY => Some(SegmentRefusal::NoHostMemory),
            NO_BITMAP => Some(SegmentRefusal::NoKey),
            _ => None,
        };
        let refused = reason.map(|reason| RefusedSegment {
            spe: SPE,
            segment: 3,
            reason,
        });
        let kept = world.hv.refused_segments();
        assert_eq!(kept, refused.as_slice(), "{what}");
        let kept = kept.to_vec();
        world.step().expect_err(what);
        assert_eq!(world.hv.refused_segments(), kept, "{what}");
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
        what: unmodelled(
            "a program segment request that passes the run time limit of its SPE, where lv1 ends it",
        ),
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
        what: unmodelled(what),
    };
    assert_eq!(world.step(), Err(refusal), "{what}");
    assert_eq!(world.hv.groups(), &before, "{what}");
    assert_eq!(world.hv.refusal(), Some(refusal), "{what}");
}

#[test]
fn a_destination_is_refused_only_where_it_reaches_a_threads_bitmap() {
    let last_block_to = |destination: u64| {
        let mut world = World::new(Some(Inverts::default()));
        world.store(BLOCK + 32, &(EA | destination).to_be_bytes());
        world.call(AUTHENTICATE_PROGRAM_SEGMENT, [SPE, EA | BLOCK, 0]);
        world.step().expect("the start");
        world.take_mailbox();
        world.queue(0, &[1; PLAIN_LEN], true);
        world
    };
    // A bitmap is 64 bytes [OFW-4.93 lv1 a:0x2EA6A8-0x2EA6BC].
    assert_refused(
        &mut last_block_to(BITMAP + 56),
        "a program segment request that writes an interrupt state bitmap of a thread",
    );
    let mut past = last_block_to(BITMAP + 64);
    past.step().expect("a destination past the bitmap");
    assert_eq!(past.load(BITMAP + 64, PLAIN_LEN as u64), [0xFE; PLAIN_LEN]);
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
        capability: Some([0xA5; 32]),
    };
    assert_eq!(
        format!("{start:?}"),
        "SegmentStart { has_capability: true }"
    );
    let world = World::new(Some(Inverts {
        capability: Some([0xA5; 32]),
        ..Inverts::default()
    }));
    let text = format!("{:?}", world.hv);
    assert!(text.contains("SegmentConfig { has_service: true, has_translate: true }"));
    assert!(!text.contains("165"));
}
