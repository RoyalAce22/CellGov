//! An `mfspr` or `mtspr` of a reserved SPR with MSR\[PR\] = 0 and with
//! MSR\[PR\] = 1.

use cellgov_ps3_abi::hw::ppu_spr::{spr_read_class, spr_write_class, SprClass};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_HV, MSR_PR};

use super::exec_tests::{kernel_state, mfspr, mtspr, run};
use crate::exec::{ExecuteVerdict, PpuFault};
use crate::observation::PpuArchitecturalState;

const REFUSED: ExecuteVerdict = ExecuteVerdict::Fault(PpuFault::Unmodelled(
    "an SPR move of a reserved SPR with MSR[PR] = 0",
));

/// [OFW-4.93 lv2_kernel a:0x8000000000015118] The kernel's trace-record writer runs `mtspr 1020, r9`.
const KERNEL_MTSPR_1020: u32 = 0x7D3C_FBA6;

/// Every reserved-class move, as the word and its mnemonic.
fn reserved_moves() -> Vec<(u32, &'static str)> {
    let mut moves = Vec::new();
    for spr in 0..1024u16 {
        if spr_read_class(spr) == SprClass::Reserved {
            moves.push((mfspr(3, spr), "mfspr"));
        }
        if spr_write_class(spr) == SprClass::Reserved {
            moves.push((mtspr(spr, 3), "mtspr"));
        }
    }
    moves
}

#[test]
fn a_reserved_spr_move_with_pr_0_refuses_and_changes_nothing() {
    let mut moves = reserved_moves();
    assert_eq!(moves.len(), 1940);
    moves.push((KERNEL_MTSPR_1020, "mtspr"));
    for msr_hv in [0, MSR_HV] {
        let mut state = kernel_state();
        state.update_supervisor(|s| s.msr |= msr_hv);
        state.set_gpr(3, 0x1234_5678_9ABC_DEF0);
        state.set_gpr(9, 0x0FED_CBA9_8765_4321);
        let before = PpuArchitecturalState::capture(&state);
        let hash = state.state_hash();
        for (raw, _) in &moves {
            assert_eq!(run(&mut state, *raw), REFUSED, "0x{raw:08x}");
            assert_eq!(
                PpuArchitecturalState::capture(&state),
                before,
                "0x{raw:08x}"
            );
            assert_eq!(state.state_hash(), hash, "0x{raw:08x}");
        }
    }
}

/// [CBE-Handbook p:254 s:9.5.9] An mtspr or mfspr of a reserved SPR takes an illegal-instruction interrupt.
#[test]
fn a_reserved_spr_move_with_pr_1_takes_the_illegal_instruction_interrupt() {
    let moves = reserved_moves();
    assert_eq!(moves.len(), 1940);
    let mut state = kernel_state();
    state.update_supervisor(|s| s.msr |= MSR_PR);
    for (raw, mnemonic) in moves {
        assert_eq!(
            run(&mut state, raw),
            ExecuteVerdict::Fault(PpuFault::illegal(mnemonic)),
            "0x{raw:08x}"
        );
    }
}

/// [CBE-Handbook p:738 s:A.2.4.1] The PPE does not implement fre(.).
/// [CBE-Handbook p:739 s:A.2.4.1] Nor frsqrtes(.), and each such word takes an illegal-instruction exception.
/// [CBE-Handbook p:739 s:A.2.4.3] Nor eciwx, ecowx, tlbia, mtsr, mtsrin, mfsr and mfsrin, with the same exception.
/// [PPC-Book3 p:92 s:8.4] An lq with RT = RA invokes the illegal instruction error handler.
#[test]
fn every_other_ppe_illegal_word_with_pr_0_keeps_its_illegal_stop() {
    let x_form = |xo: u32| (31 << 26) | (3 << 21) | (4 << 16) | (5 << 11) | (xo << 1);
    let a_form = |primary: u32, xo_5: u32| (primary << 26) | (3 << 21) | (4 << 16) | (xo_5 << 1);
    let words = [
        (x_form(310), "eciwx"),
        (x_form(438), "ecowx"),
        (x_form(370), "tlbia"),
        (x_form(210), "mtsr"),
        (x_form(242), "mtsrin"),
        (x_form(595), "mfsr"),
        (x_form(659), "mfsrin"),
        (a_form(63, 24), "fre"),
        (a_form(59, 26), "frsqrtes"),
        ((56 << 26) | (3 << 21) | (3 << 16), "lq"),
    ];
    for msr_hv in [0, MSR_HV] {
        let mut state = kernel_state();
        state.update_supervisor(|s| s.msr |= msr_hv);
        for (raw, mnemonic) in words {
            assert_eq!(
                run(&mut state, raw),
                ExecuteVerdict::Fault(PpuFault::illegal(mnemonic)),
                "0x{raw:08x}"
            );
        }
    }
}
