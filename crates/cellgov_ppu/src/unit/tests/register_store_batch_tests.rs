use super::*;

/// `oris r7,r0,0xC000`: r7 gets the segment's EA, as r0 holds 0.
const ORIS_R7: u32 = (25 << 26) | (7 << 16) | 0xC000;
/// `stw r6,0x800(r7)`: a store to the code page.
const STW_PLAIN: u32 = (36 << 26) | (6 << 21) | (7 << 16) | 0x800;

/// The writes of `effects` to the code page at offset 0x800.
fn plain_writes(effects: &[Effect]) -> Vec<(u64, Vec<u8>)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::SharedWriteIntent { range, bytes, .. }
                if range.start().raw() == CODE_RA + 0x800 =>
            {
                Some((range.start().raw(), bytes.bytes().to_vec()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_register_store_after_a_buffered_store_ends_the_batch_ahead_of_it() {
    let mem = memory(&[ORIS_R7, STW_PLAIN, STW], RegisterWord::UNKNOWN);
    let (r, unit, effects) = run(&mem, 3, 0x5A);
    assert_eq!(r.fault, None);
    assert_eq!(unit.state().pc, SEGMENT + 8);
    assert_eq!(
        plain_writes(&effects),
        [(CODE_RA + 0x800, vec![0, 0, 0, 0x5A])]
    );
    assert_eq!(writes(&effects), []);
}

#[test]
fn a_register_store_with_no_buffered_store_is_taken_in_its_batch() {
    let mem = memory(&[ORIS_R7, STW], RegisterWord::UNKNOWN);
    let (r, unit, effects) = run(&mem, 2, 0x5A);
    assert_eq!(r.fault, None);
    assert_eq!(unit.state().pc, SEGMENT + 8);
    assert_eq!(writes(&effects), [(SPAN + OFFSET, vec![0, 0, 0, 0x5A])]);
}
