//! Command diagnostics and process-status handling.

use crate::boot_log::Level;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CommandExitCode(u8);

impl CommandExitCode {
    pub(crate) const SUCCESS: Self = Self(0);

    /// # Panics
    ///
    /// Panics if `code` is outside the portable `u8` status range.
    pub(crate) const fn new(code: i32) -> Self {
        assert!(
            code >= 0 && code <= u8::MAX as i32,
            "exit status must fit in u8"
        );
        Self(code as u8)
    }

    pub(crate) const fn value(self) -> u8 {
        self.0
    }
}

/// An owned diagnostic that the process boundary reports.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct Diagnostic(Box<str>);

impl Diagnostic {
    /// Capture a command diagnostic without printing or terminating.
    pub(crate) fn new(message: impl Into<Box<str>>) -> Self {
        Self(message.into())
    }
}

/// A command failure for the single process boundary in `main`.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CommandError {
    #[error("dev ref: {0}")]
    Reference(#[from] cellgov_ref_db::RefDbError),

    #[error("dev ref facts: {0}")]
    FactTables(#[from] crate::commands::dev::reference::facts::FactTablesError),

    #[error("dev ref: stdout: {0}")]
    ReferenceStdout(#[source] std::io::Error),

    /// Uses the shared failed-operation status.
    #[error("{0}")]
    Failed(#[source] Diagnostic),

    /// The run reached its `--max-steps`, so the command has no result.
    #[error("{0}")]
    StepCap(#[source] Diagnostic),

    #[error(transparent)]
    Fuzz(#[from] crate::commands::dev::fuzz::FuzzCliError),

    #[error("{diagnostic}")]
    Status {
        code: CommandExitCode,
        #[source]
        diagnostic: Diagnostic,
    },

    /// A child ended from Ctrl-C, which the process boundary must reproduce.
    #[error("command interrupted")]
    Interrupted,
}

impl CommandError {
    pub(crate) fn failed(message: impl Into<Box<str>>) -> Self {
        Self::Failed(Diagnostic::new(message))
    }

    pub(crate) fn status(code: i32, message: impl Into<Box<str>>) -> Self {
        Self::Status {
            code: CommandExitCode::new(code),
            diagnostic: Diagnostic::new(message),
        }
    }

    /// Returns no status for Ctrl-C.
    pub(crate) fn code(&self) -> Option<CommandExitCode> {
        match self {
            Self::Failed(_) | Self::StepCap(_) | Self::Reference(_) | Self::ReferenceStdout(_) => {
                Some(CommandExitCode::new(super::exit_codes::FAILED))
            }
            Self::FactTables(error) => Some(CommandExitCode::new(error.exit_code())),
            Self::Fuzz(error) => Some(CommandExitCode::new(error.exit_code())),
            Self::Status { code, .. } => Some(*code),
            Self::Interrupted => None,
        }
    }

    /// The level of the error in the boot log.
    pub(crate) fn level(&self) -> Level {
        match self {
            Self::StepCap(_) => Level::Info,
            Self::Failed(_)
            | Self::Reference(_)
            | Self::ReferenceStdout(_)
            | Self::FactTables(_)
            | Self::Fuzz(_)
            | Self::Status { .. }
            | Self::Interrupted => Level::Fatal,
        }
    }
}

/// Reports a command error at the process boundary.
///
/// `None` tells `main` to reproduce a child's Ctrl-C without a diagnostic.
pub(crate) fn report(error: CommandError) -> Option<CommandExitCode> {
    if matches!(error, CommandError::Interrupted) {
        return None;
    }
    cellgov_terminal::progress::release_terminal();
    crate::boot_log::err_line(error.level(), &error.to_string());
    error.code()
}

pub(crate) fn propagate_interrupt(child: std::process::ExitStatus) -> Result<(), CommandError> {
    if cellgov_terminal::interrupt::was_interrupted(child) {
        return Err(CommandError::Interrupted);
    }
    Ok(())
}
