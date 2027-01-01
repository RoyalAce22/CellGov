//! A GPU command that CellGov refuses ends both step loops as a fault, and
//! the report of `boot run` names the command.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use cellgov_compare::BootOutcome;
use cellgov_core::Runtime;
use cellgov_lv1::{install_gpu_memory, GpuChange, GpuOpen, GpuRegions};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::gpu::gpu_fifo_words_real;
use cellgov_testkit::world::WritingUnit;
use cellgov_time::Budget;

use crate::manifest::CheckpointTrigger;
use crate::step_loop::{bench_step_loop, step_loop, PcRing, StepLoopCtx, SyscallRing};
use crate::{BootSink, ChildInitPlans, NullSink};

/// A runtime with the GPU open, whose one unit stores to `PUT` of a slot
/// with no context.
fn runtime() -> Runtime {
    let mut mem = GuestMemory::new(0x1000);
    install_gpu_memory(&mut mem, "4.93").expect("the GPU's memory");
    let mut rt = Runtime::new(mem, Budget::new(1), 10);
    let open = GpuChange::Opened {
        open: GpuOpen { r3: 0 },
        regions: GpuRegions {
            local_memory: 0,
            lv1_area: 0,
            kept_area: 0,
            register_area: 0,
        },
    };
    rt.apply_hypervisor_change_unchecked(open.into());
    let put = ByteRange::new(GuestAddr::new(gpu_fifo_words_real(0)), 4).expect("a range");
    rt.register_unit_with(|id| WritingUnit::new(id, 5, put));
    rt
}

#[test]
fn a_refused_gpu_command_ends_the_step_loop_as_a_fault_that_names_it() {
    let mut rt = runtime();
    let child_init = ChildInitPlans::default();
    let mut steps = 0;
    let mut hle_calls = BTreeMap::new();
    let mut insn_coverage = BTreeMap::new();
    let mut pc_hits = BTreeMap::new();
    let mut timing = None;
    let mut ctx = StepLoopCtx {
        steps: &mut steps,
        hle_calls: &mut hle_calls,
        insn_coverage: &mut insn_coverage,
        trace: false,
        timing: &mut timing,
        loop_start: Instant::now(),
        pc_ring: PcRing::new(),
        last_tty: None,
        last_exit: None,
        syscall_ring: SyscallRing::new(),
        pc_hits: &mut pc_hits,
        checkpoint: CheckpointTrigger::ProcessExit,
        tty_oob_count: 0,
        bogus_fd_count: 0,
        dump_mem_fault_ranges: &[],
        obs_null_sink: false,
        child_init: &child_init,
        progress: &(),
        sink: Rc::new(NullSink),
    };
    let ended = step_loop(&mut rt, &mut ctx).expect("the loop runs");
    let command = rt.refused_gpu_command().expect("a refused command");
    let gap = cellgov_log::gap_text(&command.stop.gap());
    let report = format!("GPU_COMMAND_REFUSED after 1 steps: {gap}\n  {command}");
    assert_eq!(ended, (report, BootOutcome::Fault));
}

#[test]
fn a_refused_gpu_command_ends_the_bench_loop_as_a_fault() {
    let mut rt = runtime();
    let sink: Rc<dyn BootSink> = Rc::new(NullSink);
    let mut steps = 0;
    let outcome = bench_step_loop(
        &mut rt,
        CheckpointTrigger::ProcessExit,
        &mut steps,
        &ChildInitPlans::default(),
        &(),
        &sink,
    );
    assert_eq!(outcome.expect("the loop runs"), BootOutcome::Fault);
    assert_eq!(steps, 1);
    assert!(rt.refused_gpu_command().is_some());
}
