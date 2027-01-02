//! The commands, in one directory for each noun and one file for each verb.

pub(crate) mod boot;
pub(crate) mod dev;
pub(crate) mod diff;
pub(crate) mod explore;
pub(crate) mod firmware;
pub(crate) mod keys;
pub(crate) mod log;
pub(crate) mod ps3;
pub(crate) mod scenario;
pub(crate) mod self_cmd;
mod status;
pub(crate) mod store_args;
pub(crate) mod title;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use boot::BootCommand;
use dev::DevCommand;
use diff::DiffCommand;
use explore::ExploreArgs;
use firmware::FirmwareCommand;
use keys::KeysCommand;
use log::LogCommand;
use ps3::Ps3Command;
use scenario::ScenarioCommand;
use self_cmd::SelfCommand;
use title::TitleCommand;

/// The top-level nouns.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum Command {
    /// What this machine holds, and which cells have an anchor.
    Status(status::StatusArgs),
    /// Installed PS3 system software.
    #[command(subcommand)]
    Firmware(FirmwareCommand),
    /// Installed games and their updates.
    #[command(subcommand)]
    Title(TitleCommand),
    /// The operator's key vault.
    #[command(subcommand)]
    Keys(KeysCommand),
    /// Operations on a SELF outside the store.
    #[command(subcommand)]
    #[command(name = "self")]
    SelfCmd(SelfCommand),
    /// Boot a title through the deterministic runtime.
    #[command(subcommand, after_help = FIRMWARE_SELECTION)]
    Boot(BootCommand),
    /// The logs of the last boots.
    #[command(subcommand)]
    Log(LogCommand),
    /// Compare two runs.
    #[command(subcommand)]
    Diff(DiffCommand),
    /// Explore a scenario's schedule space.
    Explore(ExploreArgs),
    /// Run a synthetic SPU/PPU scenario.
    #[command(subcommand)]
    Scenario(ScenarioCommand),
    /// Run a microtest on a retail PS3 and capture what it observes.
    #[command(subcommand)]
    Ps3(Ps3Command),
    /// Maintainer tooling.
    #[command(subcommand)]
    Dev(DevCommand),
}

impl ReadsGlobals for Command {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Status(args) => args.globals_read(),
            Self::Firmware(command) => command.globals_read(),
            Self::Title(command) => command.globals_read(),
            Self::Keys(command) => command.globals_read(),
            Self::SelfCmd(command) => command.globals_read(),
            Self::Boot(command) => command.globals_read(),
            Self::Log(command) => command.globals_read(),
            Self::Diff(command) => command.globals_read(),
            Self::Explore(args) => args.globals_read(),
            Self::Scenario(command) => command.globals_read(),
            Self::Ps3(command) => command.globals_read(),
            Self::Dev(command) => command.globals_read(),
        }
    }
}

/// How every boot-family command picks its firmware.
const FIRMWARE_SELECTION: &str = "Firmware selection:
  --fw names an installed version and outranks the record. Without it,
  a disc title boots the firmware its install record says it shipped
  with. When the store does not hold that version, it refuses by name.
  Any other title, and a disc whose record names none, boots the only
  installed firmware. With none or several installed, the store
  refuses. A disc record names none when:
    - the disc carried no update package;
    - the install declined it;
    - the record is older than the field.
  Nothing prompts. --firmware-dir names a tree outside the store and
  marks the run unmanaged.";

/// The examples of the root and of each noun.
pub(crate) const EXAMPLES: &[&[Examples]] = &[
    &[
        Examples {
            path: "",
            lines: &[
                "cellgov title install dumps/NPUA80001/flow.pkg --rap dumps/NPUA80001/flow.rap",
                "cellgov boot bench --title flow --fw 4.93",
                "cellgov diff observations cellgov.json rpcs3.json",
            ],
        },
        status::EXAMPLES,
    ],
    firmware::EXAMPLES,
    title::EXAMPLES,
    keys::EXAMPLES,
    self_cmd::EXAMPLES,
    boot::EXAMPLES,
    log::EXAMPLES,
    diff::EXAMPLES,
    explore::EXAMPLES,
    scenario::EXAMPLES,
    ps3::EXAMPLES,
    dev::EXAMPLES,
    dev::fuzz::EXAMPLES,
    dev::reference::EXAMPLES,
    dev::reference::lv1::EXAMPLES,
    dev::reference::lv2::EXAMPLES,
    dev::reference::facts::EXAMPLES,
    dev::reference::facts::tag::EXAMPLES,
];

pub(crate) fn run(command: &Command, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    match command {
        Command::Status(args) => status::run(args, globals),
        Command::Firmware(command) => firmware::run(command, globals),
        Command::Title(command) => title::run(command, globals),
        Command::Keys(command) => keys::run(command, globals),
        Command::SelfCmd(command) => self_cmd::run(command, globals),
        Command::Boot(command) => boot::run(command, globals),
        Command::Log(command) => log::run(command, globals),
        Command::Diff(command) => diff::run(command, globals),
        Command::Explore(args) => explore::run(args, globals),
        Command::Scenario(command) => scenario::run(command, globals),
        Command::Ps3(command) => ps3::run(command, globals),
        Command::Dev(command) => dev::run(command, globals),
    }
}
