use super::real_mode::joins;
use super::tests::word;
use super::toc::FunctionWords;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::{PPC_BLR, PPC_NOP};
use std::collections::BTreeMap;

/// The kernel address of the word at the real address 0xFFFF_FFF0.
const TOP: u64 = 0x8000_0000_FFFF_FFF0;

/// Whether r2 at the return point of the call can hold a value that a
/// word wrote, after a walk of the code `words` at [`TOP`].
///
/// Word 0 calls word 3, a `nop` at the real address 0xFFFF_FFFC, and its
/// return point is word 1. Word 0 starts a function with one TOC.
fn return_point_written(words: &[u32]) -> bool {
    let code = Code::new(vec![CodeSegment {
        vaddr: TOP,
        words: words.to_vec(),
    }]);
    let functions = BTreeMap::from([(TOP, BTreeSet::from([0x1_0000]))]);
    let mut walk = FunctionWords::new(&code, &functions);
    walk.grow(&BTreeSet::new());
    walk.tocs.segment(0)[1].written
}

/// The `nop` falls through in 64-bit mode to the `blr` that the segment
/// holds. Its wrap to the real address 0 in 32-bit real mode goes to no
/// held word, and that step alone does not leave the code. When the
/// segment ends at the `nop`, the 64-bit fall-through leaves the code.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
#[test]
fn a_32_bit_real_mode_step_to_an_unheld_word_does_not_mark_the_return_points() {
    let call = word(PpuInstruction::B {
        offset: 12,
        aa: false,
        link: true,
    });
    let head = [call, PPC_NOP, PPC_BLR, PPC_NOP];
    let mut held = head.to_vec();
    held.push(PPC_BLR);
    assert!(!return_point_written(&held));
    assert!(return_point_written(&head));
}

/// A segment from 0x7FFF_FFFF_FFFF_FFF8 holds the word at 0x8000_0000_0000_0000,
/// at the real address 0, after a word of its own. The word at the real
/// address 0xFFFF_FFFC wraps there in 32-bit real mode, so the switch
/// scan takes it as a join.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
#[test]
fn the_word_after_a_32_bit_real_mode_wrap_inside_a_segment_is_a_join() {
    let real_0 = 0x8000_0000_0000_0000;
    let across = CodeSegment {
        vaddr: real_0 - 8,
        words: vec![PPC_NOP; 4],
    };
    let wrap = CodeSegment {
        vaddr: TOP + 8,
        words: vec![PPC_NOP; 2],
    };
    let bound = IndirectBound::default();
    let alone = joins(&Code::new(vec![across.clone()]), &bound);
    assert!(!alone.contains(&real_0));
    assert!(joins(&Code::new(vec![across, wrap]), &bound).contains(&real_0));
}
