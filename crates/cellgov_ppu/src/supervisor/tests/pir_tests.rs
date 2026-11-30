//! A supervisor-state `mtspr` of the PIR takes the privileged-instruction
//! interrupt, and an `mfspr` of it does not.

use super::exec_tests::{kernel_state, mfspr, mtspr, run};
use crate::exec::{ExecuteVerdict, PpuFault};
use crate::instruction::PpuInstructionKind;
use crate::observation::PpuArchitecturalState;

/// The PIR's SPR number.
const PIR: u16 = 1023;

/// [PPC-Book3 p:7 s:1.7.5] Only hypervisor state can modify the PIR.
/// [CBE-Handbook p:254 s:9.5.9] In supervisor state the PPE takes a privileged-instruction interrupt for an access to a hypervisor SPR.
#[test]
fn a_supervisor_state_pir_write_refuses_as_privileged_and_changes_nothing() {
    let mut state = kernel_state();
    state.set_gpr(3, 0x1234);
    let before = PpuArchitecturalState::capture(&state);
    assert_eq!(
        run(&mut state, mtspr(PIR, 3)),
        ExecuteVerdict::Fault(PpuFault::privileged("mtspr"))
    );
    assert_eq!(PpuArchitecturalState::capture(&state), before);
}

/// [PPC-Book3 p:17 s:3.3.6] Read access to the PIR is privileged.
/// [PPC-Book3 p:21 s:3.4.2] Figure 18 marks the PIR read "yes", the plain privileged class.
///
/// The PPU models no PIR value, so the read stops as unmodelled.
#[test]
fn a_supervisor_state_pir_read_takes_no_privileged_interrupt() {
    let mut state = kernel_state();
    assert_eq!(
        run(&mut state, mfspr(3, PIR)),
        ExecuteVerdict::Fault(PpuFault::UnimplementedInstruction {
            kind: PpuInstructionKind::PpePrivileged,
            mnemonic: "mfspr",
        })
    );
}
