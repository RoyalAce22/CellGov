//! Independent reference checks and finding artifact storage.

use std::path::Path;

use cellgov_fuzz::artifact::{
    ArtifactReference, ArtifactReplayError, ArtifactStoreError, FuzzFindingArtifact,
};
use cellgov_fuzz::FuzzTarget;

use super::error::FuzzCliError;

/// Reads the `--reference` file and holds it against the interpreter;
/// see [`ArtifactReference::checked`].
pub(super) fn read_reference(
    path: &Path,
    target: FuzzTarget,
) -> Result<ArtifactReference, FuzzCliError> {
    let json = std::fs::read_to_string(path).map_err(|source| FuzzCliError::Read {
        what: "reference",
        path: path.to_path_buf(),
        source,
    })?;
    ArtifactReference::checked(&json, target).map_err(|error| match error {
        ArtifactReplayError::ReferenceMismatch => FuzzCliError::ReferenceMismatch,
        ArtifactReplayError::PpuReference(source) => FuzzCliError::PpuReference(source),
        ArtifactReplayError::SpuReference(source) => FuzzCliError::SpuReference(source),
        ArtifactReplayError::Artifact(source) => FuzzCliError::Artifact(source),
        other => FuzzCliError::ArtifactReplay(other),
    })
}

/// Stores a finding artifact.
///
/// # Errors
///
/// A path without a parent returns `FuzzCliError::Invalid`.
/// Other storage refusals retain the artifact so the caller can identify the case.
pub(super) fn persist_finding(
    path: &Path,
    artifact: FuzzFindingArtifact,
) -> Result<(), FuzzCliError> {
    artifact
        .store(path)
        .map_err(|error| store_refusal(path, error, Box::new(artifact)))
}

pub(super) fn store_refusal(
    path: &Path,
    error: ArtifactStoreError,
    artifact: Box<FuzzFindingArtifact>,
) -> FuzzCliError {
    let path = path.to_path_buf();
    match error {
        ArtifactStoreError::NoParent => FuzzCliError::Invalid("artifact path has no parent"),
        ArtifactStoreError::Encoding(source) => FuzzCliError::ArtifactEncoding { source, artifact },
        ArtifactStoreError::Write { source, .. } => FuzzCliError::ArtifactWrite {
            path,
            source,
            artifact,
        },
        ArtifactStoreError::Collision { .. } => FuzzCliError::ArtifactCollision { path, artifact },
        ArtifactStoreError::ReductionNotStored { stored, .. } => {
            FuzzCliError::ArtifactReductionNotStored {
                path,
                stored,
                artifact,
            }
        }
    }
}
