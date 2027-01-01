//! `boot run` step driver: full diagnostics, ring buffers, TTY
//! capture, and per-step coverage tracking. The bench loop with
//! the same shared verdict classifier lives in [`super::bench`].

use std::time::Instant;

use cellgov_compare::BootOutcome;
use cellgov_core::{Runtime, RuntimeStep, StepError};
use cellgov_diag::{event, Gap, Place};
use cellgov_event::UnitId;

use crate::diag::{
    append_orphan_exit_info, fetch_raw_at, format_commit_fault, format_deadlock, format_fault,
    format_max_steps, format_process_exit, is_hypercall, report_trace_line, unit_memory,
    ProcessExitInfo, TtyCapture,
};
use crate::sink::{now_in, tty_taken_since, tty_text};
use crate::step_loop::ctx::StepLoopCtx;
use crate::step_loop::timing::compute_untracked;
use crate::step_loop::tty::{classify_tty_capture, TtyCaptureDecision};
use crate::step_loop::verdict::{classify_step_outcome, StepVerdict};
use crate::step_loop::STEP_REPORT_BATCH;
use crate::{BootError, GuestProcess, GuestStream};

/// Whether a [`step_loop`] run given `configured` as its checkpoint
/// ends where `anchor` stops.
///
/// The driver sets no target PC (every step is classified with none),
/// so a run passes a `pc=` checkpoint and does not stop there. A run
/// ends at `anchor` only when the two agree and `anchor` is not a PC.
#[must_use]
pub fn step_loop_ends_at(
    configured: crate::manifest::CheckpointTrigger,
    anchor: crate::manifest::CheckpointTrigger,
) -> bool {
    configured == anchor && !matches!(anchor, crate::manifest::CheckpointTrigger::Pc(_))
}

/// Drive the runtime to a terminal state and return the diagnostic
/// report for it.
///
/// # Errors
///
/// A spawned child's init pass that could not finish; see
/// [`crate::ChildInitPlans`].
pub fn step_loop(
    rt: &mut Runtime,
    ctx: &mut StepLoopCtx<'_>,
) -> Result<(String, cellgov_compare::BootOutcome), BootError> {
    // The tail report takes `steps` modulo the batch. That remainder
    // is the partial batch only when the count starts at zero.
    debug_assert_eq!(*ctx.steps, 0, "the step counter enters the loop at zero");
    let terminal = drive(rt, ctx);
    // The loop reports whole batches, so the bar needs the partial
    // batch it ended on to reach the step count the run reports.
    ctx.progress
        .advanced((*ctx.steps % STEP_REPORT_BATCH) as u64);
    terminal
}

/// Split from the wrapper so every exit passes the tail report.
fn drive(rt: &mut Runtime, ctx: &mut StepLoopCtx<'_>) -> Result<(String, BootOutcome), BootError> {
    loop {
        // A parked child's staged init pass runs before the scheduler
        // sees it: an entry still pending at `rt.step()` reads as
        // AllBlocked once every other unit blocks.
        //
        // The pass retires `rt.step()` calls that `ctx.steps` never
        // counts, and the bar counts what `ctx.steps` counts; see
        // `super::bench`.
        if rt.has_pending_child_init() {
            crate::child_init::run_pending_child_inits(rt, ctx.child_init, &ctx.sink)?;
        }

        let t0 = Instant::now();
        let step_result = rt.step();
        let t1 = Instant::now();
        if step_result.is_err() {
            crate::call_log::report_calls(rt, ctx.sink.as_ref());
        }

        let exit = match step_result {
            Ok(step) => on_step(rt, ctx, step, t0, t1),
            Err(StepError::NoRunnableUnit) => {
                Some(mfc_exit(rt, ctx).unwrap_or_else(|| finished_exit(ctx)))
            }
            // The time warp can raise an MFC exception and then find
            // nothing runnable, so the exception names the stop.
            Err(StepError::AllBlocked) => Some(mfc_exit(rt, ctx).unwrap_or_else(|| {
                let diag = format_deadlock(rt, *ctx.steps, &ctx.pc_ring);
                fault_exit(ctx, diag, BootOutcome::Fault)
            })),
            Err(StepError::MaxStepsExceeded) => {
                let diag = format_max_steps(rt, *ctx.steps, &ctx.pc_ring, &ctx.syscall_ring);
                Some(fault_exit(ctx, diag, BootOutcome::MaxSteps))
            }
            Err(StepError::TimeOverflow) => {
                let diag = format!("TIME_OVERFLOW after {} steps", ctx.steps);
                Some(fault_exit(ctx, diag, BootOutcome::TimeOverflow))
            }
            Err(StepError::HypercallRefused) => {
                let diag = rt.hypervisor().refusal().map_or_else(
                    || format!("HYPERCALL_REFUSED after {} steps", ctx.steps),
                    |refusal| {
                        let stop = format!("HYPERCALL_REFUSED after {} steps", ctx.steps);
                        refused_text(&stop, refusal.gap().as_ref(), &refusal)
                    },
                );
                Some(fault_exit(ctx, diag, BootOutcome::Fault))
            }
            Err(StepError::HostWriteUnsettled) => {
                let diag = rt.unsettled_host_write().map_or_else(
                    || format!("HOST_WRITE_UNSETTLED after {} steps", ctx.steps),
                    |stop| format!("HOST_WRITE_UNSETTLED after {} steps: {stop}", ctx.steps),
                );
                Some(fault_exit(ctx, diag, BootOutcome::Fault))
            }
            Err(StepError::SpuMfcRefused) => {
                let diag = rt.refused_spu_mfc().map_or_else(
                    || format!("SPU_MFC_REFUSED after {} steps", ctx.steps),
                    |refused| {
                        let stop = format!("SPU_MFC_REFUSED after {} steps", ctx.steps);
                        refused_text(&stop, Some(&refused.stop.gap()), &refused)
                    },
                );
                Some(fault_exit(ctx, diag, BootOutcome::Fault))
            }
            Err(StepError::GpuCommandRefused) => {
                let diag = rt.refused_gpu_command().map_or_else(
                    || format!("GPU_COMMAND_REFUSED after {} steps", ctx.steps),
                    |refused| {
                        let stop = format!("GPU_COMMAND_REFUSED after {} steps", ctx.steps);
                        refused_text(&stop, Some(&refused.stop.gap()), &refused)
                    },
                );
                Some(fault_exit(ctx, diag, BootOutcome::Fault))
            }
            Err(StepError::SchedulerNotReinstalled) => {
                unreachable!(
                    "boot driver does not call Runtime::restore_into; \
                     reaching this arm means a new caller added a \
                     restore path without rethinking the dispatch."
                );
            }
        };
        if let Some(exit) = exit {
            return Ok(exit);
        }
    }
}

/// The report of a refused step: `stop` with the gap, then a line for the
/// values of the case.
fn refused_text(stop: &str, gap: Option<&Gap>, case: &dyn std::fmt::Display) -> String {
    match gap {
        Some(gap) => format!("{stop}: {}\n  {case}", cellgov_log::gap_text(gap)),
        None => format!("{stop}: {case}"),
    }
}

/// Run the per-step body for a step the runtime took. Returns the run's
/// terminal report when the step ends it.
#[inline]
fn on_step(
    rt: &mut Runtime,
    ctx: &mut StepLoopCtx<'_>,
    mut step: RuntimeStep,
    t0: Instant,
    t1: Instant,
) -> Option<(String, BootOutcome)> {
    *ctx.steps += 1;

    // The PC ring tracks attempted execution; it advances
    // before commit (kept on a discarded batch).
    if let Some(pc) = step.result.local_diagnostics.pc {
        ctx.pc_ring.push((rt.unit_space(step.unit), pc));
    }

    if (*ctx.steps).is_multiple_of(STEP_REPORT_BATCH) {
        ctx.progress.advanced(STEP_REPORT_BATCH as u64);
    }

    if ctx.trace {
        report_trace_line(rt, step.unit, &step.result, *ctx.steps, ctx.sink.as_ref());
    }

    let logged = rt.lv2_host().observability().tty_log.len();
    let t2 = Instant::now();
    let commit_result = rt.commit_step(&mut step);
    let t3 = Instant::now();
    let taken = tty_taken_since(rt, logged);
    crate::call_log::report_calls(rt, ctx.sink.as_ref());

    // Commit and wake paths push invariant breaks after the
    // dispatch-time drain, so entries can be pending here.
    // `clear_observability` carries them to the next drain.
    if ctx.obs_null_sink {
        rt.lv2_host_mut().clear_observability();
    }

    match classify_step_outcome(&step.result, &commit_result, ctx.checkpoint, None) {
        StepVerdict::RsxCheckpoint(addr) => {
            return Some((
                format!(
                    "RSX_WRITE_CHECKPOINT at 0x{addr:x} after {} steps",
                    ctx.steps
                ),
                BootOutcome::RsxWriteCheckpoint,
            ));
        }
        StepVerdict::CommitFault => {
            let err = commit_result
                .as_ref()
                .expect_err("classified as CommitFault implies Err");
            let diag = format_commit_fault(rt, err, *ctx.steps, step.unit, &ctx.pc_ring);
            return Some(fault_exit(ctx, diag, BootOutcome::Fault));
        }
        StepVerdict::StepFault => {
            let fault = step
                .result
                .fault
                .as_ref()
                .expect("classified as StepFault implies Some");
            let diag = format_fault(
                rt,
                step.unit,
                &step.result,
                fault,
                *ctx.steps,
                &ctx.pc_ring,
                ctx.dump_mem_fault_ranges,
            );
            return Some(fault_exit(ctx, diag, BootOutcome::Fault));
        }
        StepVerdict::PcReached(_) => {
            unreachable!("step_loop never sets target_pc")
        }
        StepVerdict::Continue => {}
    }

    // The commit dispatched the step's call. An event of the same commit
    // can end the run below, so the call's records and text come first.
    //
    // The HLE, exit, TTY and ring checks read LV2 syscall numbers,
    // which a hypercall does not carry.
    let lv2_args = step
        .result
        .syscall_args
        .as_ref()
        .filter(|_| !is_hypercall(&step.result));
    if let Some(args) = lv2_args {
        let pc = step.result.local_diagnostics.pc.unwrap_or(0);
        let at = now_in(rt, step.unit, step.result.local_diagnostics.pc);
        handle_syscall_args(args, ctx, step.unit, pc, at, rt, taken);
    }

    if let Some(failure) = rt.take_spu_thread_failure() {
        let diag = format!("SPU_THREAD_ERROR at step {}: {failure}", ctx.steps);
        return Some(fault_exit(ctx, diag, BootOutcome::Fault));
    }
    if let Some(exit) = mfc_exit(rt, ctx) {
        return Some(exit);
    }

    // Post-commit counters: only advance when the batch was applied.
    if let Some(pc) = step.result.local_diagnostics.pc {
        *ctx.pc_hits
            .entry((rt.unit_space(step.unit), pc))
            .or_insert(0) += 1;
    }

    let t_cov_start = Instant::now();
    record_insn_coverage(rt, step.unit, step.result.local_diagnostics.pc, ctx);
    let t_cov_end = Instant::now();

    if let Some(t) = ctx.timing.as_mut() {
        t.step_time += t1 - t0;
        t.commit_time += t3 - t2;
        t.coverage_time += t_cov_end - t_cov_start;
        // Monotonic clock + disjoint regions imply tracked <= loop_start.elapsed().
        debug_assert!(
            compute_untracked(
                ctx.loop_start.elapsed(),
                t.step_time,
                t.commit_time,
                t.coverage_time,
            )
            .is_ok(),
            "tracked timing buckets exceed loop total -- bucket overlap or non-monotonic clock"
        );
    }
    None
}

/// Append the orphaned exit's account to a terminal report.
#[inline]
fn fault_exit(
    ctx: &StepLoopCtx<'_>,
    mut diag: String,
    outcome: BootOutcome,
) -> (String, BootOutcome) {
    append_orphan_exit_info(&mut diag, ctx.last_exit.as_ref());
    (diag, outcome)
}

/// Return the terminal report for an MFC exception the runtime holds.
fn mfc_exit(rt: &mut Runtime, ctx: &StepLoopCtx<'_>) -> Option<(String, BootOutcome)> {
    let exception = rt.take_mfc_exception()?;
    let diag = format!("SPU_MFC_EXCEPTION at step {}: {exception}", ctx.steps);
    Some(fault_exit(ctx, diag, BootOutcome::Fault))
}

/// Return the terminal report for a run in which every unit finished:
/// the process exit when the loop saw one, else a fault.
fn finished_exit(ctx: &StepLoopCtx<'_>) -> (String, BootOutcome) {
    if let Some(ref exit) = ctx.last_exit {
        return (
            format_process_exit(
                exit,
                ctx.last_tty.as_ref(),
                *ctx.steps,
                &ctx.pc_ring,
                &ctx.syscall_ring,
            ),
            BootOutcome::ProcessExit,
        );
    }
    (
        format!(
            "ALL_UNITS_FINISHED after {} steps, no sys_process_exit",
            ctx.steps
        ),
        BootOutcome::Fault,
    )
}

/// Count the instruction `unit` retired at `pc` by its decoded name.
#[inline]
fn record_insn_coverage(rt: &Runtime, unit: UnitId, pc: Option<u64>, ctx: &mut StepLoopCtx<'_>) {
    let Some(pc) = pc else {
        return;
    };
    let Some(raw) = fetch_raw_at(unit_memory(rt, unit), pc) else {
        return;
    };
    let name = match cellgov_ppu::decode::decode(raw) {
        Ok(insn) => <&'static str>::from(&insn),
        Err(_) => "DECODE_ERROR",
    };
    *ctx.insn_coverage.entry(name).or_insert(0) += 1;
}

fn handle_syscall_args(
    args: &[u64; 9],
    ctx: &mut StepLoopCtx<'_>,
    unit: UnitId,
    pc: u64,
    at: Place,
    rt: &Runtime,
    taken: Vec<u8>,
) {
    if args[0] >= 0x10000 {
        let idx = (args[0] - 0x10000) as u32;
        *ctx.hle_calls.entry(idx).or_insert(0) += 1;
    } else if args[0] == cellgov_ps3_abi::lv2::syscall::TTY_WRITE {
        handle_tty_capture(args, ctx, unit, pc, at, rt, taken);
    } else if args[0] == cellgov_ps3_abi::lv2::syscall::PROCESS_EXIT
        || args[0] == cellgov_ps3_abi::lv2::syscall::PPU_THREAD_EXIT
    {
        ctx.last_exit = Some(ProcessExitInfo {
            code: args[1] as u32,
            call_pc: pc,
        });
    }
    ctx.syscall_ring.push((args[0], pc));
}

fn handle_tty_capture(
    args: &[u64; 9],
    ctx: &mut StepLoopCtx<'_>,
    unit: UnitId,
    pc: u64,
    at: Place,
    rt: &Runtime,
    taken: Vec<u8>,
) {
    // The loop reads the buffer through the caller's own space, because a
    // child process passes child-space addresses.
    let mem = rt
        .space_memory(rt.unit_space(unit))
        .expect("a unit that just stepped executes in a live space");
    match classify_tty_capture(args, mem) {
        TtyCaptureDecision::InBounds {
            fd,
            fd_was_bogus,
            bytes,
        } => {
            if fd_was_bogus {
                ctx.bogus_fd_count += 1;
            }
            let bytes = tty_text(taken, bytes);
            let stream = GuestStream::Tty {
                process: GuestProcess::Id(rt.lv2_host().process_of_unit(unit)),
                unit: Some(unit),
                channel: fd,
            };
            ctx.sink.guest_text(stream, &bytes);
            ctx.last_tty = Some(TtyCapture {
                fd,
                raw_bytes: bytes,
                call_pc: pc,
            });
        }
        TtyCaptureDecision::Oob { buf, len, reason } => {
            ctx.tty_oob_count += 1;
            ctx.sink.warn(
                at,
                event!(
                    "tty_dropped",
                    "tty_oob: step {step}, buf=0x{buf:x}+0x{len:x}: {reason}",
                    step = *ctx.steps,
                    buf,
                    len,
                    reason = reason.to_string(),
                ),
            );
        }
    }
}

#[cfg(test)]
#[path = "tests/ends_at_tests.rs"]
mod ends_at_tests;

#[cfg(test)]
#[path = "tests/call_records_tests.rs"]
mod call_records_tests;

#[cfg(test)]
#[path = "tests/hypercall_args_tests.rs"]
mod hypercall_args_tests;

#[cfg(test)]
#[path = "tests/last_tty_write_tests.rs"]
mod last_tty_write_tests;

#[cfg(test)]
#[path = "tests/refused_gpu_command_tests.rs"]
mod refused_gpu_command_tests;
