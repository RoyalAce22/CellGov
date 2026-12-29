//! Propagates Ctrl-C through child processes to the shell that runs them.
//! A Unix shell loop stops for SIGINT from its child. An exit code of 130 does not stop the loop.

use std::process::ExitStatus;
use std::sync::mpsc;
use std::time::Duration;

/// The Windows status for the default Ctrl-C action.
#[cfg(windows)]
const CONTROL_C_EXIT: u32 = 0xC000_013A;

/// The longest wait for each step before the end of the process.
const STEP_LIMIT: Duration = Duration::from_secs(1);

/// Runs `step` on a thread of its own, and waits for it up to [`STEP_LIMIT`].
///
/// Another thread can hold the lock of stderr during a write that the host does not finish, for
/// example to a pipe that nothing reads. The wait for that lock has no limit.
fn run_in_time(step: fn()) {
    let (done, is_done) = mpsc::channel();
    let started = std::thread::Builder::new()
        .name("interrupt".to_string())
        .spawn(move || {
            step();
            let _ = done.send(());
        });
    match started {
        // A step that panics drops `done`, which ends the wait.
        Ok(_) => {
            let _ = is_done.recv_timeout(STEP_LIMIT);
        }
        Err(_) => step(),
    }
}

/// Restores the terminal, tells the [recorder](crate::ending::record_ends) and propagates the
/// default Ctrl-C action.
///
/// If the host blocks one of the first two steps, the process still ends, unless the thread start
/// of that step failed.
///
/// Call this from a Ctrl-C handler or after [`was_interrupted`] identifies an interrupted child.
pub fn exit_interrupted() -> ! {
    run_in_time(crate::progress::release_terminal);
    run_in_time(crate::ending::interrupted);
    #[cfg(unix)]
    {
        use std::io::Write as _;
        // For SIGINT this call does not return: the raise ends the process, and a failed reset or
        // raise aborts it. It returns an error only for a signal that is not in its table.
        let raised = signal_hook::low_level::emulate_default_handler(signal_hook::consts::SIGINT);
        let status = 128 + signal_hook::consts::SIGINT;
        if let Err(e) = raised {
            let _ = writeln!(
                std::io::stderr(),
                "cellgov: SIGINT could not be re-raised ({e}); exiting {status}"
            );
        }
        std::process::exit(status)
    }
    #[cfg(windows)]
    {
        std::process::exit(CONTROL_C_EXIT as i32)
    }
}

/// Tests for SIGINT termination on Unix or `STATUS_CONTROL_C_EXIT` on Windows.
/// A normal Unix exit with status 130 does not propagate the signal.
pub fn was_interrupted(status: ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        status.signal() == Some(signal_hook::consts::SIGINT)
    }
    #[cfg(windows)]
    {
        status.code() == Some(CONTROL_C_EXIT as i32)
    }
}

#[cfg(test)]
#[path = "tests/interrupt_status_tests.rs"]
mod tests;
