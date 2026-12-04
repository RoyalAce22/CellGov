use super::*;

/// An instruction that falls through and branches nowhere.
fn plain() -> Option<PpuInstruction> {
    Some(PpuInstruction::Or {
        ra: 29,
        rs: 3,
        rb: 3,
        rc: false,
    })
}

/// A `blr`: an unconditional branch to the link register.
fn blr() -> Option<PpuInstruction> {
    Some(PpuInstruction::Bclr {
        bo: 20,
        bi: 0,
        link: false,
    })
}

fn branch(offset: i32, aa: bool, link: bool) -> Option<PpuInstruction> {
    Some(PpuInstruction::B { offset, aa, link })
}

fn branch_conditional(bo: u8, offset: i16, link: bool) -> Option<PpuInstruction> {
    Some(PpuInstruction::Bc {
        bo,
        bi: 2,
        offset,
        aa: false,
        link,
    })
}

#[test]
fn conditional_indirect_branch_reaches_its_fallthrough() {
    let decoded = vec![
        Some(PpuInstruction::Bcctr {
            bo: 12,
            bi: 2,
            link: false,
        }),
        plain(),
    ];
    assert_eq!(reachable(&decoded, 0x1000), vec![true, true]);
}

#[test]
fn an_unconditional_indirect_branch_ends_its_path() {
    let bctr = Some(PpuInstruction::Bcctr {
        bo: 20,
        bi: 0,
        link: false,
    });
    assert_eq!(reachable(&[blr(), plain()], 0x1000), vec![true, false]);
    assert_eq!(reachable(&[bctr, plain()], 0x1000), vec![true, false]);
}

#[test]
fn a_linking_indirect_branch_reaches_its_return_site() {
    let blrl = Some(PpuInstruction::Bclr {
        bo: 20,
        bi: 0,
        link: true,
    });
    assert_eq!(
        reachable(&[blrl, blr(), plain()], 0x1000),
        vec![true, true, false]
    );
}

#[test]
fn an_unconditional_branch_reaches_its_target_and_not_its_fallthrough() {
    let decoded = vec![branch(8, false, false), plain(), plain()];
    assert_eq!(reachable(&decoded, 0x1000), vec![true, false, true]);
}

#[test]
fn a_linking_branch_reaches_its_return_site_and_not_its_target() {
    let decoded = vec![branch(12, false, true), blr(), plain(), plain()];
    assert_eq!(reachable(&decoded, 0x1000), vec![true, true, false, false]);
}

#[test]
fn an_absolute_branch_reaches_the_word_at_its_displacement() {
    let decoded = vec![branch(0x1008, true, false), plain(), plain()];
    assert_eq!(reachable(&decoded, 0x1000), vec![true, false, true]);
}

#[test]
fn a_branch_target_outside_the_words_ends_that_path() {
    let past_the_end = vec![branch(0x100, false, false), plain()];
    assert_eq!(reachable(&past_the_end, 0x1000), vec![true, false]);
    let before_the_base = vec![branch(-8, false, false), plain()];
    assert_eq!(reachable(&before_the_base, 0x1000), vec![true, false]);
    let misaligned = vec![branch(6, false, false), plain(), plain()];
    assert_eq!(reachable(&misaligned, 0x1000), vec![true, false, false]);
}

#[test]
fn a_conditional_branch_reaches_its_target_and_its_fallthrough() {
    let decoded = vec![branch_conditional(12, 12, false), blr(), plain(), plain()];
    assert_eq!(reachable(&decoded, 0x1000), vec![true, true, false, true]);
}

#[test]
fn an_unconditional_conditional_form_branch_reaches_only_its_target() {
    let decoded = vec![branch_conditional(20, 8, false), plain(), plain()];
    assert_eq!(reachable(&decoded, 0x1000), vec![true, false, true]);
}

#[test]
fn a_linking_conditional_branch_reaches_its_return_site_and_not_its_target() {
    let decoded = vec![branch_conditional(12, 12, true), blr(), plain(), plain()];
    assert_eq!(reachable(&decoded, 0x1000), vec![true, true, false, false]);
}

#[test]
fn a_backward_branch_ends_the_walk_at_a_word_it_reached_before() {
    let decoded = vec![plain(), branch(-4, false, false), plain()];
    assert_eq!(reachable(&decoded, 0x1000), vec![true, true, false]);
}

#[test]
fn a_word_that_does_not_decode_falls_through() {
    assert_eq!(reachable(&[None, plain()], 0x1000), vec![true, true]);
}

#[test]
fn no_words_reach_nothing() {
    assert_eq!(reachable(&[], 0x1000), Vec::<bool>::new());
}

#[test]
fn decoding_words_keeps_a_word_that_does_not_decode_as_none() {
    let words = [0x7c7e_1b78, 0x0000_0000];
    assert_eq!(decode_words(&words), vec![plain_r30(), None]);
}

/// The instruction that `or r30, r3, r3` decodes to.
fn plain_r30() -> Option<PpuInstruction> {
    Some(PpuInstruction::Or {
        ra: 30,
        rs: 3,
        rb: 3,
        rc: false,
    })
}

#[test]
fn decoding_a_function_reads_the_words_of_its_executable_segment() {
    let mut elf = vec![0u8; 0x10];
    elf.extend_from_slice(&0x7c7e_1b78u32.to_be_bytes());
    elf.extend_from_slice(&0u32.to_be_bytes());
    let segments = [LoadSegment {
        index: 0,
        file_offset: 0x10,
        vaddr: 0x1_0000,
        filesz: 8,
        memsz: 8,
        executable: true,
        writable: false,
        readable: true,
    }];
    assert_eq!(
        decode_function(&elf, &segments, 0x1_0000),
        Some(vec![plain_r30(), None])
    );
    assert_eq!(decode_function(&elf, &segments, 0x1_0004), Some(vec![None]));
    assert_eq!(decode_function(&elf, &segments, 0x2_0000), None);
}
