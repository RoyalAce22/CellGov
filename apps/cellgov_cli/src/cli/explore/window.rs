//! Reports the stop that prevented `explore title` from opening its window.

use cellgov_boot::manifest::CheckpointTrigger;
use cellgov_boot::step_loop::{rsx_checkpoint_addr, rsx_reserved_write};
use cellgov_effects::FaultKind;
use cellgov_explore::{DrivenStop, StopReason, WindowNeverOpened, WindowStart};

/// The refusal line for a window that never opened, under the cell
/// whose anchor stops the boot at `checkpoint`.
///
/// A `first-rsx-write` checkpoint arrives as a refused store or
/// commit; see [`rsx_reserved_write`].
pub(super) fn never_opened(e: &WindowNeverOpened, checkpoint: CheckpointTrigger) -> String {
    format!(
        "explore title: the window never opened at {}: {}",
        e.start,
        detail(e, checkpoint)
    )
}

fn detail(e: &WindowNeverOpened, checkpoint: CheckpointTrigger) -> String {
    let checkpoint_addr = match e.stop.reason {
        StopReason::CommitError(err) => rsx_checkpoint_addr(checkpoint, err),
        StopReason::ReservedStore { addr, region } => rsx_reserved_write(checkpoint, addr, region),
        _ => None,
    };
    if let Some(addr) = checkpoint_addr {
        return format!(
            "after {} step(s) the boot reached the cell's {} checkpoint at \
             0x{addr:08x}, which is where it stops. Open the window earlier.",
            e.steps,
            checkpoint.as_cli_str(),
        );
    }
    format!(
        "the boot stopped after {} step(s) -- {} ({})",
        e.steps,
        stop_clause(e.stop),
        e.stop.reason.class().label(),
    )
}

/// What stopped the boot, in the terms of a boot rather than a search.
fn stop_clause(stop: DrivenStop) -> String {
    match stop.reason {
        StopReason::Faulted(kind) => {
            let at = stop
                .pc
                .map(|p| format!("0x{p:08x}"))
                .unwrap_or_else(|| "<unknown>".to_string());
            match kind {
                FaultKind::Guest(code) => {
                    format!("a unit faulted at pc {at} with guest code 0x{code:08x}")
                }
                FaultKind::Validation => format!("a unit faulted at pc {at} on commit validation"),
            }
        }
        StopReason::ChildInitUnserved => "the boot spawned a child and staged its init pass, \
             which this command does not run; the child's primary thread would stay parked \
             and the window would cover a boot the cell's anchor does not describe"
            .to_string(),
        reason => reason.to_string(),
    }
}

/// Reports a refusal for a step-based start at or past the runtime step cap.
/// `max_steps` is the runtime's own step cap. The boot gets it when it divides the
/// `--max-steps` retired-instruction cap by the per-step budget.
pub(super) fn start_past_cap(start: WindowStart, max_steps: usize) -> Option<String> {
    let WindowStart::Step(n) = start else {
        return None;
    };
    (n >= max_steps).then(|| {
        format!(
            "explore title: --start-step {n} is at or past the boot's step cap \
             ({max_steps}), so the window would hold no step. Raise --max-steps, or open \
             the window earlier."
        )
    })
}

#[cfg(test)]
#[path = "tests/window_tests.rs"]
mod tests;
