//! Holds `gpu_context_iomap` to the mappings that a game's own GPU
//! context takes and refuses in [`GPU_CONTEXT_IOMAP_CAPTURE`] and
//! [`GPU_CONTEXT_IOMAP_WIDE_CAPTURE`].
//!
//! The game sends LV2 syscalls 672 and 673. The kernel sends one
//! `gpu_context_iomap` for each, and returns `CELL_EINVAL` for a nonzero
//! r3 of lv1 [OFW-4.93 lv2_kernel a:0x80000000000EC3BC-0x80000000000EC3CC].
//!
//! Facts: `topic:lv1.gpu.4_93_kernel_s_calls_of_gpu_context_iomap`.

use super::console_tests::{answered, captured_mode};
use super::tests::KERNEL_CLEAR;
use super::*;
use crate::Hypervisor;
use cellgov_ps3_abi::lv1::call::{
    ALLOCATE_MEMORY, GPU_CONTEXT_ALLOCATE, GPU_MEMORY_ALLOCATE, GPU_OPEN,
};
use cellgov_ps3_abi::lv1::gpu::{GPU_CONTEXT_IOMAP_CAPTURE, GPU_CONTEXT_IOMAP_WIDE_CAPTURE};
use cellgov_ps3_abi::lv2::errno::CELL_EINVAL;

/// One mapping call of a probe, and the console's r3 of the syscall.
struct Call {
    offset: u64,
    flags: u64,
    console: u64,
}

fn payload_words(probe: &str) -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(probe, "cgov_frame.bin");
    cellgov_micro_suite::frame_payload(&path)
        .as_chunks::<8>()
        .0
        .iter()
        .map(|&word| u64::from_be_bytes(word))
        .collect()
}

/// The unmap records at the end of a payload: an offset and an r3 each.
fn unmaps(records: &[u64]) -> impl Iterator<Item = Call> + '_ {
    records.as_chunks::<2>().0.iter().map(|unmap| Call {
        offset: unmap[0],
        flags: KERNEL_CLEAR,
        console: unmap[1],
    })
}

/// Sends `calls` from a game's context with the system mode `system_mode`
/// in slot 1, and checks each answer. The result is the offset and the
/// flags of each call that the console refused.
fn replay(system_mode: u64, console_context: u64, calls: &[Call]) -> Vec<(u64, u64)> {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    answered(&mut hv, GPU_OPEN, [0; 5]);
    let [_, memory] = answered(&mut hv, GPU_MEMORY_ALLOCATE, [0x10_0000, 0, 0, 0, 0]);
    // The XMB's context holds slot 0.
    let xmb = [memory, captured_mode(0), 0, 0, 0];
    answered(&mut hv, GPU_CONTEXT_ALLOCATE, xmb);
    let game = [memory, system_mode, 0, 0, 0];
    let [_, context] = answered(&mut hv, GPU_CONTEXT_ALLOCATE, game);
    assert_eq!(context, console_context);
    let [_, lpar_address] = answered(&mut hv, ALLOCATE_MEMORY, [0x10_0000, 20, 0, 0, 0]);

    let mut refused = Vec::new();
    for call in calls {
        let given = [context, call.offset, lpar_address, 0x10_0000, call.flags];
        let [r3, _] = answered(&mut hv, GPU_CONTEXT_IOMAP, given);
        let expected = if call.console == 0 {
            0
        } else {
            assert_eq!(call.console, u64::from(CELL_EINVAL), "{given:x?}");
            refused.push((call.offset, call.flags));
            GPU_CONTEXT_IOMAP_R3
        };
        assert_eq!(r3, expected, "{given:x?}");
    }
    refused
}

#[test]
fn a_game_s_context_takes_and_refuses_the_mappings_that_the_console_does() {
    let words = payload_words(GPU_CONTEXT_IOMAP_CAPTURE);
    assert_eq!(words.len(), 6 + 7 * 3 + 3 * 2);
    assert_eq!(words[0], 0, "rsxInit succeeded on the console");
    let (maps, clears) = words[6..].split_at(7 * 3);
    let maps = maps.as_chunks::<3>().0.iter().map(|map| Call {
        offset: map[0],
        flags: map[1],
        console: map[2],
    });
    let calls: Vec<_> = maps.chain(unmaps(clears)).collect();
    assert_eq!(
        // The mode of the kernel's second context record. The probe reads 0
        // from its driver info block. Neither value has the bit of the small
        // pages or of the wide window.
        replay(captured_mode(1), words[2], &calls),
        [(0x1000_0000, 0), (0x21_0000, 0), (0x30_0000, 1)]
    );
}

#[test]
fn a_game_s_context_with_the_wide_window_maps_512_mb_as_the_console_does() {
    let words = payload_words(GPU_CONTEXT_IOMAP_WIDE_CAPTURE);
    assert_eq!(words.len(), 4 + 6 * 2 + 4 * 2);
    assert_eq!(words[..2], [0, 0], "both allocations succeeded");
    let (maps, clears) = words[4..].split_at(6 * 2);
    let maps = maps.as_chunks::<2>().0.iter().map(|map| Call {
        offset: map[0],
        flags: 0,
        console: map[1],
    });
    let calls: Vec<_> = maps.chain(unmaps(clears)).collect();
    assert_eq!(
        replay(words[2], words[3], &calls),
        [(0x2000_0000, 0), (0x1021_0000, 0)]
    );
}
