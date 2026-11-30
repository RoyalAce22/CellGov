use super::srr_carry_tests::{bctr, lost_r3};
use super::tests::{at, pointer, word};
use super::*;

/// `mtctr r3; bctr`.
fn mtctr_r3_bctr() -> [u32; 2] {
    [word(PpuInstruction::Mtctr { rs: 3 }), bctr()]
}

/// The lost targets of the code `segments`, each a start address and its
/// words, with the file bytes `files`.
fn lost_targets(segments: &[(u64, Vec<u32>)], files: &[FileSegment<'_>]) -> BTreeSet<u64> {
    let code = Code::new(
        segments
            .iter()
            .map(|(vaddr, words)| CodeSegment {
                vaddr: *vaddr,
                words: words.clone(),
            })
            .collect(),
    );
    indirect_entries(&[], files, &code)
        .expect("the code has no jump table")
        .lost_targets
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_lost_gpr_that_falls_through_into_the_next_segment_stays_lost() {
    let lost = lost_r3().to_vec();
    let mut one = lost.clone();
    one.extend(mtctr_r3_bctr());
    let whole = lost_targets(&[(at(0), one)], &[pointer()]);
    assert!(!whole.is_empty());
    let split = lost_targets(
        &[(at(0), lost), (at(4), mtctr_r3_bctr().to_vec())],
        &[pointer()],
    );
    assert_eq!(split, whole);
}

/// The last word below 4 GiB.
const LAST_LOW_WORD: u64 = 0xFFFF_FFFC;

/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
#[test]
fn a_lost_gpr_that_wraps_from_the_last_low_word_to_0_stays_lost() {
    let start = LAST_LOW_WORD - 12;
    let bytes = start.to_be_bytes();
    let named = FileSegment {
        vaddr: 0x3_0000,
        bytes: &bytes,
    };
    let targets = lost_targets(
        &[(start, lost_r3().to_vec()), (0, mtctr_r3_bctr().to_vec())],
        &[named],
    );
    let unwrapped = lost_targets(
        &[(start, lost_r3().to_vec()), (8, mtctr_r3_bctr().to_vec())],
        &[named],
    );
    assert_eq!(unwrapped, BTreeSet::new());
    assert!(!targets.is_empty());
}
