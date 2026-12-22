//! The committed `pup.tsv` and `kernel.tsv`, compiled in once for every
//! command that reads them.

use cellgov_archive::{PupRow, PupTsvError};
use cellgov_install::manifest::{sha256_of, Sha256};
use cellgov_lv2_archive::{self as archive};

const PUP_TSV: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/reference/lv2/tables/pup.tsv"
));

pub(crate) const KERNEL_TSV: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/reference/lv2/tables/kernel.tsv"
));

/// The compiled-in `pup.tsv` does not parse or breaks a row invariant.
#[derive(Debug, thiserror::Error)]
#[error("compiled pup.tsv: {0}")]
pub(crate) struct CommittedPupError(#[from] PupTsvError);

/// Loads and validates the compiled-in `pup.tsv` rows.
///
/// # Errors
///
/// Returns [`CommittedPupError`] if the table fails to parse or breaks a row invariant.
pub(crate) fn committed_pup_rows() -> Result<Vec<PupRow>, CommittedPupError> {
    Ok(cellgov_archive::checked_pup_rows(PUP_TSV)?)
}

/// Why [`check_committed_kernel`] refuses a kernel ELF.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CommittedKernelError {
    #[error("parse compiled kernel.tsv: {source}")]
    KernelTable {
        #[source]
        source: cellgov_archive::ArchiveError,
    },
    #[error(transparent)]
    Verdict(#[from] archive::KernelElfError),
}

/// Refuses `elf` unless `kernel.tsv` names it as the kernel of
/// `pup_sha256`.
///
/// # Errors
///
/// - Returns [`CommittedKernelError::KernelTable`] if the compiled table is invalid.
/// - Returns [`CommittedKernelError::Verdict`] if the kernel does not match the archive entry for `pup_sha256`.
pub(crate) fn check_committed_kernel(
    pup_sha256: &str,
    elf: &[u8],
) -> Result<(), CommittedKernelError> {
    let kernels = cellgov_archive::parse(&archive::KERNEL, KERNEL_TSV)
        .and_then(|table| archive::kernel_rows(&table))
        .map_err(|source| CommittedKernelError::KernelTable { source })?;
    let elf_sha256 = Sha256(sha256_of(elf)).to_hex();
    Ok(archive::check_kernel_elf(
        &kernels,
        pup_sha256,
        &elf_sha256,
    )?)
}
