use super::srr_carry_tests::{lost_r3, mtspr};
use super::tests::{pointer, word};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_NOP;
use cellgov_ps3_abi::hw::ppu_interrupt::VECTOR_HYPERVISOR_DECREMENTER;
use cellgov_ps3_abi::hw::ppu_supervisor::SPR_SRR0;

/// [PPC-Book3 p:119 s:Appendix G] `rfid` is an XL-form word with primary opcode 19 and extended opcode 18.
const RFID: u32 = (19 << 26) | (18 << 1);

/// The lost targets of an image whose code is `words` at word 0, which
/// the file bytes name, and a handler at the Hypervisor Decrementer vector
/// that runs `rfid` without a write of SRR0.
fn lost_targets_with_handler(words: &[u32]) -> BTreeSet<u64> {
    let code = Code::new(vec![
        CodeSegment {
            vaddr: VECTOR_HYPERVISOR_DECREMENTER,
            words: vec![RFID],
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

/// `mtspr SRR0,r4` after `li r4,0x40`, then `blr`: a constant replaces
/// the lost SRR0 before the path reaches a word that passes it on.
fn constant_srr0_then_blr() -> [u32; 3] {
    [
        word(PpuInstruction::Addi {
            rt: 4,
            ra: 0,
            imm: 0x40,
        }),
        mtspr(SPR_SRR0, 4),
        word(PpuInstruction::Bclr {
            bo: 0b10100,
            bi: 0,
            link: false,
        }),
    ]
}

/// [PPC-Book3 p:72 s:5.5.12] A Hypervisor Decrementer interrupt sets HSRR0.
/// [PPC-Book3 p:73 s:5.5.12] A Hypervisor Decrementer interrupt sets HSRR1.
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
#[test]
fn an_rfid_at_the_hypervisor_decrementer_vector_after_a_lost_srr0_is_lost() {
    let mut words = lost_r3().to_vec();
    words.push(mtspr(SPR_SRR0, 3));
    words.extend(constant_srr0_then_blr());
    assert_eq!(
        lost_targets_with_handler(&words),
        BTreeSet::from([VECTOR_HYPERVISOR_DECREMENTER])
    );
}

#[test]
fn an_rfid_at_the_hypervisor_decrementer_vector_with_no_lost_srr0_is_not_lost() {
    let mut words = lost_r3().to_vec();
    words.extend(constant_srr0_then_blr());
    assert_eq!(lost_targets_with_handler(&words), BTreeSet::new());
}

/// The `sc` carries the lost SRR0 to the words that its routine returns
/// to and enters. A join word after a constant replaced SRR0 on both of
/// its paths is neither, so its `rfid` is not lost, and only the
/// vector's is.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 011at branches if the CR bit is 1 and does not decrement CTR.
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
#[test]
fn an_rfid_at_a_join_word_after_a_constant_replaced_a_lost_srr0_is_not_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([mtspr(SPR_SRR0, 3), word(PpuInstruction::Sc { lev: 0 })]);
    words.extend([
        word(PpuInstruction::Addi {
            rt: 4,
            ra: 0,
            imm: 0x40,
        }),
        mtspr(SPR_SRR0, 4),
        word(PpuInstruction::Bc {
            bo: 0b01100,
            bi: 0,
            offset: 8,
            aa: false,
            link: false,
        }),
        PPC_NOP,
        RFID,
    ]);
    assert_eq!(
        lost_targets_with_handler(&words),
        BTreeSet::from([VECTOR_HYPERVISOR_DECREMENTER])
    );
}
