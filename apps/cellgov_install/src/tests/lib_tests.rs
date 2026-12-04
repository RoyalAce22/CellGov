//! On-disk layout sizes of the PUP and SCE header structs.

use super::*;

/// Each row: label, the struct's `size_of`, its on-disk size.
const SIZES: &[(&str, usize, usize)] = &[
    (
        "pup_header_size_is_0x30",
        std::mem::size_of::<pup::PupHeader>(),
        0x30,
    ),
    (
        "pup_entry_size_is_0x20",
        std::mem::size_of::<pup::PupFileEntry>(),
        0x20,
    ),
    (
        "sce_header_size_is_0x20",
        std::mem::size_of::<sce::SceContainerHeader>(),
        0x20,
    ),
    (
        "metadata_info_size_is_0x40",
        std::mem::size_of::<sce::MetadataKeyEnvelope>(),
        0x40,
    ),
    (
        "metadata_header_size_is_0x20",
        std::mem::size_of::<sce::EncryptedMetadataDirectory>(),
        0x20,
    ),
    (
        "metadata_section_header_size_is_0x30",
        std::mem::size_of::<sce::EncryptedSectionDescriptor>(),
        0x30,
    ),
];

#[test]
fn every_header_struct_has_its_on_disk_size() {
    assert_eq!(SIZES.len(), 6);
    for &(label, got, want) in SIZES {
        assert_eq!(got, want, "{label}: size {got:#x}, want {want:#x}");
    }
}
