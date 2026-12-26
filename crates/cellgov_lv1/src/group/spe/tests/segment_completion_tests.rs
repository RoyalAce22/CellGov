//! A constructed kernel requests a segment, gives its blocks, and gets the
//! constructed service's bytes, one event at a time.

use super::fixture::*;
use super::*;
use crate::group::spe::{TransitionNotifier, SHADOW_STORAGE_BASE};
use cellgov_ps3_abi::lv1::call::{AUTHENTICATE_PROGRAM_SEGMENT, GET_SPE_INTERRUPT_STATUS};
use cellgov_time::usec_to_ticks;

/// The doubleword at `offset` of the SPE's shadow page.
fn shadow(world: &World, offset: u64) -> u64 {
    let bytes = world.load(SHADOW_STORAGE_BASE + offset, 8);
    u64::from_be_bytes(bytes.try_into().expect("8 bytes"))
}

/// What the kernel reads at the end of a request: the completion code, the
/// `SPU_Status` word, the execution status and the class 2 status.
fn ended(world: &World) -> [u64; 4] {
    [
        shadow(world, 0xF10),
        shadow(world, 0x30) >> 32,
        shadow(world, 0xF00),
        shadow(world, 0x150),
    ]
}

fn command_status(world: &World, index: u64) -> Vec<u8> {
    world.load(COMMANDS + index * 64 + 20, 4)
}

#[test]
fn a_request_of_two_blocks_gives_one_event_each_and_the_bytes_at_the_last_one() {
    const STEP: u64 = usec_to_ticks(100);
    // The kernel takes the mailbox word of the class 2 interrupt with status
    // bit 63 [OFW-4.93 lv2_kernel a:0x800000000004F418-0x800000000004F4A0],
    // and the high halfword of +0x30 for the completion code 4
    // [OFW-4.93 lv2_kernel a:0x800000000004EF1C-0x800000000004F098].
    let first = vec![0x11; 0x20];
    let second = vec![0x22; 0x10];
    let mut world = World::started(Inverts::default());
    let start = world.now.raw();

    let answer = world.step().expect("the start");
    assert_eq!(world.now.raw(), start + STEP);
    assert_eq!(answer.resumed.len(), 1);
    assert!(world.pending(OUTLET) && !world.pending(PORT));
    assert_eq!(shadow(&world, 0x150), 1);
    let status = world.call(GET_SPE_INTERRUPT_STATUS, [SPE, 2, 0]);
    assert_eq!(status.outputs(), Some([1, 0, 0, 0, 0, 0, 0]));
    assert_eq!(world.take_mailbox(), 6);
    assert_eq!(shadow(&world, 0x150), 0);
    let status = world.call(GET_SPE_INTERRUPT_STATUS, [SPE, 2, 0]);
    assert_eq!(status.outputs(), Some([0; 7]));

    // The SPE waits, so time alone gives no event.
    assert_eq!(world.hv.groups().spe().segments().next_event(), None);
    world.now = GuestTicks::new(start + 5 * STEP);
    world.queue(0, &first, false);
    world.step().expect("the first block");
    assert_eq!(world.now.raw(), start + 6 * STEP);
    assert_eq!(command_status(&world, 0), 0x1002u32.to_be_bytes());
    assert_eq!(world.load(FIRST_PAGE + 0xFF0, 0x10), [0; 0x10]);
    assert!(!world.pending(PORT));
    assert_eq!(world.take_mailbox(), 6);

    world.queue(1, &second, true);
    let answer = world.step().expect("the last block");
    assert_eq!(answer.resumed.len(), 1);
    assert!(world.pending(PORT));
    assert_eq!(command_status(&world, 1), 0x1002u32.to_be_bytes());
    assert_eq!(ended(&world), [4, 0x0006_0002, 0, 0]);
    // The destination crosses a page, and the pages are not adjacent.
    let plain: Vec<u8> = first.iter().chain(&second).map(|byte| !byte).collect();
    assert_eq!(world.load(FIRST_PAGE + 0xFF0, 0x10), plain[..0x10]);
    assert_eq!(world.load(SECOND_PAGE, 0x20), plain[0x10..]);
    assert_eq!(world.load(RECORD, 64), [0; 64]);
    assert!(world.hv.refused_segments().is_empty());

    // The SPE takes the request of the next segment.
    assert!(world.hv.groups().spe().segments().loads().is_empty());
    let again = world.call(AUTHENTICATE_PROGRAM_SEGMENT, [SPE, EA | BLOCK, 0]);
    assert_eq!(again.r3, 0);
}

#[test]
fn a_step_writes_the_entry_bits_then_the_spes_bytes_then_lv1s() {
    let mut world = World::started(Inverts::default());
    world.step().expect("the start");
    world.take_mailbox();
    world.queue(0, &[0x33; PLAIN_LEN], true);
    let answer = world.step().expect("the last block");
    let written: Vec<u64> = answer
        .effects
        .iter()
        .map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } => range.start().raw(),
            other => panic!("{other:?}"),
        })
        .collect();
    let [command_r, command_c] = entry_bytes(COMMANDS);
    // [CBE-Handbook p:108 s:4.3.5.2] The SPE's table lookup updates R and C.
    // The SPE only reads the head of the queue and the block.
    let read = [QUEUE, DATA].map(|page| entry_bytes(page)[0]);
    let mut entries = vec![command_r, command_c];
    entries.extend(read);
    entries.extend(entry_bytes(FIRST_PAGE));
    entries.extend(entry_bytes(SECOND_PAGE));
    entries.sort_unstable();
    let page = SHADOW_STORAGE_BASE;
    let rest = [FIRST_PAGE + 0xFF0, SECOND_PAGE, COMMANDS + 20]
        .into_iter()
        .chain([0x30, 0xF10, 0xF00, 0x140, 0x148, 0x150].map(|offset| page + offset))
        .chain([BITMAP]);
    let expected: Vec<u64> = entries.into_iter().chain(rest).collect();
    assert_eq!(written, expected);
}

#[test]
fn a_capability_of_the_service_reaches_the_first_half_of_the_record_at_the_start() {
    let capability = std::array::from_fn(|index| index as u8 + 1);
    let mut world = World::started(Inverts {
        capability: Some(capability),
        ..Inverts::default()
    });
    world.store(RECORD, &[0xEE; 64]);
    world.step().expect("the start");
    let expected = [&capability[..], &[0xEE; 32]].concat();
    assert_eq!(world.load(RECORD, 64), expected);
}

#[test]
fn a_refusal_of_the_service_ends_the_request_with_a_value_that_the_kernel_fails() {
    // The kernel turns 14 into 0x80010017 after the call and after a block
    // [OFW-4.93 lv2_kernel a:0x8000000000058AB8-0x8000000000058B88]
    // [OFW-4.93 lv2_kernel a:0x8000000000059858-0x80000000000598B4].
    let no_key = Inverts {
        refuses_start: Some(SegmentRefusal::NoKey),
        ..Inverts::default()
    };
    let damaged = SegmentRefusal::Damaged { what: "a digest" };
    let bad_data = Inverts {
        refuses_data: Some(damaged),
        ..Inverts::default()
    };
    for (service, reason) in [(no_key, SegmentRefusal::NoKey), (bad_data, damaged)] {
        let at_start = service.refuses_start.is_some();
        let mut world = World::started(service);
        if !at_start {
            world.step().expect("the start");
            assert_eq!(world.take_mailbox(), 6);
            world.queue(0, &[0x44; PLAIN_LEN], true);
        }
        world.step().expect("the end");
        assert!(world.pending(PORT), "{reason}");
        assert_eq!(ended(&world), [4, 0x000E_0002, 0, 0], "{reason}");
        assert_eq!(world.load(FIRST_PAGE + 0xFF0, 0x10), [0; 0x10], "{reason}");
        assert_eq!(world.load(SECOND_PAGE, 0x10), [0; 0x10], "{reason}");
        if !at_start {
            assert_eq!(command_status(&world, 0), 0x1000u32.to_be_bytes());
        }
        let refused = RefusedSegment {
            spe: SPE,
            segment: 3,
            reason,
        };
        assert_eq!(world.hv.refused_segments(), [refused]);
        assert_eq!(world.hv.refusal(), None, "{reason}");
        assert!(world.hv.groups().spe().segments().loads().is_empty());
    }
}

#[test]
fn an_end_that_the_notifier_does_not_take_gives_no_event() {
    // lv1 sends an event only to a port, and only when the notifier's mask
    // holds its bit [OFW-4.93 lv1 a:0x2F9978-0x2F9998].
    let masked = TransitionNotifier {
        spe: SPE,
        port: PORT,
        mask: 0,
    };
    let rows = [
        ("no notifier", SpeChange::NotifierCleared(SPE)),
        ("mask 0", SpeChange::NotifierSet(masked)),
    ];
    for (row, notifier) in rows {
        let mut world = World::new(Some(Inverts::default()));
        world.hv.apply_change_unchecked(notifier.into());
        let call = world.call(AUTHENTICATE_PROGRAM_SEGMENT, [SPE, EA | BLOCK, 0]);
        assert_eq!(call.r3, 0, "{row}");
        world.step().expect("the start");
        world.take_mailbox();
        world.queue(0, &[0x55; PLAIN_LEN], true);
        let answer = world.step().expect("the last block");
        assert!(answer.resumed.is_empty(), "{row}");
        assert!(!world.pending(PORT), "{row}");
        // The shadow page still tells the end.
        assert_eq!(ended(&world), [4, 0x0006_0002, 0, 0], "{row}");
        assert!(world.hv.groups().spe().segments().loads().is_empty());
    }
}

#[test]
fn an_spe_takes_a_command_only_when_it_is_linked_and_ready() {
    let mut world = World::started(Inverts::default());
    world.step().expect("the start");
    world.take_mailbox();
    let waits = |world: &World| world.hv.groups().spe().segments().waits_for_command();
    let find = |world: &mut World| {
        let found = world.hv.find_segment_commands(world.now, &world.memory);
        found.expect("the SPE reads its queue");
    };
    world.store(COMMANDS + 8, &(EA | DATA).to_be_bytes());
    world.store(COMMANDS + 16, &[0, 1]);
    find(&mut world);
    assert!(waits(&world), "no link");
    world.store(COMMANDS + 16, &[0, 0]);
    world.store(QUEUE, &(EA | COMMANDS).to_be_bytes());
    find(&mut world);
    assert!(waits(&world), "not ready");
    world.store(COMMANDS + 16, &[0, 1]);
    find(&mut world);
    assert!(!waits(&world));
}
