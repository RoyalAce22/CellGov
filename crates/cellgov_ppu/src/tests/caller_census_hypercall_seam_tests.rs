use super::hypercall_ctr_copy_tests::call;
use super::hypercall_ctr_decrement_tests::{window, SC};
use super::hypercall_ctr_virtual_tests::bctr;
use super::hypercall_entry_tests::{code, data_bytes, elf, ordinals, Segment, POINTERS};
use super::hypercall_tests::{elf as one_segment_elf, KERNEL};
use super::*;

/// The kernel address of a `bl` and a `bctr`. Its real address is 4 GiB,
/// so only an 8-byte value names one of its words.
const STUB: u64 = KERNEL + 0x1_0000_0000;

/// The bytes of [`STUB`] as a doubleword in memory.
const STUB_BYTES: [u8; 8] = STUB.to_be_bytes();

/// The address of each `bcctr`, `bclr` or `rfid` whose target the scan of
/// the ELF `elf` loses.
fn lost_targets(elf: &[u8]) -> Vec<u64> {
    hypercall_losses(elf).expect("the ELF scans").lost_targets
}

/// The segments: the stub, the window, and the two halves of a pointer
/// to [`STUB`] in two data segments, the second `gap` bytes after the
/// end of the first.
fn split_pointer(gap: u64) -> Vec<Segment> {
    vec![
        code(STUB, &[call(), bctr()]),
        data_bytes(POINTERS, STUB_BYTES[..4].to_vec()),
        data_bytes(POINTERS + 4 + gap, STUB_BYTES[4..].to_vec()),
        window(&[]),
    ]
}

/// The last word of the stub segment is the high-order word of [`STUB`],
/// and its memory size is larger than its file size. So an `ld` of that
/// word and the first zero-filled word gives [`STUB`], control reaches
/// the `bctr` after the call, and the `bctr` loses its target. With no
/// zero-filled bytes, no value names the stub.
///
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the 8 bytes at EA into RT.
#[test]
fn the_hypercall_scan_reads_a_pointer_that_runs_into_the_zero_filled_tail() {
    let high = u32::from_be_bytes([STUB_BYTES[0], STUB_BYTES[1], STUB_BYTES[2], STUB_BYTES[3]]);
    let words = [call(), bctr(), high];
    let file_size = 4 * words.len() as u64;

    assert_eq!(
        lost_targets(&one_segment_elf(STUB, &words, 0x100)),
        [STUB + 4]
    );
    assert_eq!(
        lost_targets(&one_segment_elf(STUB, &words, file_size)),
        Vec::<u64>::new()
    );
}

/// The two halves of a pointer to [`STUB`] lie in two data segments, and
/// the second starts at the address after the end of the first. So an
/// `ld` across the two gives [`STUB`], control reaches the `bctr` after
/// the call, and the `bctr` loses its target, which leaves the window's
/// site unresolved. With one byte between the segments, no value names
/// the stub and the site keeps its number.
///
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the 8 bytes at EA into RT.
#[test]
fn the_hypercall_scan_reads_a_pointer_across_two_adjacent_segments() {
    let adjacent = split_pointer(0);
    assert_eq!(ordinals(0, &adjacent), [(SC, None)]);
    assert_eq!(lost_targets(&elf(0, &adjacent)), [STUB + 4]);

    let apart = split_pointer(1);
    assert_eq!(ordinals(0, &apart), [(SC, Some(75))]);
    assert_eq!(lost_targets(&elf(0, &apart)), Vec::<u64>::new());
}
