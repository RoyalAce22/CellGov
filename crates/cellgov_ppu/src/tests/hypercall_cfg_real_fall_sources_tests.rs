use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_NOP;

/// The kernel form of a real address: EA bit 0 set.
const KERNEL: u64 = 0x8000_0000_0000_0000;

/// The word at the real address 0x100 that the other tests run in real
/// mode.
const FROM: u64 = 0x100;

/// `rfid`.
///
/// [PPC-Book3 p:119 s:Appendix G] `rfid` is primary opcode 19 with extended opcode 18.
const RFID: u32 = (19 << 26) | (18 << 1);

/// `mtmsr r3` with L = 0.
///
/// [PPC-Book3 p:91 s:8.3] `mtmsr` is primary opcode 31 with extended opcode 146, RS in bits 6:10 and L in bit 15.
const MTMSR_R3: u32 = (31 << 26) | (3 << 21) | (146 << 1);

/// `b` to itself.
///
/// [PPC-Book1 p:24 s:2.4] `b` is primary opcode 18 with LI in bits 6:29, AA in bit 30 and LK in bit 31.
const B_SELF: u32 = 18 << 26;

/// The sources of the code that holds `word` at [`FROM`] and a `nop` at
/// the kernel form of the next real address, for the words of `bound`.
fn sources(word: u32, bound: &IndirectBound) -> BTreeMap<u64, BTreeSet<u64>> {
    let code = Code::new(vec![
        CodeSegment {
            vaddr: FROM,
            words: vec![word],
        },
        CodeSegment {
            vaddr: KERNEL | (FROM + 4),
            words: vec![PPC_NOP],
        },
    ]);
    real_fall_sources(&code, &RealMode::Every, bound)
}

/// The sources in which the word at [`FROM`] falls through to the kernel
/// form of the next real address.
fn fall_through() -> BTreeMap<u64, BTreeSet<u64>> {
    BTreeMap::from([(KERNEL | (FROM + 4), BTreeSet::from([FROM]))])
}

/// A `nop` in real mode falls through to the real address 0x104, which
/// the kernel form holds.
///
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_real_mode_word_that_falls_through_is_a_source_of_the_other_form_of_the_next_word() {
    assert_eq!(sources(PPC_NOP, &IndirectBound::default()), fall_through());
}

/// A `b` to itself does not fall through, so it is no source.
///
/// [PPC-Book1 p:24 s:2.4] `b` sets NIA to its target in all cases, so no path falls through it.
#[test]
fn a_real_mode_branch_to_itself_is_no_source_of_the_next_word() {
    assert_eq!(sources(B_SELF, &IndirectBound::default()), BTreeMap::new());
}

/// An `rfid` ends real mode and does not fall through.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches from 32 zeros || SRR0 32:61 || 0b00 when SF = 0 in the new MSR.
#[test]
fn a_real_mode_rfid_is_no_source_of_the_next_word() {
    assert_eq!(sources(RFID, &IndirectBound::default()), BTreeMap::new());
}

/// A word that the bound gives as one that turns translation on ends real
/// mode, so the word after it does not run in real mode.
///
/// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] from RS and does not alter the high-order 32 bits of the MSR.
#[test]
fn a_real_mode_word_that_turns_translation_on_is_no_source_of_the_next_word() {
    let bound = IndirectBound {
        translation_on: BTreeSet::from([FROM]),
        ..IndirectBound::default()
    };
    assert_eq!(sources(MTMSR_R3, &bound), BTreeMap::new());
    assert_eq!(sources(MTMSR_R3, &IndirectBound::default()), fall_through());
}
