//! Gated readers of a register word: the gated bits that the load keeps
//! follow the known 0 bits of the gate word.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);

/// The loaded word and the gate word of the test register file.
const WORD: u64 = SPAN.0 + 0x10;
const GATE: u64 = SPAN.0 + 0x14;

const READER: u64 = 0x8000_0000_0024_22E0;

/// The store that writes the reader's loaded word back.
const STORE: u64 = READER + 0x10;

fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem
}

/// A rule that refuses every store.
fn refuse(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

/// A rule that makes the stored word's own bits the new value of the
/// stored word.
fn own_as_value(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    _: DmaView<'_>,
) -> bool {
    words[index] = RegisterWord::known(store.own);
    true
}

#[test]
fn a_gated_reader_keeps_a_gated_bit_only_while_the_gate_bit_is_not_a_known_zero() {
    // (gate word, known bits of the loaded word, answered)
    let cases: &[(RegisterWord, u32, bool)] = &[
        (RegisterWord::UNKNOWN, 0x1, false),
        (RegisterWord::UNKNOWN, 0x3, true),
        (
            RegisterWord {
                value: 0,
                known: 0x1,
            },
            0x1,
            false,
        ),
        (
            RegisterWord {
                value: 0,
                known: 0x2,
            },
            0x1,
            true,
        ),
        (
            RegisterWord {
                value: 0,
                known: 0x2,
            },
            0x2,
            false,
        ),
        (RegisterWord::known(0x2), 0x1, false),
        (RegisterWord::known(0x2), 0x3, true),
    ];
    assert_eq!(cases.len(), 7);
    for &(gate, known, answered) in cases {
        let mut mem = memory();
        let word = RegisterWord { value: 0, known };
        mem.declare_registers(&[(WORD, word), (GATE, gate)], refuse)
            .unwrap();
        // Bit 0 is kept, and bit 1 is gated.
        mem.declare_register_reader_gated(WORD, READER, 0x1, None, (GATE, 0x2))
            .unwrap();
        assert_eq!(
            mem.register_read(WORD, READER).is_some(),
            answered,
            "{gate:?} {known:x}"
        );
    }
}

/// A bit that the reader both keeps and gates is kept, whatever the gate
/// word holds: the gate adds bits and never drops a kept one.
#[test]
fn a_gated_bit_that_the_reader_also_keeps_stays_kept_while_the_gate_bit_is_unknown() {
    // (known bits of the loaded word, answered)
    let cases: &[(u32, bool)] = &[(0x0, false), (0x1, true)];
    assert_eq!(cases.len(), 2);
    for &(known, answered) in cases {
        let mut mem = memory();
        let word = RegisterWord { value: 0, known };
        mem.declare_registers(&[(WORD, word), (GATE, RegisterWord::UNKNOWN)], refuse)
            .unwrap();
        mem.declare_register_reader_gated(WORD, READER, 0x1, None, (GATE, 0x1))
            .unwrap();
        assert_eq!(
            mem.register_read(WORD, READER).is_some(),
            answered,
            "{known:x}"
        );
    }
}

/// While the gate bit is a known 0, the load answers with the gated bit
/// unknown. So a store back of that bit as 0 is not the code's own.
#[test]
fn a_gated_reader_passes_back_its_gated_bits() {
    let mut mem = memory();
    let word = RegisterWord {
        value: 0,
        known: 0x1,
    };
    let gate = RegisterWord {
        value: 0,
        known: 0x2,
    };
    mem.declare_registers(&[(WORD, word), (GATE, gate)], own_as_value)
        .unwrap();
    let pass_back = RegisterPassBack {
        store: STORE,
        bits: u32::MAX,
    };
    mem.declare_register_reader_gated(WORD, READER, 0x1, Some(pass_back), (GATE, 0x2))
        .unwrap();
    assert!(mem.register_read(WORD, READER).is_some());
    let mut staging = StagingMemory::new();
    let range = ByteRange::new(GuestAddr::new(WORD), 4).unwrap();
    staging.stage(StagedWrite::new(range, &[0; 4]));
    staging.drain_into(&mut mem).unwrap();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(0x1)));
}

#[test]
fn a_gate_of_no_register_word_is_refused_as_no_register_word() {
    let mut mem = memory();
    mem.declare_registers(&[(WORD, RegisterWord::UNKNOWN)], refuse)
        .unwrap();
    assert_eq!(
        mem.declare_register_reader_gated(WORD, READER, 0, None, (GATE, 0x2)),
        Err(MemError::NoRegisterWord { real: GATE })
    );
    assert_eq!(mem.register_read(WORD, READER), None);
}
