//! Replays the captures of the driver queue and of libgcm's flip on the FIFO
//! of a GPU context.

use cellgov_sync::ReservedLine;

use super::*;

/// The flip status word of head 0 in the block of each context.
const FLAGS: [u64; 2] = [0x1080_10C0, 0x1080_50C0];

/// The distance between the flip status words of two heads.
const HEAD: u64 = 0x40;

/// Binds lv1's own object to subchannel 7, as libgcm does for a new context.
fn bind() -> Vec<u32> {
    method(7, 0, &[0xCAFE_BABE])
}

/// Moves the runtime to the next display event or end of a flip timer, which
/// fires there.
fn fire_next(gpu: &mut Gpu) {
    let next = [gpu.rt.next_display_event(), gpu.rt.next_flip_timer()];
    let next = next.into_iter().flatten().min().expect("a running clock");
    gpu.rt.time = next;
    gpu.rt.registry.set_clock(UnitId::new(0), next);
    gpu.commit(&[]);
    assert_eq!(gpu.stop(), None);
}

#[test]
fn each_driver_queue_method_leaves_the_flag_word_of_the_console() {
    // The words of the capture are in `ppu/frame_layout.h` of the probe.
    const RECORDS: usize = 8 * 69;
    let words = console_words("rsx_driver_queue_flags");
    let records = &words[52..][..5 * RECORDS];
    let mut replay = Replay::new();
    replay.flush(&bind());
    let mut events = 0;
    for (index, record) in records.as_chunks::<5>().0.iter().enumerate() {
        let [head, argument, before, at_reference, after_sleep] = *record;
        let at = FLAGS[0] + HEAD * u64::from(head);
        replay.gpu.store(at, before);
        let reference = words[27] + index as u32;
        let queue = method(7, 0x940 + 4 * head, &[argument]);
        let [landed, get, put] = replay.flush(&[queue, method(0, 0x50, &[reference])].concat());
        assert_eq!((landed, get), (reference, put), "record {index}");
        assert_eq!(replay.gpu.word(at), at_reference, "record {index}");
        // A display event came during the sleep of these records.
        if after_sleep != at_reference {
            fire_next(&mut replay.gpu);
            events += 1;
        }
        assert_eq!(replay.gpu.word(at), after_sleep, "record {index}");
    }
    assert_ne!(events, 0, "no record shows a display event");
}

#[test]
fn a_driver_queue_method_ends_the_reservation_that_it_ends_on_the_console() {
    let words = console_words("rsx_driver_queue_reservation");
    assert_eq!(words[0], 0, "each stage of the program ran");
    // Each row: the head, the argument, and the captured words that hold
    // whether the conditional store landed and the flag word of the head.
    for (head, argument, stored, flag) in [(0, 5, 10, 11), (2, 7, 12, 14)] {
        let mut replay = Replay::new();
        replay.flush(&bind());
        let at = FLAGS[0] + HEAD * u64::from(head);
        replay.gpu.store(at, 0);
        let unit = UnitId::new(0);
        let line = ReservedLine::containing(FLAGS[0]);
        let reservations = replay.gpu.rt.reservations_mut();
        reservations.insert_or_replace(unit, line);
        replay.flush(&method(7, 0x940 + 4 * head, &[argument]));
        let held = replay.gpu.rt.reservations().is_held_by(unit);
        assert_eq!(u32::from(held), words[stored], "head {head}");
        assert_eq!(replay.gpu.word(at), words[flag], "head {head}");
    }
}

#[test]
fn libgcm_s_flip_commands_complete_the_flip_as_on_the_console() {
    // Words 21 and 22 on: the count and the words of the commands that
    // gcmSetFlip wrote for display buffer 0 of the context in slot 1.
    let words = console_words("rsx_channel_rw_select_flip");
    let commands = &words[22..][..words[21] as usize];
    // The flip status after the reset and at the end of the poll.
    let console = console_words("rsx_flip_status_transition");
    assert_eq!(console[0], 0, "each step of the program succeeded");
    const FLAG: u64 = FLAGS[1] + HEAD;
    let status = |gpu: &Gpu| u32::from(gpu.word(FLAG) & 0x8000_0000 == 0);

    // For VSYNC, libgcm sends lv1's flip mode 2 or 3, and the captures do not
    // show which one. Mode 3 completes at the end of the timer that the
    // display event sets.
    for (mode, events) in [(2, 1), (3, 2)] {
        let mut gpu = Gpu::new();
        // The memory of this context does not hold the buffer of the console.
        let calls: [&[u64]; 3] = [
            &[CONTEXTS[1], 0x104, 0, 16 << 32 | 16, 64 << 32],
            &[CONTEXTS[1], 0x101, 1, mode],
            &[CONTEXTS[1], 0x10A, 1, 0x7FFF_FFFF, 0],
        ];
        for call in calls {
            gpu.hypercall(GPU_CONTEXT_ATTRIBUTE, call);
        }
        // The flip sequence calls the subroutine at the offset 0.
        gpu.place(1, 0, &[RETURN]);
        let start = gpu.run(1, &bind());
        let put = gpu.place(1, start, commands);
        gpu.kick(1, put);
        // The commands wait for the 1 of another program in device 8.
        let label = |gpu: &Gpu| gpu.word(LABELS[1] + 0x10);
        assert_eq!(label(&gpu), 0x1337_C0D3, "mode {mode}");
        assert_eq!(gpu.word(FLAG), 0x4000_0001, "mode {mode}");
        gpu.store(DEVICE_8 + 0x30, 1);
        assert_eq!((gpu.stop(), gpu.get(1)), (None, put), "mode {mode}");
        for _ in 0..events {
            assert_eq!(label(&gpu), u32::MAX, "mode {mode}");
            assert_eq!(status(&gpu), console[1], "mode {mode}");
            fire_next(&mut gpu);
        }
        assert_eq!(label(&gpu), 0, "mode {mode}");
        assert_eq!(status(&gpu), console[3], "mode {mode}");
    }
}
