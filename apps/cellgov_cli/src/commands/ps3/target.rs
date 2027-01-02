//! The flags that name the console and the test, for every verb that takes
//! them.

use std::path::PathBuf;

use runner_ps3::cli::Command as RunnerCommand;

/// `--debugger`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Debugger {
    /// No debugger holds the console.
    None,
    /// A debugger holds the console.
    Attached,
}

/// The identity flags every verb that talks to the console takes.
#[derive(Debug, Clone, Default, clap::Args)]
pub(crate) struct IdentityArgs {
    /// The console (default: CELLGOV_PS3_HOST).
    #[arg(long, value_name = "HOST")]
    pub host: Option<String>,
    /// The console profile this run claims (default: CELLGOV_PS3_PROFILE).
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,
    /// The profiles file (default: tests/micro/console_profiles.toml under
    /// the workspace root).
    #[arg(long, value_name = "FILE")]
    pub profiles: Option<PathBuf>,
    /// The console's model, which the status page does not state.
    #[arg(long, value_name = "MODEL")]
    pub model: Option<String>,
    /// The CFW name and build, which the status page does not state.
    #[arg(long, value_name = "CFW")]
    pub cfw: Option<String>,
    /// Whether a debugger holds the console.
    #[arg(long, value_enum)]
    pub debugger: Option<Debugger>,
}

impl IdentityArgs {
    pub(super) fn set(&self, out: &mut RunnerCommand) {
        out.host = self.host.clone();
        out.profile = self.profile.clone();
        out.profiles = self.profiles.clone();
        out.model = self.model.clone();
        out.cfw = self.cfw.clone();
        out.debugger = self.debugger.map(|d| d == Debugger::Attached);
    }
}

/// The flags that every verb with a package takes.
#[derive(Debug, Clone, clap::Args)]
#[group(id = "test", required = true, multiple = false, args = ["manifest", "case"])]
pub(crate) struct TargetArgs {
    #[command(flatten)]
    pub identity: IdentityArgs,
    /// The microtest's manifest.toml. The command refuses a family manifest.
    #[arg(long, value_name = "FILE")]
    pub manifest: Option<PathBuf>,
    /// The ID of a microtest or a family case in the workspace suite.
    #[arg(long, value_name = "ID")]
    pub case: Option<String>,
}

impl TargetArgs {
    pub(super) fn set(&self, out: &mut RunnerCommand) {
        self.identity.set(out);
        out.manifest.clone_from(&self.manifest);
        out.case.clone_from(&self.case);
    }
}
