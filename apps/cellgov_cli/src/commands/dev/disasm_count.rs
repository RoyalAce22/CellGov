//! The bounded `--count` of `dev disasm` and `dev spu-disasm`.

use crate::cli::args::CliArgError;
use crate::cli::parse::value;

/// Caps a disassembly request at 65,536 instruction words (256 KiB).
pub(crate) const MAX_DISASM_COUNT: usize = 1 << 16;

pub(super) fn disasm_count(s: &str) -> Result<usize, CliArgError> {
    value::bounded_count(s, "count", MAX_DISASM_COUNT)
}
