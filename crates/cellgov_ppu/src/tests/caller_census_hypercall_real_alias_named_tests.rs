use super::hypercall_ctr_decrement_tests::{window as plain_window, VECTOR};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, pointers, word, Segment};
use super::hypercall_real_mode_switch_tests::{flip_ir, mtspr, window, OUTSIDE, PAST, RFID, SC};
use super::hypercall_tests::KERNEL;
use super::*;
use cellgov_ps3_abi::hw::ppu_supervisor::{SPR_SRR0, SPR_SRR1};

/// A word that runs in virtual mode unless a switch that the scan does
/// not know puts control into real mode.
const VIRTUAL: u64 = KERNEL + 0x6000;

/// The real address of the plain window's `nop`.
const NOP_REAL: u64 = 0x3004;

/// A data segment that holds the doubleword `address`, a real address
/// that no segment holds at that address.
fn doubleword(address: u64) -> Segment {
    data_bytes(KERNEL + 0x2_0000, address.to_be_bytes().to_vec())
}

fn ld(rt: u8, ra: u8) -> u32 {
    word(PpuInstruction::Ld { rt, ra, imm: 0 })
}

fn loaded_bctr(at: u64) -> Segment {
    code(
        at,
        &[
            ld(3, 4),
            word(PpuInstruction::Mtctr { rs: 3 }),
            word(PpuInstruction::Bcctr {
                bo: 0b10100,
                bi: 0,
                link: false,
            }),
        ],
    )
}

/// The `xori` gives SRR1 an IR that the census does not take from
/// storage, so the `rfid` is no context restore.
fn unbounded_rfid() -> Segment {
    code(
        OUTSIDE,
        &[
            ld(3, 1),
            ld(4, 1),
            flip_ir(4),
            mtspr(SPR_SRR0, 3),
            mtspr(SPR_SRR1, 4),
            RFID,
        ],
    )
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_real_mode_bctr_enters_the_word_at_the_real_address_of_a_doubleword_no_segment_holds() {
    // The loaded address enters the word past `blr`, which supplies r11 = 76.
    let segments = [loaded_bctr(VECTOR), window(76), doubleword(u64::from(PAST))];
    assert_eq!(ordinals(0, &segments), [(SC, None)]);
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn under_an_unbounded_rfid_a_bctr_enters_the_word_at_the_real_address_of_a_doubleword() {
    // The code pointers name both stubs. The `rfid` makes real-mode entry
    // possible for the otherwise virtual `bctr`.
    let without = [
        loaded_bctr(VIRTUAL),
        unbounded_rfid(),
        plain_window(&[]),
        pointers(&[VIRTUAL, OUTSIDE]),
    ];
    assert_eq!(ordinals(0, &without), [(SC, Some(75))]);
    let segments = [
        loaded_bctr(VIRTUAL),
        unbounded_rfid(),
        plain_window(&[]),
        doubleword(NOP_REAL),
        pointers(&[VIRTUAL, OUTSIDE]),
    ];
    assert_eq!(ordinals(0, &segments), [(SC, None)]);
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_virtual_mode_bctr_leaves_the_word_at_the_real_address_of_a_doubleword_unentered() {
    let segments = [
        loaded_bctr(VIRTUAL),
        plain_window(&[]),
        doubleword(NOP_REAL),
        pointers(&[VIRTUAL]),
    ];
    assert_eq!(ordinals(0, &segments), [(SC, Some(75))]);
}
