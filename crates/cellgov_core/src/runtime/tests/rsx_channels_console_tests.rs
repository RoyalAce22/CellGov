//! Replays the RSX command captures on the FIFO of a GPU context.

use super::*;

#[path = "rsx_channels_flip_console_tests.rs"]
mod flip;

/// The IO offset of the first command word of each probe.
const BASE: u32 = 0x13A0;

const LABELS_WRITABLE: u32 = 0x6660_6660;

/// The payload of `probe`, as big-endian words.
fn console_words(probe: &str) -> Vec<u32> {
    let path = cellgov_micro_suite::required_capture!(probe, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words = payload.as_chunks::<4>().0.iter();
    words.map(|&word| u32::from_be_bytes(word)).collect()
}

/// The first context, with its FIFO at the end of the last flush.
struct Replay {
    gpu: Gpu,
    end: u32,
}

impl Replay {
    /// The FIFO at [`BASE`] after the selects that libgcm sends for a new
    /// context: the 3D object on subchannel 0 and the two label objects.
    fn new() -> Self {
        let mut gpu = Gpu::new();
        let selects = [
            method(0, 0, &[0x3133_7000]),
            method(0, 0x60, &[0x6661_6661]),
            method(0, 0x1A4, &[LABELS_WRITABLE]),
        ]
        .concat();
        gpu.run(0, &selects);
        gpu.set_up(0, BASE);
        // The flip sequence calls the subroutine at the offset 0.
        gpu.place(0, 0, &[RETURN]);
        Self { gpu, end: BASE }
    }

    /// Flushes `words`, and returns `REF`, `GET` and `PUT`.
    fn flush(&mut self, words: &[u32]) -> [u32; 3] {
        self.end = self.gpu.place(0, self.end, words);
        self.gpu.kick(0, self.end);
        assert_eq!(self.gpu.stop(), None);
        [self.gpu.reference(0), self.gpu.get(0), self.end]
    }

    fn label(&self, index: u32) -> u32 {
        self.gpu.word(LABELS[0] + u64::from(index << 4))
    }

    fn set_label(&mut self, index: u32, value: u32) {
        self.gpu.store(LABELS[0] + u64::from(index << 4), value);
    }
}

#[test]
fn each_header_form_and_channel_method_does_what_the_console_did() {
    let words = console_words("rsx_fifo_forms");
    assert_eq!(words[2], 8, "the console reached each step");
    let reference = |value| method(0, 0x50, &[value]);
    // The commands of each step, for the offset at which they start.
    let steps: [&dyn Fn(u32) -> Vec<u32>; 7] = [
        &|_| reference(0x1001),
        &|_| vec![0x400C_0050, 0x2001, 0x2002, 0x2003],
        &|at| [jump(at + 12), reference(0xBAD3), reference(0x3003)].concat(),
        &|at| [vec![(at + 12) | 1], reference(0xBAD4), reference(0x4004)].concat(),
        &|at| {
            [
                call(at + 16),
                reference(0x5005),
                jump(at + 36),
                method(0, 0x64, &[65 << 4]),
                method(0, 0x6C, &[0xA5A5]),
                vec![RETURN],
            ]
            .concat()
        },
        &|_| {
            let acquire = method(0, 0x68, &[0xA5A5]);
            [method(0, 0x64, &[65 << 4]), acquire, reference(0x6006)].concat()
        },
        &|_| [method(0, 0x100, &[0]), reference(0x7007)].concat(),
    ];
    let mut replay = Replay::new();
    for (index, step) in steps.iter().enumerate() {
        let commands = step(replay.end);
        let [reference, get, put] = replay.flush(&commands);
        assert_eq!(reference, words[4 + 3 * index], "step {index}");
        assert_eq!(get, put, "step {index}");
    }
    assert_eq!(replay.label(65), words[27]);
    let offset = method(0, 0x1D6C, &[66 << 4]);
    replay.flush(&[offset, method(0, 0x1D70, &[0x1122_3344])].concat());
    assert_eq!(replay.label(66), words[25]);
}

#[test]
fn each_class_releases_at_its_own_offset_as_on_the_console() {
    let words = console_words("rsx_semaphore_offset_classes");
    assert_eq!(words[2], 3, "the console reached each step");
    let channel = |label: u32| method(0, 0x64, &[label << 4]);
    let engine = |label: u32| method(0, 0x1D6C, &[label << 4]);
    let steps = [
        [
            engine(90),
            channel(91),
            method(0, 0x1D70, &[0x1122_3344]),
            method(0, 0x6C, &[0x5B5B_0001]),
        ]
        .concat(),
        [
            channel(92),
            engine(93),
            method(0, 0x6C, &[0x5C5C_0002]),
            method(0, 0x1D70, &[0x5566_7788]),
        ]
        .concat(),
        [
            method(0, 0x6C, &[0x3C3C_0003]),
            method(0, 0x1D70, &[0x1D1D_0004]),
        ]
        .concat(),
    ];
    let mut replay = Replay::new();
    for (step, (commands, labels)) in steps.iter().zip([[91, 90], [92, 93], [92, 93]]).enumerate() {
        replay.flush(commands);
        let at = 7 + 8 * step;
        let console = [words[at + 3], words[at + 5]];
        assert_eq!(labels.map(|label| replay.label(label)), console, "{step}");
    }
    let last = [90, 91, 92, 93].map(|label| replay.label(label));
    assert_eq!(last, words[31..35]);
}

#[test]
fn no_method_runs_after_the_select_of_the_writable_labels_as_on_the_console() {
    let reference = |step: u32| method(0, 0x50, &[0x5E1E_0000 + step]);
    let select = [method(0, 0x60, &[LABELS_WRITABLE]), reference(2)].concat();
    let jump_words = console_words("rsx_channel_rw_select_jump");
    let flip = console_words("rsx_channel_rw_select_flip");
    let classes = console_words("rsx_channel_rw_select_other_classes");
    let later = console_words("rsx_channel_semaphore_rw_select");

    // Each row: the captured words, the index of `GET` at each step with `PUT`
    // after it, the commands after the select, and the label that holds the
    // captured word 3 before and after them.
    type Row<'a> = (&'a [u32], &'a [usize], Vec<Vec<u32>>, Option<u32>);
    let empty = method(0, 0x100, &[0]);
    let over = [vec![jump_words[3]], empty.clone(), empty, reference(3)].concat();
    let engine = [
        method(0, 0x1D6C, &[70 << 4]),
        method(0, 0x1D70, &[0x5E1E_0003]),
    ];
    let release = [method(0, 0x64, &[69 << 4]), method(0, 0x6C, &[0x5E1E_0004])];
    let count = flip[21] as usize;
    let rows: [Row<'_>; 4] = [
        (
            &jump_words,
            &[7, 12, 17, 22],
            vec![over, reference(4)],
            None,
        ),
        (
            &flip,
            &[6, 11, 18],
            vec![flip[22..22 + count].to_vec()],
            None,
        ),
        (
            &classes,
            &[9, 15, 21, 27],
            vec![engine.concat(), method(0, 0xE948, &[5])],
            Some(70),
        ),
        (
            &later,
            &[6, 11, 16, 21],
            vec![reference(3), release.concat()],
            Some(69),
        ),
    ];
    for (row, (words, gets, after, label)) in rows.into_iter().enumerate() {
        let mut replay = Replay::new();
        if let Some(label) = label {
            replay.set_label(label, words[3]);
        }
        let steps = [vec![reference(1), select.clone()], after].concat();
        assert_eq!(steps.len(), gets.len(), "row {row}");
        for (step, (commands, &at)) in steps.iter().zip(gets).enumerate() {
            let console = [0x5E1E_0001, words[at], words[at + 1]];
            assert_eq!(replay.flush(commands), console, "row {row} step {step}");
        }
        if let Some(label) = label {
            assert_eq!(replay.label(label), words[3], "row {row}");
        }
    }
}
