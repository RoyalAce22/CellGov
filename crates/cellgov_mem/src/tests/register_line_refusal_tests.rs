//! The refusal of a register file whose line no lowest word can name.

use super::*;
use crate::{PageSize, Region};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);

fn keep(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    true
}

fn low(_: &[RegisterWord]) -> Line {
    Line::Low
}

fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem
}

#[test]
fn a_line_on_a_file_with_no_word_is_refused_and_declares_nothing() {
    let mut mem = memory();
    let before = mem.content_hash();
    for record in [0, 3] {
        assert_eq!(
            mem.declare_registers_with_line(&[], record, keep, None, low),
            Err(MemError::RegisterLineWithoutWords)
        );
    }
    assert_eq!(mem.register_lines(), Vec::new());
    assert_eq!(mem.content_hash(), before);
    let word = [(SPAN.0, RegisterWord::UNKNOWN)];
    mem.declare_registers_with_line(&word, 0, keep, None, low)
        .unwrap();
    assert_eq!(mem.register_lines(), vec![(SPAN.0, Line::Low)]);
}
