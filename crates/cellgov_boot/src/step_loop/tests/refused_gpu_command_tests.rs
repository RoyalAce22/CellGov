//! A GPU command that CellGov refuses ends both step loops as a fault, and
//! the report of `boot run` names the command.

use std::rc::Rc;

use cellgov_compare::BootOutcome;
use cellgov_core::Runtime;
use cellgov_lv1::{install_gpu_memory, GpuChange, GpuOpen, GpuRegions};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::gpu::gpu_fifo_words_real;
use cellgov_testkit::world::WritingUnit;
use cellgov_time::Budget;

use crate::manifest::CheckpointTrigger;
use crate::step_loop::bench_step_loop;
use crate::step_loop::run_support::run_to_end;
use crate::{BootSink, ChildInitPlans, NullSink};

/// A runtime with the GPU open, whose one unit stores to `PUT` of a slot
/// with no context.
pub(super) fn runtime() -> Runtime {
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
    let ended = run_to_end(&mut rt, &ChildInitPlans::default(), &Rc::default());
    let command = rt.refused_gpu_command().expect("a refused command");
    let gap = cellgov_log::gap_text(&command.stop.gap());
    let report = format!("outcome: GPU_COMMAND_REFUSED after 1 steps: {gap}\n  {command}");
    assert_eq!(ended.event.name, "gpu_command_refused");
    assert_eq!(cellgov_log::message(&ended.event), report);
    assert_eq!(ended.outcome, BootOutcome::Fault);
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
