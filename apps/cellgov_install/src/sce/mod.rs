//! Parses SCE containers. The `decrypt` feature opens packages and SELF
//! images with operator-supplied keys.
//! Reconstructed ELF images do not retain the original signatures.

#[cfg(feature = "decrypt")]
mod decrypt;
mod elf;
mod error;
mod raw;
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

#[cfg(test)]
#[path = "tests/program_identification_tests.rs"]
mod program_identification_tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/lv1_program_type_tests.rs"]
mod lv1_program_type_tests;
