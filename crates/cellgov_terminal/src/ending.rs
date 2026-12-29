//! The panic hook and the Ctrl-C handler of the process.
//!
//! A process has one of each. A live progress bar and the owner of a log both
//! need them.

use std::io::Write as _;
use std::panic::PanicHookInfo;
use std::sync::{Once, OnceLock};

/// Takes the abnormal ends of the process.
#[derive(Debug, Clone, Copy)]
pub struct EndRecorder {
    /// Takes each panic, after its message is on stderr. The panicking thread
    /// calls it, and can hold any lock.
    pub panicked: fn(&PanicHookInfo<'_>),
    /// Runs before Ctrl-C ends the process, on a thread of its own. If this does
    /// not return, the process still ends, unless the thread start failed.
    pub interrupted: fn(),
}

static RECORDER: OnceLock<EndRecorder> = OnceLock::new();

/// Gives `recorder` the abnormal ends of the process from here on.
///
/// The first call of this function in a process sets `recorder`, and later
/// calls change nothing.
pub fn record_ends(recorder: EndRecorder) {
    let _ = RECORDER.set(recorder);
    install_panic_hook();
    install_interrupt_hook();
}

pub(crate) fn interrupted() {
    if let Some(recorder) = RECORDER.get() {
        (recorder.interrupted)();
    }
}

/// Restores the terminal before the previous panic hook prints.
pub(crate) fn install_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            crate::progress::release_terminal();
            prev(info);
            if let Some(recorder) = RECORDER.get() {
                (recorder.panicked)(info);
            }
        }));
    });
}

/// Registers the non-unwinding Ctrl-C cleanup.
///
/// The handler can run during a render tick, so
/// [`release_terminal`](crate::progress::release_terminal) bounds its wait.
///
/// A process that starts with SIGINT ignored gets no handler, because Ctrl-C
/// must not end it. For example, a script starts its background commands with
/// SIGINT ignored.
pub(crate) fn install_interrupt_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let installed = ctrlc::try_set_handler(|| crate::interrupt::exit_interrupted());
        match installed {
            Ok(()) | Err(ctrlc::Error::MultipleHandlers) => {}
            Err(e) => {
                let _ = writeln!(
                    std::io::stderr(),
                    "cellgov: no Ctrl-C handler installed ({e}); an interrupted bar \
                     leaves the cursor hidden, and a boot log gets no last record"
                );
            }
        }
    });
}
