//! A cleanup that cannot discard the firmware staging root keeps the
//! pre-commit fault and names the residue.

use super::*;
use crate::scratch_dir::scratch;

#[test]
fn a_cleanup_that_cannot_discard_the_staging_root_names_the_residue() {
    let out = scratch();
    // A regular file at the staging path: `remove_dir_all` refuses it
    // with something other than NotFound, the shape of a cleanup that
    // leaves residue behind.
    let staging = out.join("not-a-staging-dir");
    std::fs::write(&staging, b"x").unwrap();

    let err = run_or_clean::<(), _>(&staging, FirmwareInstallError::staging_residue, || {
        Err(FirmwareInstallError::ProducedNothing { packages: 3 })
    })
    .expect_err("the pre-commit fault still fails the install");
    let FirmwareInstallError::StagingResidue { path, cause, .. } = &err else {
        panic!("expected StagingResidue, got {err:?}");
    };
    assert_eq!(path, &staging);
    assert!(
        matches!(
            **cause,
            FirmwareInstallError::ProducedNothing { packages: 3 }
        ),
        "the original fault survives the wrap"
    );
    let rendered = err.to_string();
    assert!(
        rendered.starts_with(&cause.to_string()),
        "names the fault: {rendered}"
    );
    assert!(
        rendered.contains("could not be discarded"),
        "names the residue: {rendered}"
    );
}
