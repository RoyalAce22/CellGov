//! The arguments of `dev disasm`, and the exit code of each disassembly and stream error.

use std::io::Write;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::value;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::SCE_INPUT_USAGE_NOTE;
use crate::commands::dev::disasm_count::disasm_count;

use super::stream::StreamError;
use super::{alignment, stream};

/// The outcomes `dev disasm` has beyond the shared 0-5 contract.
const EXIT_CODES: &str = "Exit codes particular to this command:
  20   at least one word decoded to no instruction
  141  stdout was closed by a downstream reader";

/// Process exit code when at least one word fails to decode.
const DECODE_ERROR_EXIT_CODE: i32 = exit_codes::command_specific(20);

pub(crate) const EXAMPLES: Examples = Examples {
    path: "dev disasm",
    lines: &[
        "cellgov dev disasm vfs/dev_hdd0/game/NPUA80001/USRDIR/EBOOT.BIN --vaddr 0x10381ce8",
        "cellgov dev disasm dumps/flow.elf --vaddr 0x10000 --count 64 --symbolize",
    ],
};

/// `cellgov dev disasm`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{SCE_INPUT_USAGE_NOTE}

{EXIT_CODES}"))]
pub(crate) struct DisasmArgs {
    /// Guest ELF, PRX, or SELF.
    #[arg(value_name = "ELF")]
    pub elf_path: String,
    /// Virtual address to start at; must be 4-byte aligned.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u64)]
    pub vaddr: u64,
    /// Instruction count.
    #[arg(long, value_name = "N", default_value_t = 16, value_parser = disasm_count)]
    pub count: usize,
    /// Build the OPD function map and annotate branch targets.
    #[arg(long)]
    pub symbolize: bool,
}

impl ReadsGlobals for DisasmArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(crate) fn run(parsed: &DisasmArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    alignment::check_alignment(parsed.vaddr)
        .map_err(|error| CommandError::status(exit_codes::USAGE, error.to_string()))?;
    let vfs_root = crate::cli::title::resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    let raw = crate::cli::self_load::load_file(&parsed.elf_path)?;
    // Transparently decrypt an SCE/SELF wrapper (including NPDRM
    // EBOOTs); plaintext ELF input passes through unchanged.
    let elf_bytes = crate::cli::self_load::decrypt_ppu_self(&raw, &parsed.elf_path, &vfs_root)?;
    let segments = cellgov_ppu::loader::checked_pt_loads(&elf_bytes)
        .map_err(|error| CommandError::failed(error.to_string()))?;

    let symbols = if parsed.symbolize {
        let mut map = cellgov_ppu::funcmap::build(&elf_bytes)
            .map_err(|error| CommandError::failed(format!("disasm --symbolize: {error}")))?;
        map.resolve_nids();
        Some(map)
    } else {
        None
    };

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let stats = match stream::disassemble(
        &elf_bytes,
        &segments,
        parsed.vaddr,
        parsed.count,
        symbols.as_ref(),
        &mut out,
    ) {
        Ok(s) => s,
        Err(StreamError::BadVaddr(error)) => {
            return Err(CommandError::failed(error.message()));
        }
        Err(StreamError::Io(e)) if e.kind() == std::io::ErrorKind::BrokenPipe => {
            return Ok(CommandExitCode::new(exit_codes::BROKEN_PIPE));
        }
        Err(StreamError::Io(error)) => {
            return Err(CommandError::failed(format!(
                "disasm: stdout write: {error}"
            )));
        }
    };

    if let Err(e) = out.flush() {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            return Ok(CommandExitCode::new(exit_codes::BROKEN_PIPE));
        }
        return Err(CommandError::failed(format!("disasm: stdout flush: {e}")));
    }

    // A boundary marker does not count as a decode error.
    if stats.decode_errors > 0 {
        return Ok(CommandExitCode::new(DECODE_ERROR_EXIT_CODE));
    }
    Ok(CommandExitCode::SUCCESS)
}
