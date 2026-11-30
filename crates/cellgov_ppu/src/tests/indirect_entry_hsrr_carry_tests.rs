use super::srr_carry_tests::{b, bctr, lost_r3, lost_targets, mfspr, mtspr};
use super::tests::{at, word};
use super::*;
use cellgov_ps3_abi::hw::ppu_supervisor::{SPR_HSRR0, SPR_HSRR1};

/// [PPC-Book3 p:119 s:Appendix G] `hrfid` is an XL-form word with primary opcode 19 and extended opcode 274.
const HRFID: u32 = (19 << 26) | (274 << 1);

/// The caller writes a lost HSRR0 and calls a routine whose `hrfid`
/// fetches from it.
///
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
/// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and takes the new MSR from HSRR1.
#[test]
fn an_hrfid_in_a_routine_that_a_call_reaches_after_a_lost_hsrr0_write_is_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([mtspr(SPR_HSRR0, 3), b(2, true), b(0, false), HRFID]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(7)]));
}

/// The `bctr` takes the lost HSRR0 to the stub, whose `hrfid` then
/// fetches from it.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00 and alters only CTR and LR.
/// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and takes the new MSR from HSRR1.
#[test]
fn an_hrfid_that_a_bctr_reaches_after_a_lost_hsrr0_write_is_lost() {
    let mut words = lost_r3().to_vec();
    let stub = at(9);
    words.extend([
        mtspr(SPR_HSRR0, 3),
        word(PpuInstruction::Addis {
            rt: 5,
            ra: 0,
            imm: i16::try_from(stub >> 16).expect("a low address"),
        }),
        word(PpuInstruction::Ori {
            ra: 5,
            rs: 5,
            imm: u16::try_from(stub & 0xFFFF).expect("16 bits"),
        }),
        word(PpuInstruction::Mtctr { rs: 5 }),
        bctr(),
        HRFID,
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::from([stub]));
}

/// The caller writes a lost HSRR1 and calls a routine that copies HSRR1
/// into CTR and runs `bctr`.
///
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
/// [PPC-Book3 p:21 s:3.4] `mfspr` places the SPR that its SPR field names into RT.
#[test]
fn a_bctr_in_a_routine_of_a_copy_of_a_lost_hsrr1_that_the_caller_wrote_is_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([
        mtspr(SPR_HSRR1, 3),
        b(2, true),
        b(0, false),
        mfspr(5, SPR_HSRR1),
        word(PpuInstruction::Mtctr { rs: 5 }),
        bctr(),
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(9)]));
}

/// The caller writes a lost HSRR0 and calls a routine that copies HSRR0
/// into CTR and runs `bctr`.
///
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
/// [PPC-Book3 p:21 s:3.4] `mfspr` places the SPR that its SPR field names into RT.
#[test]
fn a_bctr_in_a_routine_of_a_copy_of_a_lost_hsrr0_that_the_caller_wrote_is_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([
        mtspr(SPR_HSRR0, 3),
        b(2, true),
        b(0, false),
        mfspr(5, SPR_HSRR0),
        word(PpuInstruction::Mtctr { rs: 5 }),
        bctr(),
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(9)]));
}

/// The caller writes a lost HSRR0, then a constant into HSRR0, and calls
/// a routine whose `hrfid` fetches from HSRR0. The constant replaces the
/// lost value, so no mark rides the call.
///
/// [PPC-Book3 p:19 s:3.4] `mtspr` copies RS into the SPR that its SPR field names.
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
#[test]
fn an_hrfid_in_a_routine_that_a_call_reaches_after_a_constant_replaces_a_lost_hsrr0_is_not_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([
        mtspr(SPR_HSRR0, 3),
        word(PpuInstruction::Addi {
            rt: 4,
            ra: 0,
            imm: 0x40,
        }),
        mtspr(SPR_HSRR0, 4),
        b(2, true),
        b(0, false),
        HRFID,
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::new());
}

/// The caller writes a lost HSRR0, runs an `sc`, and calls a routine
/// whose `hrfid` fetches from HSRR0. The `sc` sets SRR0 and SRR1 and
/// leaves HSRR0 as it was.
///
/// [PPC-Book3 p:73 s:5.5.13] A System Call interrupt sets SRR0 and SRR1.
/// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and takes the new MSR from HSRR1.
#[test]
fn an_hrfid_in_a_routine_that_a_call_reaches_after_a_lost_hsrr0_write_and_an_sc_is_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([
        mtspr(SPR_HSRR0, 3),
        word(PpuInstruction::Sc { lev: 0 }),
        b(2, true),
        b(0, false),
        HRFID,
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(8)]));
}
