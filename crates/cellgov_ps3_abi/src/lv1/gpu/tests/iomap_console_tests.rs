//! Holds the I/O windows of the GPU contexts to the I/O segments that
//! lv1 keeps out of its free segments, in [`IO_SEGMENT_CAPTURE`].
//!
//! Facts: `topic:lv1.gpu.context_io_window`.

use std::collections::BTreeSet;

use super::*;
use crate::lv1::device_bus::{io_segment_index, IO_SEGMENT_CAPTURE, IO_SEGMENT_INDEX_MAX};

/// The bit word of segments 0 to 63, where a set bit marks a free segment
/// [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C].
fn free_segments() -> u64 {
    let path = cellgov_micro_suite::required_peek!(IO_SEGMENT_CAPTURE, "bitmap.tsv");
    let text = std::fs::read_to_string(&path).expect("the capture's rows");
    let rows: Vec<Vec<&str>> = text
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect())
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][1..3], ["2", "yes"], "both reads agree");
    u64::from_str_radix(rows[0][3].trim_start_matches("0x"), 16).expect("a hexadecimal cell")
}

/// The segments that the check covers: those above the segments of
/// `allocate_io_segment`, to 2 past the last segment of a context.
const CHECKED: std::ops::Range<u64> = IO_SEGMENT_INDEX_MAX + 1..16;

#[test]
fn the_windows_of_all_contexts_are_the_segments_that_the_console_keeps_for_them() {
    let free = free_segments();
    let kept: BTreeSet<u64> = CHECKED
        .filter(|segment| free & (1 << segment) == 0)
        .collect();
    let windows: BTreeSet<u64> = (0..GPU_CONTEXT_SLOTS)
        .flat_map(|slot| [0, GPU_CONTEXT_WIDE_IO_WINDOW].map(|mode| (slot, mode)))
        .flat_map(|(slot, mode)| {
            let window = gpu_context_io_window(slot, mode);
            io_segment_index(window.address)..io_segment_index(window.address + window.size)
        })
        .collect();
    assert_eq!(windows, kept);
}
