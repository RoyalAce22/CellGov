use super::interrupt_support::*;
use cellgov_exec::YieldReason;

/// [PPC-Book3 p:12 s:2.3.1] `sc` places the address of the next instruction into SRR0 and the MSR into SRR1.
#[test]
fn a_hypercall_gives_the_thread_the_srr0_and_srr1_of_its_sc() {
    // The kernel MSR has zeros in the bits that `sc` clears from SRR1.
    let mem = memory(&[SC_1, NOP]);
    let mut unit = kernel_unit(KERNEL_MSR);
    assert_eq!((sup(&unit).srr0, sup(&unit).srr1), (0, 0));
    let (r, _) = run(&mut unit, &mem, 4);
    assert_eq!(r.yield_reason, YieldReason::Syscall);
    assert_eq!(unit.state().pc, CODE, "the sc stays the pc");
    assert_eq!((sup(&unit).srr0, sup(&unit).srr1), (CODE + 4, KERNEL_MSR));
}
