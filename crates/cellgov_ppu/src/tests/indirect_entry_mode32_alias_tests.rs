use super::srr_carry_tests::mtspr;
use super::tests::{at, pointer, word};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_NOP;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_IR;

/// [PPC-Book3 p:119 s:Appendix G] `rfid` is an XL-form word with primary opcode 19 and extended opcode 18.
const RFID: u32 = (19 << 26) | (18 << 1);

/// The real address where the `rfid` of the test puts control. No segment
/// holds it.
const REAL: u64 = 0x20_0000;

/// The address of the word that holds [`REAL`] as its real address, with
/// EA bit 0 at 1.
const ALIAS: u64 = 0x8000_0000_0000_0000 | REAL;

/// The 32-bit mode switches of an image with the code `rfid` at word 0,
/// which a code pointer names, and a word at [`ALIAS`].
///
/// The `rfid` puts the address [`REAL`] in SRR0 and 0 in SRR1.
fn mode32_switches(srr1_ir: bool) -> BTreeSet<u64> {
    let srr1 = if srr1_ir {
        word(PpuInstruction::Ori {
            ra: 4,
            rs: 4,
            imm: u16::try_from(MSR_IR).expect("a low MSR bit"),
        })
    } else {
        PPC_NOP
    };
    let words = vec![
        word(PpuInstruction::Addis {
            rt: 3,
            ra: 0,
            imm: i16::try_from(REAL >> 16).expect("a low address"),
        }),
        word(PpuInstruction::Addi {
            rt: 4,
            ra: 0,
            imm: 0,
        }),
        srr1,
        mtspr(SPR_SRR0, 3),
        mtspr(SPR_SRR1, 4),
        RFID,
    ];
    let code = Code::new(vec![
        CodeSegment {
            vaddr: at(0),
            words,
        },
        CodeSegment {
            vaddr: ALIAS,
            words: vec![PPC_NOP],
        },
    ]);
    indirect_entries(&[], &[pointer()], &code)
        .expect("the code has no jump table")
        .mode32_switches
}

/// The `rfid` clears MSR\[IR\] and MSR\[SF\], so the next fetch is the
/// real address [`REAL`]. No segment holds [`REAL`]. A segment holds the word
/// at the real address of [`REAL`] with EA bit 0 at 1, so that word runs
/// in 32-bit mode.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\], places the OR of SRR1 bits 0 and 1 into MSR\[SF\], and fetches the next instruction from SRR0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn an_rfid_that_clears_ir_and_sf_enters_the_words_at_the_real_address_of_its_target() {
    assert_eq!(mode32_switches(false), BTreeSet::from([ALIAS]));
}

/// With MSR\[IR\] at 1 in SRR1, the `rfid` fetches the translated address
/// [`REAL`]. No segment holds [`REAL`], so no word of the code is entered.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\], places the OR of SRR1 bits 0 and 1 into MSR\[SF\], and fetches the next instruction from SRR0.
#[test]
fn an_rfid_that_keeps_ir_set_at_an_unheld_low_address_enters_no_word() {
    assert_eq!(mode32_switches(true), BTreeSet::new());
}
