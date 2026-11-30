use super::constants::{Constants, Value};
use super::lost::{LostGprs, Origins};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_NOP;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_IR, MSR_PR};

/// `mtspr spr,rs`.
///
/// [PPC-Book3 p:19 s:3.4] `mtspr` is primary opcode 31 with extended opcode 467, RS in bits 6:10 and the SPR number in bits 11:20 with its halves swapped.
fn mtspr(spr: u16, rs: u8) -> u32 {
    let spr = u32::from(spr);
    (31 << 26) | (u32::from(rs) << 21) | ((spr & 0x1F) << 16) | ((spr >> 5) << 11) | (467 << 1)
}

/// [PPC-Book3 p:119 s:Appendix G] `rfid` is an XL-form word with primary opcode 19 and extended opcode 18.
const RFID: u32 = (19 << 26) | (18 << 1);

/// The constants after `mtspr SRR0,r3; mtspr SRR1,r4`, with 0x3004 in r3,
/// `srr1` in r4, and the GPRs of the bits of `lost` marked as lost.
fn copied(srr1: u64, lost: u32) -> Constants {
    let mut constants = Constants::default();
    constants.gprs[3] = Some(Value::One(0x3004));
    constants.gprs[4] = Some(Value::One(srr1));
    let mut gprs = LostGprs::default();
    for gpr in (0..32u8).filter(|&gpr| lost & (1 << gpr) != 0) {
        gprs.set(gpr, Some(Origins::unnamed()));
    }
    constants.marks.lost_gprs = gprs;
    constants.step(0, mtspr(SPR_SRR0, 3));
    constants.step(4, mtspr(SPR_SRR1, 4));
    constants
}

/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\].
#[test]
fn a_real_mode_rfid_is_lost_only_with_a_lost_srr0_and_an_srr1_that_can_clear_ir() {
    let lost = |srr1, gprs, raw| copied(srr1, gprs).real_rfid_lost(raw).is_some();
    assert!(lost(0, 1 << 3, RFID));
    assert!(lost(MSR_IR, (1 << 3) | (1 << 4), RFID));
    assert!(!lost(MSR_IR, 1 << 3, RFID));
    assert!(!lost(MSR_PR, 1 << 3, RFID));
    assert!(!lost(0, 0, RFID));
    assert!(!lost(0, 1 << 4, RFID));
    assert!(!lost(0, 1 << 3, PPC_NOP));
}
