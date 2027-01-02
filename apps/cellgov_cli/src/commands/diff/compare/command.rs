//! The `diff compare` entry: routes a manifest or a scenario target with its baseline flags.

use cellgov_compare::CompareMode;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, OutputFormat, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::scenarios::{scenario_factory, SCENARIOS};

use super::manifest::run_manifest_compare;
use super::scenario::{compare_against_baseline, run_compare, save_baseline};

/// How strictly two observations must agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum CompareModeArg {
    Strict,
    Memory,
    Events,
    Prefix,
}

impl From<CompareModeArg> for CompareMode {
    fn from(arg: CompareModeArg) -> Self {
        match arg {
            CompareModeArg::Strict => Self::Strict,
            CompareModeArg::Memory => Self::Memory,
            CompareModeArg::Events => Self::Events,
            CompareModeArg::Prefix => Self::Prefix,
        }
    }
}

/// Exit statuses 0 and 1 follow [`cellgov_compare::Classification::exits_failure`].
const EXIT_CODES: &str = "Exit codes:
  0   the two runs agreed and no comparison diverged, or a plain run's
      manifest names no scenario this runner has (reported UNSUPPORTED)
  1   neither run produced an observation, a file failed to load or
      save, a baseline flag was given a manifest this runner cannot
      run, the comparison found a divergence, or with
      --observations-dir the baselines disagreed with each other
      (UNSETTLED_ORACLE)
  3   the two runs that had to reproduce each other disagreed, on a
      field or on whether an observation exists at all

Exit codes particular to this command:
  32  the two sides hold state hashes of two schemes and every other
      compared field agreed, so the hashes were not compared";

pub(crate) const EXAMPLES: Examples = Examples {
    path: "diff compare",
    lines: &[
        "cellgov diff compare fairness",
        "cellgov diff compare fairness --save-baseline fairness.baseline.json",
        "cellgov diff compare fairness --against-baseline fairness.baseline.json --mode strict",
    ],
};

/// `cellgov diff compare`
#[derive(Debug, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct CompareArgs {
    /// A scenario name, or a comparison manifest.
    #[arg(value_name = "scenario|manifest.toml")]
    pub target: String,
    /// How strictly the two sides must agree.
    #[arg(long, value_enum, default_value_t = CompareModeArg::Memory)]
    pub mode: CompareModeArg,
    /// Record the scenario's observation here instead of comparing.
    #[arg(long, value_name = "PATH", conflicts_with_all = ["against_baseline", "observations_dir", "mode", "format"])]
    pub save_baseline: Option<String>,
    /// Compare the scenario against this recorded baseline.
    #[arg(long, value_name = "PATH", conflicts_with = "observations_dir")]
    pub against_baseline: Option<String>,
    /// Compare every observation in this directory; manifest targets
    /// only.
    #[arg(long, value_name = "DIR")]
    pub observations_dir: Option<String>,
}

impl ReadsGlobals for CompareArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: true,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

pub(crate) fn run(args: &CompareArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let format = globals.format;
    let target = args.target.as_str();
    let mode: CompareMode = args.mode.into();
    let save_path = args.save_baseline.clone();
    let against_path = args.against_baseline.clone();

    // Clap checks conflicts before it copies `--format` from before the subcommand.
    if save_path.is_some() && format != OutputFormat::Human {
        return Err(CommandError::status(
            exit_codes::USAGE,
            "--format applies to a run that produces a comparison report only",
        ));
    }

    if target.ends_with(".toml") {
        run_manifest_compare(
            target,
            mode,
            format,
            save_path,
            against_path,
            args.observations_dir.clone(),
            SCENARIOS,
        )
    } else {
        // A bare scenario lacks the manifest's memory-region descriptors.
        if args.observations_dir.is_some() {
            return Err(CommandError::status(
                exit_codes::USAGE,
                "--observations-dir applies to a manifest.toml target only",
            ));
        }
        match scenario_factory(target) {
            Some(factory) => {
                if let Some(path) = save_path.as_deref() {
                    // A bare scenario names no regions, so neither
                    // side of the round trip observes any.
                    save_baseline(&factory, target, path, &[])?;
                    Ok(CommandExitCode::SUCCESS)
                } else if let Some(path) = against_path.as_deref() {
                    compare_against_baseline(&factory, target, path, mode, format)
                } else {
                    run_compare(&factory, target, mode, format)?;
                    Ok(CommandExitCode::SUCCESS)
                }
            }
            None => Err(CommandError::failed(format!(
                "unknown scenario: {target}\navailable: {}",
                SCENARIOS.join(", ")
            ))),
        }
    }
}
