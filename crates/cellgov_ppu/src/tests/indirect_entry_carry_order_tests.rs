use super::srr_carry_tests::{b, lost_r3, lost_targets, mtspr};
use super::tests::{at, word};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_NOP;

/// [PPC-Book3 p:119 s:Appendix G] `rfid` is an XL-form word with primary opcode 19 and extended opcode 18.
const RFID: u32 = (19 << 26) | (18 << 1);

/// The routine at words 1 to 3 falls from its first word into a join word
/// and then into an `rfid`. The caller, at words 4 to 9, writes a lost SRR0
/// and calls the routine. The entry at word 0 branches to the join word.
///
/// The flow steps the routine before the caller, because it starts at a
/// lower address. The lost SRR0 reaches the carried marks only when the
/// flow steps the caller. So the join word gets the mark only on the second
/// run of the flow over the starts, and the `rfid` that follows the join
/// word fetches from a lost SRR0 only then.
///
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
#[test]
fn an_rfid_behind_a_join_word_of_a_called_routine_is_lost_after_the_caller_writes_a_lost_srr0() {
    let mut words = vec![b(2, false), PPC_NOP, mtspr(SPR_SRR1, 4), RFID];
    words.extend(lost_r3());
    words.extend([mtspr(SPR_SRR0, 3), b(-8, true)]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(3)]));
}

/// The call is a `bc` with BO = 12 that links. It calls the routine at
/// word 7 only when CR bit 2 is set, and it returns to the next word. A lost SRR0 that the caller wrote rides the call into the
/// routine, whose `rfid` then fetches from it.
///
/// [PPC-Book1 p:24 s:2.4] A `bc` with LK = 1 sets LR to CIA + 4 and reaches CIA + EXTS(displacement) when it branches.
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
#[test]
fn an_rfid_in_a_routine_that_a_conditional_call_reaches_after_a_lost_srr0_write_is_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([
        mtspr(SPR_SRR0, 3),
        word(PpuInstruction::Bc {
            bo: 0b01100,
            bi: 2,
            offset: 8,
            aa: false,
            link: true,
        }),
        b(0, false),
        mtspr(SPR_SRR1, 4),
        RFID,
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(8)]));
}
