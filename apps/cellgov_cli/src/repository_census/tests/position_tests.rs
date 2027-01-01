//! The records of a hardware thread's state at the stop of a census boot.

use cellgov_boot::kernel::{KernelHypercall, KernelPosition, KernelSystemCall};
use cellgov_exec::UnitStatus;

use super::tests::shown;
use super::*;

fn spinning_kernel() -> KernelPosition {
    KernelPosition {
        pc: 0x8000_0000_0026_54e8,
        msr: 0x8000_0000_0000_8032,
        status: Some(UnitStatus::Runnable),
        last_hypercall: Some(KernelHypercall {
            number: 31,
            args: [0xB, 0x4000, 0, 0, 0, 0, 0, u64::MAX],
            pc: 0x8000_0000_0000_807c,
            step: 64420,
        }),
        last_system_call: Some(KernelSystemCall {
            number: 141,
            pc: 0x1_0230,
            step: 64400,
        }),
        last_problem_pc: Some(0x1_0234),
        recent_pcs: vec![0x8000_0000_0026_54e0, 0x8000_0000_0026_54e8],
    }
}

#[test]
fn each_part_of_a_threads_state_is_a_record_of_its_own() {
    assert_eq!(
        shown(&thread_records(0, Some(&spinning_kernel()))),
        "Debug thread 0: pc 0x80000000002654e8, MSR 0x8000000000008032, status Runnable\n\
         Debug thread 0: last hypercall did_update_interrupt_mask (31), pc 0x800000000000807c, step \
         64420, r3 to r10 0xb 0x4000 0x0 0x0 0x0 0x0 0x0 0xffffffffffffffff\n\
         Debug thread 0: last system call sys_timer_usleep (141), pc 0x0000000000010230, step 64400\n\
         Debug thread 0: last in problem state at pc 0x0000000000010234\n\
         Debug thread 0: the pc after each of its last steps\n  \
         0x80000000002654e0\n  0x80000000002654e8"
    );
    assert_eq!(shown(&thread_records(1, None)), "Debug thread 1: no state");
    let unstepped = KernelPosition {
        status: None,
        last_hypercall: None,
        last_system_call: None,
        last_problem_pc: None,
        recent_pcs: Vec::new(),
        ..spinning_kernel()
    };
    assert_eq!(
        shown(&thread_records(1, Some(&unstepped))),
        "Debug thread 1: pc 0x80000000002654e8, MSR 0x8000000000008032, status none\n\
         Debug thread 1: no hypercall\n\
         Debug thread 1: no system call\n\
         Debug thread 1: never in problem state\n\
         Debug thread 1: no step"
    );
}

#[test]
fn a_call_that_no_table_names_has_only_its_number() {
    // A row number is a u16, so 0x1_001f has no row even though its low
    // 16 bits are 31, the number of did_update_interrupt_mask.
    let hypercall = KernelPosition {
        last_hypercall: Some(KernelHypercall {
            number: 0x1_001f,
            args: [0; 8],
            pc: 0x8000_0000_0000_807c,
            step: 7,
        }),
        ..spinning_kernel()
    };
    assert_eq!(
        thread_records(0, Some(&hypercall))[1].line,
        "thread 0: last hypercall 65567, pc 0x800000000000807c, step 7, r3 to r10 0x0 0x0 0x0 0x0 \
         0x0 0x0 0x0 0x0"
    );
    // The table has a row for 462, and the row has only a constant. A second
    // table names 480, which CellGov's dispatcher routes by its number.
    for (number, name) in [
        (462, "UNS_FUNC_462 (462)"),
        (480, "_sys_prx_load_module (480)"),
        (0x1_008d, "65677"),
    ] {
        let system_call = KernelPosition {
            last_system_call: Some(KernelSystemCall {
                number,
                pc: 0x1_0230,
                step: 6,
            }),
            ..spinning_kernel()
        };
        assert_eq!(
            thread_records(0, Some(&system_call))[2].line,
            format!("thread 0: last system call {name}, pc 0x0000000000010230, step 6")
        );
    }
}
