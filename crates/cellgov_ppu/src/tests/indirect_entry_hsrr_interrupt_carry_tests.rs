use super::srr_carry_tests::{lost_r3, mtspr};
use super::tests::{pointer, word};
use super::*;
use cellgov_ps3_abi::hw::ppu_interrupt::VECTOR_SYSTEM_CALL;
use cellgov_ps3_abi::hw::ppu_supervisor::SPR_HSRR0;

/// [PPC-Book3 p:119 s:Appendix G] `hrfid` is an XL-form word with primary opcode 19 and extended opcode 274.
const HRFID: u32 = (19 << 26) | (274 << 1);

/// The lost targets of an image whose code is `words` at word 0, which
/// the file bytes name, and a handler at the System Call vector that runs
/// `hrfid` without a write of HSRR0.
fn lost_targets_with_handler(words: &[u32]) -> BTreeSet<u64> {
    let code = Code::new(vec![
        CodeSegment {
            vaddr: VECTOR_SYSTEM_CALL,
            words: vec![HRFID],
        },
        CodeSegment {
            vaddr: super::tests::at(0),
            words: words.to_vec(),
        },
    ]);
    indirect_entries(&[], &[pointer()], &code)
        .expect("the code has no jump table")
        .lost_targets
}

/// `mtspr HSRR0,r4` after `li r4,0x40`, then `blr`: a constant replaces
/// the lost HSRR0 before the path reaches a word that passes it on.
fn constant_hsrr0_then_blr() -> [u32; 3] {
    [
        word(PpuInstruction::Addi {
            rt: 4,
            ra: 0,
            imm: 0x40,
        }),
        mtspr(SPR_HSRR0, 4),
        word(PpuInstruction::Bclr {
            bo: 0b10100,
            bi: 0,
            link: false,
        }),
    ]
}

/// [PPC-Book3 p:73 s:5.5.13] A System Call interrupt sets SRR0 and SRR1 only; it leaves HSRR0 and HSRR1 unchanged.
/// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and takes the new MSR from HSRR1.
#[test]
fn an_hrfid_at_the_system_call_vector_after_a_lost_hsrr0_and_an_sc_is_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([mtspr(SPR_HSRR0, 3), word(PpuInstruction::Sc { lev: 0 })]);
    words.extend(constant_hsrr0_then_blr());
    assert_eq!(
        lost_targets_with_handler(&words),
        BTreeSet::from([VECTOR_SYSTEM_CALL])
    );
}

/// [PPC-Book3 p:72 s:5.5.11] A Decrementer interrupt occurs with MSR\[EE\] = 1 and sets SRR0 and SRR1.
#[test]
fn an_hrfid_at_a_vector_after_a_lost_hsrr0_that_an_interrupt_can_find_is_lost() {
    let mut words = lost_r3().to_vec();
    words.push(mtspr(SPR_HSRR0, 3));
    words.extend(constant_hsrr0_then_blr());
    assert_eq!(
        lost_targets_with_handler(&words),
        BTreeSet::from([VECTOR_SYSTEM_CALL])
    );
}

#[test]
fn an_hrfid_at_a_vector_with_no_lost_hsrr0_on_any_path_is_not_lost() {
    let mut words = lost_r3().to_vec();
    words.push(word(PpuInstruction::Sc { lev: 0 }));
    words.extend(constant_hsrr0_then_blr());
    assert_eq!(lost_targets_with_handler(&words), BTreeSet::new());
}
