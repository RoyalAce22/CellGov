//! Shared arrange and assert steps for the census emitter tests.

use cellgov_archive::PupRow;
use cellgov_lv2_archive::{self as archive, KernelElfError};

use crate::lv2_tables::CommittedKernelError;

/// A committed `pup.tsv` row that `kernel.tsv` holds no row for.
pub(crate) fn pup_with_no_kernel_row() -> PupRow {
    let table = cellgov_archive::parse(&archive::KERNEL, crate::lv2_tables::KERNEL_TSV)
        .expect("compiled kernel table");
    let kernels = archive::kernel_rows(&table).expect("compiled kernel rows");
    crate::lv2_tables::committed_pup_rows()
        .expect("compiled PUP table")
        .into_iter()
        .find(|pup| kernels.iter().all(|row| row.pup_sha256 != pup.pup_sha256))
        .expect("pup.tsv holds a PUP with no kernel row")
}

/// Checks that the refusal gives the operator the recovery command.
pub(crate) fn assert_no_kernel_row_message(error: &dyn std::fmt::Display, pup: &PupRow) {
    assert_eq!(
        error.to_string(),
        format!(
            "PUP {} has no kernel.tsv row; run lv2-census for it first",
            pup.pup_sha256
        )
    );
}

/// True when `error` is the missing-kernel-row verdict for `pup`.
pub(crate) fn is_no_kernel_row(error: &CommittedKernelError, pup: &PupRow) -> bool {
    matches!(
        error,
        CommittedKernelError::Verdict(KernelElfError::NoKernelRow { pup_sha256 })
            if *pup_sha256 == pup.pup_sha256
    )
}
