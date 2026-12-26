//! An `mfspr` or `mtspr` of the hypervisor class in supervisor state and
//! in hypervisor state.

use cellgov_ps3_abi::hw::ppu_spr::{spr_read_class, spr_write_class, SprClass};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_HV, SPR_DABR, SPR_DABRX};

use super::exec_tests::{kernel_state, mfspr, mtspr, run};
use super::DataBreakpoint;
use crate::exec::{ExecuteVerdict, PpuFault};
use crate::instruction::PpuInstructionKind;
use crate::observation::PpuArchitecturalState;

fn hypervisor_moves() -> Vec<(u32, &'static str)> {
    let mut moves = Vec::new();
    for spr in 0..1024u16 {
        if spr_read_class(spr) == SprClass::Hypervisor {
            moves.push((mfspr(3, spr), "mfspr"));
        }
        if spr_write_class(spr) == SprClass::Hypervisor {
            moves.push((mtspr(spr, 3), "mtspr"));
        }
    }
    moves
}

fn unmodelled(mnemonic: &'static str) -> ExecuteVerdict {
    ExecuteVerdict::Fault(PpuFault::UnimplementedInstruction {
        kind: PpuInstructionKind::PpePrivileged,
        mnemonic,
    })
}

/// [CBE-Handbook p:254 s:9.5.9] In supervisor state the PPE takes a privileged-instruction interrupt for an access to a hypervisor SPR.
#[test]
fn a_supervisor_state_hypervisor_spr_move_refuses_as_privileged_and_changes_nothing() {
    let moves = hypervisor_moves();
    assert_eq!(moves.len(), 34);
    let mut state = kernel_state();
    state.set_gpr(3, 0x1234_5678_9ABC_DEF0);
    let before = PpuArchitecturalState::capture(&state);
    let hash = state.state_hash();
    for (raw, mnemonic) in moves {
        assert_eq!(
            run(&mut state, raw),
            ExecuteVerdict::Fault(PpuFault::privileged(mnemonic)),
            "0x{raw:08x}"
        );
        assert_eq!(
            PpuArchitecturalState::capture(&state),
            before,
            "0x{raw:08x}"
        );
        assert_eq!(state.state_hash(), hash, "0x{raw:08x}");
    }
}

/// [PPC-Book3 p:7 s:1.7.5] Hypervisor state permits access to hypervisor resources.
#[test]
fn a_hypervisor_state_hypervisor_spr_move_is_not_refused() {
    // The PPU models no hypervisor SPR, so each move stops as unmodelled.
    let moves = hypervisor_moves();
    assert_eq!(moves.len(), 34);
    let mut state = kernel_state();
    state.update_supervisor(|s| s.msr |= MSR_HV);
    for (raw, mnemonic) in moves {
        assert_eq!(run(&mut state, raw), unmodelled(mnemonic), "0x{raw:08x}");
    }
}

/// [PPC-Book3 p:21 s:3.4.2] Figure 18 marks the reads of SDR1, PURR, HDEC, DABR and DABRX "yes", the plain privileged class.
/// [CBE-Handbook p:341 s:11.2.4.7] Only the hypervisor can access the DABR and the DABRX.
#[test]
fn a_read_of_an_spr_only_hypervisor_state_writes_takes_no_privileged_interrupt() {
    // The low bits of the DABR value are BT and DR; the DABRX value is PRO.
    let set = DataBreakpoint {
        dabr: 0x8000_0000_1234_5675,
        dabrx: 1,
    };
    let unset = DataBreakpoint::default();
    let stop = |what| Err(ExecuteVerdict::Fault(PpuFault::Unmodelled(what)));
    let never_set = "an mfspr of a DABR or DABRX that the hypervisor never set";
    let supervisor = "an mfspr of the DABR or DABRX in supervisor state";
    let reads = [
        (25, 0, set, Err(unmodelled("mfspr"))),
        (309, 0, set, Err(unmodelled("mfspr"))),
        (310, 0, set, Err(unmodelled("mfspr"))),
        (SPR_DABR, 0, set, stop(supervisor)),
        (SPR_DABR, MSR_HV, unset, stop(never_set)),
        (SPR_DABR, MSR_HV, set, Ok(set.dabr)),
        (SPR_DABRX, 0, set, stop(supervisor)),
        (SPR_DABRX, MSR_HV, unset, stop(never_set)),
        (SPR_DABRX, MSR_HV, set, Ok(set.dabrx)),
    ];
    for (spr, hv, breakpoint, want) in reads {
        assert_eq!(spr_write_class(spr), SprClass::Hypervisor, "{spr}");
        let mut state = kernel_state();
        state.update_supervisor(|s| {
            s.msr |= hv;
            s.breakpoint = breakpoint;
        });
        let read = match run(&mut state, mfspr(3, spr)) {
            ExecuteVerdict::Continue => Ok(state.gpr[3]),
            stop => Err(stop),
        };
        assert_eq!(read, want, "{spr} hv {hv:#x} {breakpoint:x?}");
    }
}
