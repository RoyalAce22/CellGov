//! Holds the storage control bits of the pages of a GPU context to the
//! loads of a game in the capture `rsx_label_caching_extent`.

use super::tests::{machine, map};
use super::*;
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_G, PTE_I};

/// Whether the console holds the place of the stages `first` and
/// `first + 1` caching-inhibited. The stage `first` is an aligned load, and
/// the next stage is an unaligned load. The PPE refuses an unaligned load
/// only in caching-inhibited storage.
fn caching_inhibited(console: &[u32], first: usize) -> bool {
    let stage = |stage: usize| [0, 1].map(|word| console[3 * stage + word]);
    assert_eq!(stage(first), [1, 1], "the aligned load completed");
    let [reached, passed] = stage(first + 1);
    assert_eq!(reached, 1);
    passed == 0
}

#[test]
fn only_the_reports_of_a_context_are_caching_inhibited_as_on_the_console() {
    let path = cellgov_micro_suite::required_capture!("rsx_label_caching_extent", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let console = payload.as_chunks::<4>().0.iter();
    let console: Vec<u32> = console.map(|&word| u32::from_be_bytes(word)).collect();
    assert_eq!(console[0], 0, "the program ran to its end");

    let mut machine = machine();
    let open = machine.hv.groups().gpu().regions().expect("an open");
    // The console's game has the context in slot 1. Each row: the page, and
    // the stage of the aligned load at its place.
    let rows = [
        (open.lv1_area + 0x4000, 1),
        (open.kept_area + GPU_REPORTS_BYTES, 5),
    ];
    for (page, stage) in rows {
        for flags in [0, PTE_I | PTE_G] {
            let (r3, entry) = map(&mut machine, 0, page, flags);
            assert_eq!(r3, 0, "{page:#x}");
            let inhibited = entry & PTE_I != 0;
            assert_eq!(inhibited, caching_inhibited(&console, stage), "{page:#x}");
        }
    }
}
