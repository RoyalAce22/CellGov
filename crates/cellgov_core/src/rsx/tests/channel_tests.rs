use super::*;
use cellgov_mem::lanes::{contribution, source, value_term, LaneIndex};
use GpuMethodEffect as Effect;
use GpuMethodRefusal as Refusal;
use GpuSemaphoreArea::{Device8, Labels};

const LABELS: u32 = 0x6661_6661;
const LABELS_WRITABLE: u32 = 0x6660_6660;
const DEVICE_8: u32 = 0x5661_6661;
const DEVICE_8_WRITABLE: u32 = 0x5661_6660;

const THREE_D: u32 = 0x3133_7000;
const IMAGE_FROM_CPU: u32 = 0x3133_7808;
const SCALED_IMAGE: u32 = 0x3137_AF00;
const LV1_OBJECT: u32 = 0xCAFE_BABE;

/// A channel after `methods` on subchannel 1, each with its argument.
fn channel(methods: &[(u16, u32)]) -> GpuChannel {
    let mut channel = GpuChannel::default();
    for &(method, argument) in methods {
        let ran = channel.run_method(1, method, argument);
        assert_eq!(ran, Ok(Effect::None), "{method:#x} {argument:#x}");
    }
    channel
}

fn semaphore(area: GpuSemaphoreArea, offset: u32) -> GpuSemaphore {
    GpuSemaphore { area, offset }
}

#[test]
fn each_method_has_the_effect_that_the_state_before_it_gives() {
    // Facts: `topic:lv1.gpu.channel_objects`, `topic:vsh.gpu_commands`.
    let engine_release = Refusal::Unmodelled(
        GpuObjectClass::ThreeD,
        Some("a semaphore after the texture reads"),
    );
    // Each row: the methods before, the method, its argument and its result.
    type Row = (
        &'static [(u16, u32)],
        u16,
        u32,
        Result<GpuMethodEffect, GpuMethodRefusal>,
    );
    let rows: &[Row] = &[
        (&[], 0x50, 7, Ok(Effect::Reference(7))),
        (
            &[(0x60, LABELS), (0x64, 0x420)],
            0x6C,
            9,
            Ok(Effect::Release(semaphore(Labels, 0x420), 9)),
        ),
        (
            &[(0x60, DEVICE_8), (0x64, 0x30)],
            0x68,
            9,
            Ok(Effect::Acquire(semaphore(Device8, 0x30), 9)),
        ),
        (
            &[(0x60, LABELS), (0x64, 0xFFC)],
            0x68,
            0,
            Ok(Effect::Acquire(semaphore(Labels, 0xFFC), 0)),
        ),
        // The two classes keep their own offsets and objects.
        (
            &[
                (0, THREE_D),
                (0x60, DEVICE_8),
                (0x64, 0x30),
                (0x1A4, LABELS_WRITABLE),
                (0x1D6C, 0x410),
            ],
            0x1D70,
            0x1122_3344,
            Ok(Effect::Release(semaphore(Labels, 0x410), 0x1144_3322)),
        ),
        (
            &[(0, THREE_D), (0x1A4, DEVICE_8_WRITABLE), (0x1D6C, 0)],
            0x1D70,
            0,
            Ok(Effect::Release(semaphore(Device8, 0), 0)),
        ),
        (&[(0, THREE_D)], 0x180, 0x6660_420F, Ok(Effect::None)),
        // The first method past those whose argument is a handle.
        (&[(0, THREE_D)], 0x200, 0x1234, Ok(Effect::None)),
        (&[(0, THREE_D)], 0x1808, 5, Ok(Effect::None)),
        (&[(0, IMAGE_FROM_CPU)], 0x2F8, 1, Ok(Effect::None)),
        // Facts: `lv1.gpu.flips.method_flip`, `lv1.gpu.flips.method`.
        (&[(0, LV1_OBJECT)], 0x924, 0, Ok(Effect::RunByLv1)),
        (&[(0, LV1_OBJECT)], 0x95C, 5, Ok(Effect::RunByLv1)),
        // The refused methods.
        // A refused bind keeps the object of the subchannel.
        (
            &[(0, THREE_D)],
            0,
            0x1234,
            Err(Refusal::UnknownObject(0x1234)),
        ),
        (
            &[(0, THREE_D)],
            0x180,
            0x1234,
            Err(Refusal::UnknownObject(0x1234)),
        ),
        (&[], 0x100, 0, Err(Refusal::NoObject)),
        (
            &[],
            0x60,
            0x6662_6660,
            Err(Refusal::SemaphoreObject(Some(0x6662_6660))),
        ),
        (&[], 0x6C, 0, Err(Refusal::SemaphoreObject(None))),
        (&[(0x60, LABELS)], 0x6C, 0, Err(Refusal::NoSemaphoreOffset)),
        (&[], 0x64, 0x1000, Err(Refusal::SemaphoreOffset(0x1000))),
        (&[], 0x64, 0x422, Err(Refusal::SemaphoreOffset(0x422))),
        (
            &[(0, IMAGE_FROM_CPU)],
            0x19C,
            0x6660_4210,
            Err(Refusal::UnknownObject(0x6660_4210)),
        ),
        (
            &[(0, THREE_D)],
            0x1A4,
            0x1234,
            Err(Refusal::UnknownObject(0x1234)),
        ),
        (
            &[(0, THREE_D), (0x1A4, LABELS)],
            0x1D70,
            0,
            Err(Refusal::SemaphoreObject(Some(LABELS))),
        ),
        (
            &[(0, THREE_D), (0x1A4, LABELS_WRITABLE)],
            0x1D70,
            0,
            Err(Refusal::NoSemaphoreOffset),
        ),
        (
            &[(0, THREE_D), (0x1A4, LABELS_WRITABLE), (0x1D6C, 0x414)],
            0x1D70,
            0,
            Err(Refusal::SemaphoreOffset(0x414)),
        ),
        (
            &[(0, THREE_D), (0x1A4, LABELS_WRITABLE)],
            0x1D74,
            0,
            Err(engine_release),
        ),
        (
            &[(0, THREE_D)],
            0x224,
            0,
            Err(Refusal::Unmodelled(GpuObjectClass::ThreeD, None)),
        ),
        (
            &[(0, LV1_OBJECT)],
            0x930,
            0,
            Err(Refusal::Unmodelled(GpuObjectClass::Lv1, None)),
        ),
        (
            &[(0, 0x3133_7303)],
            0x328,
            0,
            Err(Refusal::Unmodelled(
                GpuObjectClass::MemoryCopy,
                Some("the bytes of a memory copy"),
            )),
        ),
    ];
    for (before, method, argument, expected) in rows {
        let mut channel = channel(before);
        let state = channel.clone();
        let result = channel.run_method(1, *method, *argument);
        assert_eq!(result, *expected, "{before:x?} {method:#x}");
        if result.is_err() {
            assert_eq!(channel, state, "{before:x?} {method:#x}");
        }
    }
}

#[test]
fn an_object_answers_on_its_own_subchannel() {
    let mut channel = channel(&[(0, SCALED_IMAGE)]);
    assert_eq!(channel.run_method(2, 0, THREE_D), Ok(Effect::None));
    let refused = |class| Err(Refusal::Unmodelled(class, None));
    // 0x1808 starts a drawing of the 3D class only.
    assert_eq!(
        channel.run_method(1, 0x1808, 0),
        refused(GpuObjectClass::ScaledImage)
    );
    assert_eq!(channel.run_method(2, 0x1808, 0), Ok(Effect::None));
    assert_eq!(channel.run_method(3, 0x1808, 0), Err(Refusal::NoObject));
}

#[test]
fn the_select_of_a_writable_semaphore_object_fails_and_changes_no_object() {
    // Facts: `topic:rsx_semaphore_channel_stop`, `topic:lv1.gpu.fifo_interrupts`.
    for (object, result, area) in [
        (LABELS, Effect::None, Labels),
        (LABELS_WRITABLE, Effect::Fails, Device8),
        (DEVICE_8, Effect::None, Device8),
        (DEVICE_8_WRITABLE, Effect::Fails, Device8),
    ] {
        let mut channel = channel(&[(0x60, DEVICE_8), (0x64, 0x30)]);
        assert_eq!(channel.run_method(1, 0x60, object), Ok(result));
        let release = Effect::Release(semaphore(area, 0x30), 5);
        assert_eq!(channel.run_method(1, 0x6C, 5), Ok(release), "{object:#x}");
    }
}

/// The channel with the header `word` at the offset 0x1000, and whether it
/// took the header.
fn started(word: u32) -> (GpuChannel, bool) {
    let mut channel = GpuChannel::default();
    let taken = channel.start_command(0x1000, crate::rsx::method::decode_header(word));
    (channel, taken)
}

#[test]
fn each_argument_of_a_command_queues_one_method() {
    // Each row: the header, and the methods of its arguments.
    let rows: [(u32, &[u16]); 4] = [
        (0x0000_2100, &[]),
        (0x0004_2100, &[0x100]),
        (0x000C_2100, &[0x100, 0x104, 0x108]),
        (0x400C_2100, &[0x100, 0x100, 0x100]),
    ];
    for (word, methods) in rows {
        let (mut channel, taken) = started(word);
        assert!(taken);
        for (argument, &method) in (7..).zip(methods) {
            assert_eq!(channel.open_command(), Some(0x1000), "{word:#x}");
            assert_eq!(channel.queue(argument), Ok(()));
            let queued = GpuQueuedMethod {
                command: 0x1000,
                subchannel: 1,
                method,
                argument,
            };
            assert_eq!(channel.oldest(), Some(queued), "{word:#x}");
            channel.drop_oldest();
        }
        assert_eq!(channel, GpuChannel::default(), "{word:#x}");
    }
}

#[test]
fn the_fifo_takes_no_method_past_the_last_one_and_no_unknown_channel_method() {
    for (word, taken) in [(0x0004_1FFC, true), (0x0008_1FFC, false)] {
        assert_eq!(started(word).1, taken, "{word:#x}");
    }
    assert!(started(0x4008_1FFC).1);
    // The second argument goes to the method 0x54.
    let (mut channel, _) = started(0x0008_E050);
    assert_eq!(channel.queue(1), Ok(()));
    let state = channel.clone();
    let refused = GpuQueuedMethod {
        command: 0x1000,
        subchannel: 7,
        method: 0x54,
        argument: 2,
    };
    assert_eq!(channel.queue(2), Err(refused));
    assert_eq!(channel, state);
}

#[test]
fn a_scaled_image_copies_nothing_when_one_size_is_empty() {
    const FULL: u32 = 0x0001_0001;
    // Each row: the methods that set a size, and whether the copy is empty.
    let rows: [(&[(u16, u32)], bool); 9] = [
        (&[], false),
        (&[(0x30C, 0)], true),
        (&[(0x30C, FULL)], false),
        (&[(0x314, 0)], true),
        (&[(0x30C, 0), (0x314, 0)], true),
        (&[(0x30C, 0), (0x314, FULL)], true),
        (&[(0x30C, FULL), (0x314, 0)], true),
        (&[(0x30C, FULL), (0x314, 1)], true),
        (&[(0x30C, FULL), (0x314, FULL)], false),
    ];
    for (sizes, empty) in rows {
        let mut channel = channel(&[&[(0, SCALED_IMAGE)], sizes].concat());
        let copy = GpuObjectClass::ScaledImage;
        let expected = if empty {
            Ok(Effect::None)
        } else {
            Err(Refusal::Unmodelled(
                copy,
                Some("the pixels of a scaled image"),
            ))
        };
        assert_eq!(channel.run_method(1, 0x40C, 0), expected, "{sizes:x?}");
    }
}

#[test]
fn a_refusal_says_what_the_method_writes() {
    const FLIP: Gap = Gap::not_modelled(System::Lv1, "a flip of head 9");
    let method = Gap::not_modelled(System::Gpu, "a GPU method");
    let refusals = [
        (
            Refusal::Unmodelled(GpuObjectClass::ThreeD, Some("a report")),
            "the method of class 0x4097, which writes a report",
            method,
        ),
        (
            Refusal::Unmodelled(GpuObjectClass::Lv1, None),
            "the method of lv1's own object",
            method,
        ),
        (
            Refusal::Lv1(GpuSoftwareMethodError { what: FLIP }),
            "a flip of head 9",
            FLIP,
        ),
    ];
    for (refusal, text, gap) in refusals {
        assert_eq!(refusal.to_string(), text);
        assert_eq!(refusal.gap(), gap);
    }
}

#[test]
fn gpu_channel_sync_term_lane_vector_golden() {
    let mut channel = channel(&[
        (0, THREE_D),
        (0x64, 0x30),
        (0x1D6C, 0x410),
        (0x1A4, 0),
        (0, SCALED_IMAGE),
        (0x30C, 3),
        (0x314, 4),
        (0x60, DEVICE_8),
    ]);
    channel.subroutine = Some(0x1004);
    channel.lv1_turn = Some(GuestTicks::new(77));
    let header = crate::rsx::method::decode_header(0x0010_2100);
    assert!(channel.start_command(0x2000, header));
    for argument in [0, 9] {
        assert_eq!(channel.queue(argument), Ok(()));
    }
    let lane = |field, slot, value| {
        contribution(LaneIndex::new(source::GPU_CHANNEL, 2, field, slot), value)
    };
    const PRESENT: u64 = 1 << 32;
    let lanes = [
        lane(0, 0, 1),
        lane(1, 0, PRESENT | 0x30),
        lane(2, 0, PRESENT | 0x410),
        lane(3, 0, PRESENT | 0x1004),
        lane(4, 0, PRESENT | 0x5661_6661),
        lane(5, 0, PRESENT),
        lane(6, 0, PRESENT | 0x2000),
        lane(6, 1, PRESENT | 0x0002_2108),
        lane(7, 1, PRESENT | 0x3089),
        lane(8, 0, PRESENT | 3),
        lane(8, 1, PRESENT | 4),
        lane(9, 0, PRESENT | 0x2000),
        lane(9, 1, PRESENT | 0x2000),
        lane(10, 0, 0x0001_0100 << 32),
        lane(10, 1, 0x0001_0104 << 32 | 9),
        lane(11, 0, 1),
        lane(11, 1, 77),
    ];
    let sum = lanes.into_iter().fold(0, u128::wrapping_add);
    assert_eq!(value_term(source::GPU_CHANNEL, 2, &channel), sum);
}
