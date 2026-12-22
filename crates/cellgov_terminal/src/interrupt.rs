//! Propagates Ctrl-C through child processes to the shell that runs them.
//! A Unix shell loop stops for SIGINT from its child. An exit code of 130 does not stop the loop.

use std::process::ExitStatus;

/// The Windows status for the default Ctrl-C action.
#[cfg(windows)]
const CONTROL_C_EXIT: u32 = 0xC000_013A;

/// Restores the terminal and propagates the default Ctrl-C action.
///
/// Call this from a Ctrl-C handler or after [`was_interrupted`] identifies an interrupted child.
pub fn exit_interrupted() -> ! {
    crate::progress::release_terminal();
    #[cfg(unix)]
    {
        use std::io::Write as _;
        // A successful raise ends the process. If reset or raise fails, the process exits with a status code.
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
