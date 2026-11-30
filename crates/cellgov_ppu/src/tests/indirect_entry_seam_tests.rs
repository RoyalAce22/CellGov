use super::tests::word;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::{PPC_BLR, PPC_NOP};

/// A word that no value names except the constant that the code at
/// [`TARGET`] builds.
const NAMED: u64 = 0x2_0000;

/// The address of the first segment of each test.
const FILE: u64 = 0x3_0000;

/// The kernel word at real address 0x10000. Only an 8-byte load across
/// a seam of each test gives it.
const TARGET: u64 = 0x8000_0000_0001_0000;

/// The code `lis r3,2; blr` at [`TARGET`], which builds [`NAMED`] in r3,
/// and a `nop` at [`NAMED`].
///
/// [PPC-Book1 p:51 s:3.3.8] `lis Rx,value` is `addis Rx,0,value`, which puts `value || 0x0000` into Rx.
fn builds_named() -> Code {
    let builds_named = word(PpuInstruction::Addis {
        rt: 3,
        ra: 0,
        imm: 2,
    });
    Code::new(vec![
        CodeSegment {
            vaddr: TARGET,
            words: vec![builds_named, PPC_BLR],
        },
        CodeSegment {
            vaddr: NAMED,
            words: vec![PPC_NOP],
        },
    ])
}

/// The bound of [`builds_named`] over the segments `files`, whose memory
/// sizes are `memory_sizes`, and over their seam windows.
fn bound_with_seams(files: &[FileSegment<'_>], memory_sizes: &[u64]) -> IndirectBound {
    let seams = seam_windows(files, memory_sizes);
    let with_seams: Vec<FileSegment<'_>> = files
        .iter()
        .copied()
        .chain(seams.iter().map(|(vaddr, bytes)| FileSegment {
            vaddr: *vaddr,
            bytes,
        }))
        .collect();
    indirect_entries(&[], &with_seams, &builds_named()).expect("the code has no jump table")
}

/// The file bytes end in `80 00 00 00 00 01`, and the zero-filled tail
/// up to the memory size follows them. An unaligned `ld` of the last six
/// file bytes and two tail bytes gives [`TARGET`], so the reach set holds
/// it, and its `lis r3,2` names [`NAMED`].
///
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the 8 bytes at EA into RT.
#[test]
fn a_load_that_runs_into_the_zero_filled_tail_starts_the_reach_set() {
    let bytes = [0x11, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01];
    let files = [FileSegment {
        vaddr: FILE,
        bytes: &bytes,
    }];

    let bound = bound_with_seams(&files, &[0x100]);

    assert!(bound.lost_targets.is_empty());
    assert_eq!(bound.entries, BTreeSet::from([NAMED]));
}

/// The first segment ends in `80 00 00 00 00 01`, and the second starts at the
/// next address with `00 00`. An unaligned `ld` across the two
/// gives [`TARGET`], so the reach set holds it, and its `lis r3,2` names
/// [`NAMED`].
///
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the 8 bytes at EA into RT.
#[test]
fn a_load_that_runs_into_the_next_segment_starts_the_reach_set() {
    let first = [0x11, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01];
    let second = [0x00, 0x00, 0x22];
    let files = [
        FileSegment {
            vaddr: FILE,
            bytes: &first,
        },
        FileSegment {
            vaddr: FILE + first.len() as u64,
            bytes: &second,
        },
    ];

    let bound = bound_with_seams(&files, &[first.len() as u64, second.len() as u64]);

    assert!(bound.lost_targets.is_empty());
    assert_eq!(bound.entries, BTreeSet::from([NAMED]));
}

#[test]
fn segments_with_a_gap_and_no_zero_filled_tail_have_no_seam_window() {
    let first = [0x11, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01];
    let second = [0x00, 0x00, 0x22];
    let files = [
        FileSegment {
            vaddr: FILE,
            bytes: &first,
        },
        FileSegment {
            vaddr: FILE + first.len() as u64 + 1,
            bytes: &second,
        },
    ];

    let seams = seam_windows(&files, &[first.len() as u64, second.len() as u64]);

    assert_eq!(seams, Vec::new());
    assert_eq!(bound_with_seams(&files, &[7, 3]).entries, BTreeSet::new());
}

/// A function descriptor is 24 bytes, so a read of one across the end of
/// the file bytes takes at most 23 bytes before the end and 23 after it.
/// The end is at `FILE + 40`, so the window starts at the word boundary at
/// or below `FILE + 17`, which is `FILE + 16`, and ends 23 zero bytes
/// after the end.
#[test]
fn a_seam_window_holds_the_file_bytes_before_the_seam_and_zeros_after_it() {
    let bytes: Vec<u8> = (1..=40).collect();
    let files = [FileSegment {
        vaddr: FILE,
        bytes: &bytes,
    }];

    let seams = seam_windows(&files, &[0x100]);

    let from = FILE + 16;
    let mut expected: Vec<u8> = bytes[(from - FILE) as usize..].to_vec();
    expected.extend([0; 23]);
    assert_eq!(seams, vec![(from, expected)]);
}

/// No segment ends where this one starts, so its window starts at its
/// first byte, which is not on a word boundary, and holds no byte before
/// the segment.
#[test]
fn a_seam_window_starts_no_lower_than_the_first_byte_of_its_run() {
    let bytes = [0x11, 0x22, 0x33, 0x44, 0x55];
    let files = [FileSegment {
        vaddr: FILE + 1,
        bytes: &bytes,
    }];

    let seams = seam_windows(&files, &[0x100]);

    let mut expected = bytes.to_vec();
    expected.extend([0; 23]);
    assert_eq!(seams, vec![(FILE + 1, expected)]);
}

/// The first segment holds 4 file bytes and 8 memory bytes, and the
/// second starts at the end of its memory bytes. So both seams of the
/// first segment give a window over the file bytes, the 4 zero-filled
/// bytes and the second segment.
#[test]
fn a_zero_filled_tail_joins_a_segment_to_the_next_one() {
    let first = [0x11, 0x22, 0x33, 0x44];
    let second = [0x55, 0x66, 0x77, 0x88];
    let files = [
        FileSegment {
            vaddr: FILE,
            bytes: &first,
        },
        FileSegment {
            vaddr: FILE + 8,
            bytes: &second,
        },
    ];

    let seams = seam_windows(&files, &[8, 4]);

    let window = vec![0x11, 0x22, 0x33, 0x44, 0, 0, 0, 0, 0x55, 0x66, 0x77, 0x88];
    assert_eq!(seams, vec![(FILE, window.clone()), (FILE, window)]);
}

#[test]
fn a_segment_whose_memory_runs_past_the_top_of_the_address_space_keeps_its_tail_window() {
    let bytes = [0xAA, 0xBB, 0xCC, 0xDD];
    let vaddr = u64::MAX - 0x1F;
    let files = [FileSegment {
        vaddr,
        bytes: &bytes,
    }];

    let seams = seam_windows(&files, &[0x100]);

    let mut expected = bytes.to_vec();
    expected.extend([0; 23]);
    assert_eq!(seams, vec![(vaddr, expected)]);
}

/// A segment that overlaps the first one sorts between it and the
/// segment that starts at its end. Their seam gets its window, so the
/// `ld` across it gives [`TARGET`].
#[test]
fn an_overlapping_segment_between_two_adjacent_segments_keeps_their_seam() {
    let first = [0x11, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01];
    let inside = [0x80];
    let second = [0x00, 0x00, 0x22];
    let files = [
        FileSegment {
            vaddr: FILE,
            bytes: &first,
        },
        FileSegment {
            vaddr: FILE + 2,
            bytes: &inside,
        },
        FileSegment {
            vaddr: FILE + first.len() as u64,
            bytes: &second,
        },
    ];

    let bound = bound_with_seams(&files, &[7, 1, 3]);

    assert!(bound.lost_targets.is_empty());
    assert_eq!(bound.entries, BTreeSet::from([NAMED]));
}

/// The same three segments as the test of the overlapping segment, given
/// in address order and in the reverse order. The window is the same for
/// both, and at the byte that `first` and `inside` both hold, the byte of
/// `first` at the lower address wins.
#[test]
fn the_order_of_the_segments_does_not_change_a_seam_window() {
    let first = [0x11, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01];
    let inside = [0x80];
    let second = [0x00, 0x00, 0x22];
    let first_segment = FileSegment {
        vaddr: FILE,
        bytes: &first,
    };
    let inside_segment = FileSegment {
        vaddr: FILE + 2,
        bytes: &inside,
    };
    let second_segment = FileSegment {
        vaddr: FILE + first.len() as u64,
        bytes: &second,
    };
    let window: Vec<u8> = vec![0x11, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x22];

    let ascending = seam_windows(&[first_segment, inside_segment, second_segment], &[7, 1, 3]);
    let descending = seam_windows(&[second_segment, inside_segment, first_segment], &[3, 1, 7]);

    assert_eq!(ascending, vec![(FILE, window.clone())]);
    assert_eq!(descending, vec![(FILE, window)]);
}

/// The segment starts at address 8, so its seam is less than 23 bytes
/// above address 0. The window starts at the first byte of the segment.
#[test]
fn a_seam_window_of_a_segment_near_address_0_starts_at_its_first_byte() {
    let bytes = [0xAA, 0xBB, 0xCC, 0xDD];
    let files = [FileSegment {
        vaddr: 8,
        bytes: &bytes,
    }];

    let seams = seam_windows(&files, &[0x100]);

    let mut expected = bytes.to_vec();
    expected.extend([0; 23]);
    assert_eq!(seams, vec![(8, expected)]);
}

/// The end of the file bytes is 5 bytes below the top of the address space,
/// so the 23 bytes after it pass the top. The window still starts at the first byte of
/// the segment and holds its file bytes.
#[test]
fn a_seam_window_whose_reach_passes_the_top_of_the_address_space_holds_the_file_bytes() {
    let bytes = [0xAA, 0xBB, 0xCC, 0xDD];
    let vaddr = u64::MAX - 9;
    let files = [FileSegment {
        vaddr,
        bytes: &bytes,
    }];

    let seams = seam_windows(&files, &[0x100]);

    assert_eq!(seams.len(), 1);
    assert_eq!(seams[0].0, vaddr);
    assert!(seams[0].1.starts_with(&bytes));
}

/// The first segment holds 7 file bytes and has a memory size of 3, which
/// is below its file size. The second starts at the address 3 above it,
/// inside those file bytes. Every file byte is a memory byte, so no
/// segment ends where another starts and the file bytes have no
/// zero-filled tail.
#[test]
fn a_memory_size_below_the_file_size_leaves_no_seam_inside_the_file_bytes() {
    let first = [0x11, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01];
    let second = [0x00, 0x00, 0x22, 0x33];
    let files = [
        FileSegment {
            vaddr: FILE,
            bytes: &first,
        },
        FileSegment {
            vaddr: FILE + 3,
            bytes: &second,
        },
    ];

    assert_eq!(seam_windows(&files, &[3, 4]), Vec::new());
}
