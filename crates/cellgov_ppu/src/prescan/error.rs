//! Typed errors surfaced by [`super::scan_elf_text`].

use crate::loader::LoadError;

/// Why the ELF-text walk could not run.
///
/// A valid ELF with no PF_X segment is not an error: it returns an
/// empty report.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PrescanError {
    /// The loader could not parse the ELF program-header table.
    #[error("prescan: ELF parse failed: {0}")]
    Loader(#[from] LoadError),
    /// The section-header table is present (`e_shoff != 0`) but
    /// malformed: undersized entries, an out-of-range slot, or a
    /// section whose `sh_offset + sh_size` exceeds the file. A
    /// stripped binary (`e_shoff == 0`) takes the segment walk instead.
    #[error("prescan: ELF section-header table malformed")]
    MalformedSectionTable,
}
