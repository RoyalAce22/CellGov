//! The loader records the pages of each PT_LOAD with no SPU flag as
//! MFC-unmapped, as the `spu_mfc_segment_pages` capture shows them.

use super::code_span_tests::elf;
use super::*;
use crate::state::PpuState;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::format::elf::{PF_R, PF_SPU_R, PF_SPU_W, PF_W, PF_X, PT_LOAD};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};

/// The report marker of a command that completed.
const EXIT_DONE: u32 = 0x600D;

/// A PT_LOAD as address, memory size and flags.
type Load = (u64, u64, u32);

/// A byte span as start and end.
type Span = (u64, u64);

#[test]
fn spu_commands_on_the_page_tails_of_the_unflagged_segments_meet_mfc_unmapped_bytes_as_on_the_console(
) {
    let path = cellgov_micro_suite::required_capture!("spu_mfc_segment_pages", "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    assert_eq!(word(8), 5);
    assert_eq!(p.len(), 48 + 72 * 5);
    // The text and the PPU data segment as the console mapped them.
    let unflagged: Vec<(u64, u64, u32)> = (0..2)
        .map(|h| {
            let at = 16 + 16 * h;
            assert_eq!(word(at + 12), PT_LOAD, "program header {h}");
            assert_eq!(word(at) & (PF_SPU_R | PF_SPU_W), 0, "program header {h}");
            (u64::from(word(at + 4)), u64::from(word(at + 8)), word(at))
        })
        .collect();
    let line = |k: usize| u64::from(word(48 + 72 * k + 68));
    // The uninitialized data's segment, which the PSL1GHT link script
    // gives both SPU flags, as one page.
    let bss = (
        line(0) & !0xFFFF,
        0x1_0000,
        PF_R | PF_W | PF_SPU_R | PF_SPU_W,
    );
    let loads = [unflagged[0], unflagged[1], bss];
    let mut mem = GuestMemory::new((bss.0 + bss.1) as usize);
    load_ppu_elf(&elf(&loads), &mut mem, &mut PpuState::new()).expect("loads");

    // (case, whether the console raised the data-segment cause). Sorted
    // by case.
    for (k, refused) in [(0, false), (1, true), (2, true), (3, true), (4, true)] {
        let at = 48 + 72 * k;
        let target = line(k);
        if refused {
            let (start, size, _) = unflagged[(k - 1) / 2];
            assert!(
                target >= start + size && target >> 16 == start >> 16,
                "case {k}: the line lies in the segment's page, past its end"
            );
            assert_eq!(word(at), 0, "case {k}: the event came");
            assert_eq!(word(at + 12), event::EXCEPTION_MFC_SEGMENT, "case {k}");
            let dar = u64::from(word(at + 16)) << 32 | u64::from(word(at + 20));
            assert_eq!(dar, target, "case {k}: MFC_DAR");
            assert_eq!(word(at + 32), group_join_cause::TERMINATED, "case {k}");
            assert_eq!(word(at + 48), 0, "case {k}: the SPU stopped at the command");
        } else {
            assert_ne!(word(at), 0, "case {k}: no event");
            assert_eq!(word(at + 48), EXIT_DONE, "case {k}: the command completed");
        }
        assert_eq!(
            mem.mfc_unmapped_byte(target, 128),
            refused.then_some(target),
            "case {k}: the line in CellGov's MFC view"
        );
    }
}

#[test]
fn the_pages_of_a_segment_with_no_spu_flag_become_mfc_unmapped_up_to_the_image_end_and_around_spu_segments(
) {
    let spu_rw = PF_R | PF_W | PF_SPU_R | PF_SPU_W;
    // (PT_LOADs as address, memory size and flags; MFC-unmapped spans).
    // The first case is the PSL1GHT layout of the `spu_mfc_segment_access`
    // probe: the text and the PPU data segment carry no SPU flag. The
    // second case keeps a writable segment beside the SPU segment, because
    // the loader refuses a read-only segment that shares its page with a
    // writable one.
    let cases: [(&[Load], &[Span]); 3] = [
        (
            &[
                (0x1_0000, 0x2EC8, PF_R | PF_X),
                (0x2_0000, 0xE80, PF_R | PF_W),
                (0x1000_0000, 0x1A0, PF_R | PF_SPU_R),
                (0x1001_0000, 0x8_0580, spu_rw),
            ],
            &[(0x1_0000, 0x3_0000)],
        ),
        (
            &[
                (0x4_0000, 0x100, PF_R | PF_W),
                (0x4_0800, 0x100, spu_rw),
                (0x6_0000, 0x100, PF_R | PF_X),
            ],
            &[
                (0x4_0000, 0x4_0800),
                (0x4_0900, 0x5_0000),
                (0x6_0000, 0x6_0100),
            ],
        ),
        (
            &[
                (0x1_0000, 0x100, PF_R | PF_X | PF_SPU_R),
                (0x2_0000, 0x100, PF_R | PF_W | PF_SPU_W),
            ],
            &[],
        ),
    ];
    for (loads, spans) in cases {
        let mut mem = GuestMemory::new(0x1100_0000);
        load_ppu_elf(&elf(loads), &mut mem, &mut PpuState::new()).expect("loads");
        assert_eq!(mem.mfc_unmapped_spans(), spans, "{loads:x?}");
    }
}
