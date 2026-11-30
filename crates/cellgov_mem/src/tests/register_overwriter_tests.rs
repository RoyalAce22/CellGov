//! Register overwriters: a writer may set bits itself that a reader's
//! store passes back.

use super::*;
use crate::{PageSize, Region};

const SPAN: (u64, u64) = (0x240_0301_0000, 0x1_0000);

const WORD: u64 = SPAN.0 + 0x4;

/// The reader whose store writes bits 31:6 of the word back.
const READER: u64 = 0x8000_0000_0024_A824;
const PASS_BACK: u64 = 0x8000_0000_0024_A830;
const PASSED: u32 = 0xFFFF_FFC0;

/// The writer that stores a whole word of the code's own.
const OVERWRITER: u64 = 0x8000_0000_0024_A83C;

/// A rule that keeps the state of each bit that the store does not own.
fn keep_passed(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    _: DmaView<'_>,
) -> bool {
    let word = words[index];
    words[index] = RegisterWord {
        value: (word.value & !store.own) | (store.value & store.own),
        known: (word.known & !store.own) | store.own,
    };
    true
}

fn declared(overwrites: u32) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers(&[(WORD, RegisterWord::UNKNOWN)], keep_passed)
        .unwrap();
    let pass_back = RegisterPassBack {
        store: PASS_BACK,
        bits: PASSED,
    };
    mem.declare_register_reader(WORD, READER, 0, Some(pass_back))
        .unwrap();
    mem.declare_register_writer(WORD, PASS_BACK).unwrap();
    mem.declare_register_overwriter(WORD, OVERWRITER, overwrites)
        .unwrap();
    mem
}

#[test]
fn an_overwriter_takes_a_zero_store_over_the_passed_back_bits_it_overwrites() {
    // (overwrite bits, accepted)
    let cases: &[(u32, bool)] = &[(PASSED, true), (0xFFFF_FB00, false), (0, false)];
    assert_eq!(cases.len(), 3);
    for &(overwrites, accepted) in cases {
        let mem = declared(overwrites);
        assert_eq!(
            mem.register_store_accepted(WORD, 0, OVERWRITER),
            accepted,
            "{overwrites:x}"
        );
    }
}

#[test]
fn overwrite_bits_widen_no_other_writer() {
    let mut mem = declared(PASSED);
    mem.declare_register_writer(WORD, OVERWRITER + 4).unwrap();
    // (store instruction, accepted)
    let cases: &[(u64, bool)] = &[
        (PASS_BACK, true),
        (OVERWRITER, true),
        (OVERWRITER + 4, false),
        (OVERWRITER + 8, false),
    ];
    assert_eq!(cases.len(), 4);
    for &(store, accepted) in cases {
        assert_eq!(
            mem.register_store_accepted(WORD, 0, store),
            accepted,
            "{store:x}"
        );
    }
}

#[test]
fn an_overwriter_declaration_refuses_a_repeated_store() {
    let mut mem = declared(PASSED);
    assert_eq!(
        mem.declare_register_overwriter(WORD, OVERWRITER, 0),
        Err(MemError::RegisterWriterRepeated {
            real: WORD,
            store: OVERWRITER,
        })
    );
    assert_eq!(
        mem.declare_register_writer(WORD, PASS_BACK),
        Err(MemError::RegisterWriterRepeated {
            real: WORD,
            store: PASS_BACK,
        })
    );
}
