use super::*;
use cellgov_boot::kernel::{KernelHypercall, KernelSystemCall};
use cellgov_exec::UnitStatus;

const PUP_355: &str = "334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192";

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
fn the_cap_clause_names_the_threads_position_or_says_it_has_none() {
    assert_eq!(
        render_position(0, Some(&spinning_kernel())),
        "hardware thread 0 is at pc 0x80000000002654e8 with MSR 0x8000000000008032 and status \
         Runnable; its last hypercall was 31 did_update_interrupt_mask at pc 0x800000000000807c \
         in step 64420 with r3 to r10 0xb 0x4000 0x0 0x0 0x0 0x0 0x0 0xffffffffffffffff; its last \
         system call was 141 sys_timer_usleep at pc 0x0000000000010230 in step 64400; it was last \
         in problem state at pc 0x0000000000010234; its last 2 steps ended at pc \
         0x80000000002654e0 0x80000000002654e8"
    );
    assert_eq!(
        render_position(1, None),
        "the run gives no state for hardware thread 1"
    );
    // A second table names the system calls that CellGov's dispatcher routes
    // by their number.
    let routed = KernelPosition {
        last_system_call: Some(KernelSystemCall {
            number: 480,
            pc: 0x1_0230,
            step: 64400,
        }),
        ..spinning_kernel()
    };
    assert_eq!(
        problem_state_text(&routed),
        "its last system call was 480 _sys_prx_load_module at pc 0x0000000000010230 in step \
         64400; it was last in problem state at pc 0x0000000000010234"
    );
}

#[test]
fn a_census_cut_off_by_its_cap_carries_both_threads_positions() {
    let unstepped = KernelPosition {
        pc: 0x100,
        last_hypercall: None,
        recent_pcs: Vec::new(),
        ..spinning_kernel()
    };
    let boot = KernelRun {
        steps: 100,
        stop: KernelRunStop::StepCap,
        missing_sectors: None,
        sector_identities: Vec::new(),
        segment_service: None,
        refused_segments: Vec::new(),
        last_opened_program: None,
        last_opened_module: None,
        storage_requests: Vec::new(),
        repository_reads: Vec::new(),
        console: Vec::new(),
        thread0: Some(spinning_kernel()),
        thread1: Some(unstepped.clone()),
        hypercall_sites: Default::default(),
        progress: Default::default(),
    };
    let Err(RepositoryCensusError::StepCap { threads, .. }) = census_rows(PUP_355, 100, &boot)
    else {
        panic!("a capped boot is not a census end");
    };
    assert_eq!(*threads, [Some(spinning_kernel()), Some(unstepped)]);
}

#[test]
fn the_cap_clause_says_no_step_for_an_empty_trail_and_names_one_step_in_the_singular() {
    let unstepped = KernelPosition {
        pc: 0x8000_0000_0000_0100,
        msr: 0x8000_0000_0000_0000,
        status: Some(UnitStatus::Runnable),
        last_hypercall: None,
        last_system_call: None,
        last_problem_pc: None,
        recent_pcs: Vec::new(),
    };
    assert_eq!(
        render_position(0, Some(&unstepped)),
        "hardware thread 0 is at pc 0x8000000000000100 with MSR 0x8000000000000000 and status \
         Runnable; it made no hypercall; it made no system call; it was never in problem state; it \
         took no step"
    );
    let one_step = KernelPosition {
        recent_pcs: vec![0x8000_0000_0000_0104],
        ..unstepped
    };
    assert_eq!(
        render_position(0, Some(&one_step)),
        "hardware thread 0 is at pc 0x8000000000000100 with MSR 0x8000000000000000 and status \
         Runnable; it made no hypercall; it made no system call; it was never in problem state; \
         its last step ended at pc 0x8000000000000104"
    );
}

#[test]
fn the_cap_clause_gives_only_the_number_of_a_call_that_no_table_names() {
    // A row number is a u16, so 0x1_001f has no row even though its low
    // 16 bits are 31, the number of did_update_interrupt_mask.
    let unlisted = KernelPosition {
        last_hypercall: Some(KernelHypercall {
            number: 0x1_001f,
            args: [0; 8],
            pc: 0x8000_0000_0000_807c,
            step: 7,
        }),
        last_system_call: Some(KernelSystemCall {
            number: 0x1_008d,
            pc: 0x1_0230,
            step: 6,
        }),
        ..spinning_kernel()
    };
    assert_eq!(
        render_position(0, Some(&unlisted)),
        "hardware thread 0 is at pc 0x80000000002654e8 with MSR 0x8000000000008032 and status \
         Runnable; its last hypercall was 65567 at pc 0x800000000000807c in step 7 with r3 to r10 \
         0x0 0x0 0x0 0x0 0x0 0x0 0x0 0x0; its last system call was 65677 at pc 0x0000000000010230 \
         in step 6; it was last in problem state at pc 0x0000000000010234; its last 2 steps ended \
         at pc 0x80000000002654e0 0x80000000002654e8"
    );
    // A table has a row for 462, and the row has no name.
    let unnamed = KernelPosition {
        last_system_call: Some(KernelSystemCall {
            number: 462,
            pc: 0x1_0230,
            step: 6,
        }),
        ..spinning_kernel()
    };
    assert_eq!(
        problem_state_text(&unnamed),
        "its last system call was 462 at pc 0x0000000000010230 in step 6; it was last in problem \
         state at pc 0x0000000000010234"
    );
}
