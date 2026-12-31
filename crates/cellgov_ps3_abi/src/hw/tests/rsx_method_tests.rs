use super::*;
use GpuObjectClass as Class;

/// The runs of methods from 0x100 that the 4.93 shell queues before and just
/// after its first wait, each with its first and its last method. The list
/// comes from the FIFO of the shell in a boot of the 4.93 kernel by CellGov.
const SHELL_RUNS: &[(Class, &[(u16, u16)])] = &[
    (
        Class::ThreeD,
        &[
            (0x0100, 0x0100),
            (0x0180, 0x01B8),
            (0x0200, 0x0230),
            (0x0238, 0x0238),
            (0x0240, 0x024C),
            (0x0280, 0x028C),
            (0x02B8, 0x0388),
            (0x0394, 0x0398),
            (0x03B0, 0x03B0),
            (0x03B8, 0x047C),
            (0x08C0, 0x08C4),
            (0x08CC, 0x08D8),
            (0x08E4, 0x08E4),
            (0x0900, 0x097C),
            (0x0A00, 0x0A04),
            (0x0A0C, 0x0A0C),
            (0x0A20, 0x0A3C),
            (0x0A60, 0x0A7C),
            (0x0B00, 0x0B64),
            (0x0B80, 0x0BDC),
            (0x1428, 0x142C),
            (0x1450, 0x1454),
            (0x145C, 0x145C),
            (0x1478, 0x147C),
            (0x1680, 0x16BC),
            (0x1738, 0x177C),
            (0x17CC, 0x17CC),
            (0x1804, 0x1804),
            (0x1828, 0x187C),
            (0x1A00, 0x1BFC),
            (0x1D60, 0x1D64),
            (0x1D78, 0x1D9C),
            (0x1DA4, 0x1DA4),
            (0x1DAC, 0x1DB4),
            (0x1E94, 0x1EAC),
            (0x1EE0, 0x1EE8),
            (0x1EF8, 0x1EF8),
            (0x1FC0, 0x1FD4),
            (0x1FE0, 0x1FE0),
            (0x1FE8, 0x1FF8),
        ],
    ),
    (Class::MemoryCopy, &[(0x0180, 0x0188), (0x030C, 0x0324)]),
    (Class::Surfaces2d, &[(0x0180, 0x0188), (0x0300, 0x030C)]),
    (
        Class::SwizzledSurface,
        &[(0x0180, 0x0184), (0x0300, 0x0304)],
    ),
    (Class::ImageFromCpu, &[(0x0180, 0x019C), (0x02FC, 0x030C)]),
    (
        Class::ScaledImage,
        &[
            (0x0180, 0x0184),
            (0x0198, 0x0198),
            (0x02FC, 0x031C),
            (0x0400, 0x040C),
        ],
    ),
];

#[test]
fn each_method_that_the_shell_queues_is_modelled_or_changes_only_the_picture() {
    let modelled = [
        (Class::ThreeD, NV4097_SET_CONTEXT_DMA_SEMAPHORE),
        (Class::ScaledImage, NV3089_CLIP_SIZE),
        (Class::ScaledImage, NV3089_IMAGE_OUT_SIZE),
        (Class::ScaledImage, NV3089_IMAGE_IN),
    ];
    let mut count = 0;
    for &(class, runs) in SHELL_RUNS {
        for &(first, last) in runs {
            for method in (first..=last).step_by(4) {
                let unnamed = UNNAMED_3D_METHODS.iter().find(|row| row.0 == method);
                let argument = match unnamed {
                    Some(&(_, argument)) if class == Class::ThreeD => argument,
                    _ => 0x1234_5678,
                };
                assert_ne!(
                    changes_only_the_picture(class, method, argument),
                    modelled.contains(&(class, method)),
                    "{class:?} {method:#x}"
                );
                count += 1;
            }
        }
    }
    assert_eq!(count, 534);
}

#[test]
fn an_unnamed_method_changes_only_the_picture_with_the_argument_of_the_shell() {
    let mut methods: Vec<u16> = UNNAMED_3D_METHODS.iter().map(|row| row.0).collect();
    methods.dedup();
    assert_eq!(methods.len(), 39);
    assert!(methods.is_sorted());
    for (method, argument) in UNNAMED_3D_METHODS {
        assert!(changes_only_the_picture(Class::ThreeD, method, argument));
        assert!(
            !changes_only_the_picture(Class::ThreeD, method, argument ^ 1),
            "{method:#x}"
        );
    }
}

#[test]
fn the_console_changes_no_watched_word_for_each_unnamed_method() {
    let path = cellgov_micro_suite::required_capture!("rsx_unnamed_methods", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words: Vec<u32> = payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&word| u32::from_be_bytes(word))
        .collect();
    assert_eq!(words[..4], [0, 40, 0, 0], "the console ended each case");
    // Four words for each case: the method, its argument and the two numbers
    // of changed words. The first case sends no method.
    let cases = words[4..].as_chunks::<4>().0;
    let sent = UNNAMED_3D_METHODS.map(|(method, argument)| [u32::from(method), argument, 0, 0]);
    assert_eq!(cases[0], [0; 4]);
    assert_eq!(cases[1..], sent);
}

#[test]
fn no_method_that_writes_memory_changes_only_the_picture() {
    // Each row: the class and the number of its methods that write memory.
    let rows = [
        (Class::Null, 0),
        (Class::MemoryCopy, 2),
        (Class::Surfaces2d, 1),
        (Class::ScaledImage, 2),
        (Class::ImageFromCpu, 0x1C00 / 4 + 1),
        (Class::SwizzledSurface, 1),
        (Class::ThreeD, 4),
        (Class::Lv1, 0),
    ];
    for (class, expected) in rows {
        let writers: Vec<u16> = (0..0x2000)
            .step_by(4)
            .filter(|&method| memory_method(class, method).is_some())
            .collect();
        assert_eq!(writers.len(), expected, "{class:?}");
        for method in writers {
            assert!(
                !changes_only_the_picture(class, method, 0),
                "{class:?} {method:#x}"
            );
        }
    }
}

#[test]
fn an_image_is_empty_when_one_side_is_0() {
    let rows = [
        (0, true),
        (0x0000_0001, true),
        (0x0001_0000, true),
        (0x0001_0001, false),
    ];
    for (size, empty) in rows {
        assert_eq!(image_is_empty(size), empty, "{size:#x}");
    }
}
