//! Parses SCE containers. The `decrypt` feature opens packages and SELF
//! images with operator-supplied keys.
//! Reconstructed ELF images do not retain the original signatures.

#[cfg(feature = "decrypt")]
mod decrypt;
mod elf;
mod error;
mod raw;
#[cfg(feature = "decrypt")]
mod segment;
mod trace;

#[cfg(feature = "decrypt")]
pub use decrypt::{decrypt_package, decrypt_sce_sections, decrypt_self_to_elf};
pub use elf::mask_non_semantic_elf_bytes;
pub use error::SceError;
pub use raw::{
    parse_control_flags1, parse_program_authority_id, parse_program_identification,
    parse_sce_header, EncryptedMetadataDirectory, EncryptedSectionDescriptor, MetadataKeyEnvelope,
    ProgramIdentification, SceContainerHeader,
};
pub use trace::{section_trace_enabled, ENV_FW_DEBUG};

#[cfg(feature = "decrypt")]
pub use segment::{decrypt_self_segment, self_segment_capability};

/// Whether this build can decrypt. Without the `decrypt` feature,
/// [`self_segment_capability`] and [`decrypt_self_segment`] return
/// [`SceError::DecryptFeatureDisabled`] for each SELF.
pub const CAN_DECRYPT: bool = cfg!(feature = "decrypt");

/// Refuses each SELF, because this build has no `decrypt` feature.
///
/// # Errors
///
/// Returns [`SceError::DecryptFeatureDisabled`].
#[cfg(not(feature = "decrypt"))]
pub fn self_segment_capability(
    _headers: &[u8],
    _segment: u16,
    _keys: &crate::keys::KeyVault,
) -> Result<Option<[u8; cellgov_ps3_abi::format::sce::SCE_CAPABILITY_SIZE]>, SceError> {
    Err(SceError::DecryptFeatureDisabled)
}

/// Refuses each SELF, because this build has no `decrypt` feature.
///
/// # Errors
///
/// Returns [`SceError::DecryptFeatureDisabled`].
#[cfg(not(feature = "decrypt"))]
pub fn decrypt_self_segment(
    _headers: &[u8],
    _segment: u16,
    _data: &[u8],
    _keys: &crate::keys::KeyVault,
) -> Result<Vec<u8>, SceError> {
    Err(SceError::DecryptFeatureDisabled)
}

#[cfg(all(test, feature = "decrypt"))]
pub(crate) use decrypt::decrypt_envelope;
#[cfg(feature = "decrypt")]
pub(crate) use decrypt::{decrypt_sections_from_envelope, open_envelope_with};
#[cfg(feature = "decrypt")]
pub(crate) use elf::{assemble_elf_from_sections, inner_elf_segment_file_sizes};
pub(crate) use raw::find_supplemental_body;
#[cfg(feature = "decrypt")]
pub(crate) use raw::retail_revision;

#[cfg(test)]
#[path = "tests/sce_tests.rs"]
mod tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/inflate_bound_tests.rs"]
mod inflate_bound_tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/segment_tests.rs"]
mod segment_tests;

#[cfg(test)]
#[path = "tests/program_identification_tests.rs"]
mod program_identification_tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/lv1_program_type_tests.rs"]
mod lv1_program_type_tests;
