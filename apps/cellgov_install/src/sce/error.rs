/// Why SCE/SELF parsing or decryption failed.
#[derive(Debug, thiserror::Error)]
pub enum SceError {
    /// Buffer is too small for a fixed-size structure.
    #[error("SCE: {what} too small ({got} bytes, need {need})")]
    TooSmall {
        /// Name of the structure that was being read.
        what: &'static str,
        /// Bytes available in the input buffer.
        got: usize,
        /// Bytes required to read the structure.
        need: usize,
    },
    /// SCE container magic mismatch.
    #[error("SCE: bad magic 0x{got:08x}")]
    BadMagic {
        /// Magic word actually read at file offset 0.
        got: u32,
    },
    /// The key vault holds no APP keyset for the SELF revision.
    #[error(
        "SCE: no APP key configured for SELF revision 0x{revision:04x}; check `cellgov keys show`"
    )]
    NoAppKey {
        /// SELF revision (low 15 bits of `revision_flags`) the vault has no APP key for.
        revision: u16,
    },
    /// The key vault holds no NPDRM keyset for the SELF revision.
    #[error("SCE: no NPDRM key configured for SELF revision 0x{revision:04x}; check `cellgov keys show`")]
    NoNpdrmKey {
        /// SELF revision (low 15 bits of `revision_flags`) the vault has no NPDRM key for.
        revision: u16,
    },
    /// The vault holds no LV2 keyset.
    #[error("SCE: no LV2 key configured; the kernel names firmware version {}; check `cellgov keys show`", crate::keys::version_label(*version))]
    NoLv2Key {
        /// The version word of the kernel's program identification header.
        version: u64,
    },
    /// The vault holds no LV1 keyset.
    #[error("SCE: no LV1 key configured; the hypervisor names firmware version {}; check `cellgov keys show`", crate::keys::version_label(*version))]
    NoLv1Key {
        /// The version word of the hypervisor's program identification
        /// header.
        version: u64,
    },
    /// Several vault keysets were tried for the revision and none
    /// passed the envelope's padding self-check.
    #[error("SCE: none of the {tried} {class} keysets in the vault opens the envelope of the container at key revision 0x{revision:04x} (wrong key material, or a wrong RAP for an NPDRM title)")]
    NoCandidateOpensEnvelope {
        /// `APP`, `NPDRM`, `LV2`, or `SCE package`.
        class: &'static str,
        /// Key revision (low 15 bits of `revision_flags`) the
        /// candidates were tried against.
        revision: u16,
        /// How many keysets were tried.
        tried: usize,
    },
    /// The vault's RAP permutation table is not a permutation of
    /// 0..15, so no klicensee can be derived through it.
    #[error("SCE: the vault's rap_pbox is not a permutation of 0..15 (entry {index} is past 15 or repeats an earlier entry); check `cellgov keys show`")]
    RapPboxNotAPermutation {
        /// Zero-based position of the first entry that breaks the
        /// permutation.
        index: usize,
    },
    /// The key vault lacks a value this decrypt needs.
    #[error("{0}")]
    Keys(#[source] Box<crate::keys::KeyVaultError>),
    /// SELF's ELF header offset is outside the buffer.
    #[error("SCE: {what} offset out of range")]
    HeaderOffsetOutOfRange {
        /// Name of the SELF sub-header whose offset escaped the buffer.
        what: &'static str,
    },
    /// Inner ELF header magic word is not `\x7fELF`.
    #[error("SCE: inner ELF header has bad magic 0x{got:08x}")]
    InnerElfBadMagic {
        /// Magic word read at the inner ELF header offset.
        got: u32,
    },
    /// ELF EI_CLASS is not ELFCLASS64.
    #[error("SCE: SELF ELF header is not ELFCLASS64 (EI_CLASS=0x{got:02x})")]
    BadElfClass {
        /// `EI_CLASS` byte read from the inner ELF header.
        got: u8,
    },
    /// ELF64 header field size disagrees with the architectural constant.
    /// `e_phentsize` must be 0x38 (size of `Elf64_Phdr`); `e_shentsize`
    /// must be 0x40 (size of `Elf64_Shdr`).
    #[error("SCE: inner ELF {what} = 0x{got:04x}, expected 0x{expected:04x}")]
    BadElfEntSize {
        /// Name of the entsize field that disagreed (`e_phentsize` /
        /// `e_shentsize`).
        what: &'static str,
        /// Value read from the inner ELF header.
        got: u16,
        /// Architectural constant for ELF64.
        expected: u16,
    },
    /// AES-256-CBC key-envelope decrypt failed.
    #[error("SCE: AES-256-CBC decrypt failed")]
    AesCbcDecryptFailed,
    /// Key-envelope padding did not decrypt to zero (likely wrong ERK/RIV).
    #[error("SCE: MetadataKeyEnvelope padding validation failed (wrong key?)")]
    KeyEnvelopePadding,
    /// Decrypted metadata directory is shorter than its header.
    #[error("SCE: decrypted metadata too small for header")]
    MetadataTooSmall,
    /// Metadata directory headers extend past the directory buffer.
    #[error("SCE: metadata headers truncated: need {needed} bytes, have {have}")]
    MetadataHeadersTruncated {
        /// Bytes required by the section + key-table layout the directory header claims.
        needed: usize,
        /// Bytes actually present in the decrypted directory buffer.
        have: usize,
    },
    /// Section's encrypted payload extends past the file.
    #[error("SCE: section {index} extends past file end")]
    SectionPastFile {
        /// Zero-based section index that escapes the input buffer.
        index: usize,
    },
    /// Section's key/iv slot index is outside the data-keys table.
    #[error("SCE: section {index} key/iv index out of range")]
    SectionKeyIvIndexOutOfRange {
        /// Zero-based section index with the bad slot index.
        index: usize,
    },
    /// Unknown encryption_kind in section header.
    #[error(
        "SCE: section {index} has unknown encryption_kind {got} (expected 1=plain or 3=aes128-ctr)"
    )]
    UnknownEncryptionKind {
        /// Zero-based section index whose `encryption_kind` was not recognized.
        index: usize,
        /// Raw `encryption_kind` value read from the section descriptor.
        got: u32,
    },
    /// zlib decompress failed for a section.
    #[error("SCE: zlib decompress failed for section {index}: {source}")]
    ZlibDecompress {
        /// Zero-based section index whose decompression failed.
        index: usize,
        /// Underlying `flate2` error.
        #[source]
        source: std::io::Error,
    },
    /// Section's zlib stream inflates past the size its destination
    /// program segment declares.
    #[error("SCE: section {index} inflates past program segment {prog_idx} p_filesz {p_filesz}")]
    SectionInflatesPastSegment {
        /// Zero-based section index whose inflate output overran.
        index: usize,
        /// Program-header index the section targets.
        prog_idx: usize,
        /// `p_filesz` declared by the destination program header.
        p_filesz: usize,
    },
    /// The sections without a program-header size produce more
    /// plaintext than the container header declares.
    #[error("SCE: section {index} takes the sections' output past the 0x{plaintext_size:x} plaintext bytes the container header declares")]
    SectionsPastPlaintextSize {
        /// Zero-based index of the section whose output crossed the size.
        index: usize,
        /// Plaintext size the container header declares.
        plaintext_size: u64,
    },
    /// The host cannot allocate a buffer at the bound on a section's output.
    #[error("SCE: section {index} may inflate to 0x{size:x} bytes, which cannot be allocated")]
    SectionOutputTooLarge {
        /// Zero-based index of the section.
        index: usize,
        /// Bound on the section's output, in bytes.
        size: usize,
    },
    /// Unknown compression_kind in section header.
    #[error("SCE: section {index} has unknown compression_kind {got} (expected 1=none or 2=zlib)")]
    UnknownCompressionKind {
        /// Zero-based section index whose `compression_kind` was not recognized.
        index: usize,
        /// Raw `compression_kind` value read from the section descriptor.
        got: u32,
    },
    /// The program segment index of a section, or of a request, is not below
    /// e_phnum.
    #[error("SCE: program segment index {prog_idx} >= e_phnum {e_phnum}")]
    SectionProgramIndexOutOfRange {
        /// The index that the section descriptor or the request gives.
        prog_idx: usize,
        /// ELF program-header count read from the inner ELF.
        e_phnum: usize,
    },
    /// Section size disagrees with phdr p_filesz.
    #[error("SCE: section for program segment {prog_idx} has {got} bytes but phdr p_filesz is {expected}")]
    SectionSizeMismatch {
        /// Program-header index the mismatched section targets.
        prog_idx: usize,
        /// Decrypted+decompressed section length.
        got: usize,
        /// `p_filesz` declared by the program header.
        expected: usize,
    },
    /// Section would write past the reconstructed ELF buffer.
    #[error("SCE: section for program segment {prog_idx} (offset 0x{offset:x}, size 0x{size:x}) exceeds reconstructed ELF size 0x{elf_size:x}")]
    SectionPastReconstructedElf {
        /// Program-header index the offending section targets.
        prog_idx: usize,
        /// `p_offset` of the destination program segment.
        offset: usize,
        /// `p_filesz` of the destination program segment.
        size: usize,
        /// Total size of the reconstructed ELF buffer.
        elf_size: usize,
    },
    /// Image size the SELF's program headers imply cannot be allocated.
    #[error("SCE: reconstructed ELF size 0x{elf_size:x} cannot be allocated")]
    ReconstructedElfTooLarge {
        /// Largest `p_offset + p_filesz` extent the program headers declare.
        elf_size: usize,
    },
    /// Reconstructed ELF has bad magic.
    #[error("SCE: reconstructed ELF has bad magic 0x{got:08x}")]
    ReconstructedBadMagic {
        /// Magic word read from the reconstructed ELF at offset 0.
        got: u32,
    },
    /// Decrypted package contained no usable section.
    #[error("SCE: no usable section found in decrypted package")]
    NoUsableSection,
    /// NPDRM klicensee lookup returned `None` for the named title.
    #[error("SCE: no RAP/klicensee for NPDRM title {content_id}")]
    NoRapForNpdrmTitle {
        /// `content_id` from the NPD supplemental header.
        content_id: String,
    },
    /// The NPDRM klicensee lookup refused the title's RAP file.
    #[error("SCE: RAP for NPDRM title {content_id}: {source}")]
    RapRead {
        /// `content_id` from the NPD supplemental header.
        content_id: String,
        /// Why the reader refused the RAP file.
        #[source]
        source: crate::npdrm::RapReadError,
    },
    /// SELF is NPDRM-wrapped but the caller declared an APP-only key
    /// policy, so no klicensee is available to open it.
    #[error("SCE: SELF is NPDRM-wrapped (content_id {content_id}, license {license}); the caller's key policy is APP-only, so klicensee resolution is out of reach")]
    NpdrmUnderAppOnlyPolicy {
        /// `content_id` from the NPD supplemental header.
        content_id: String,
        /// Validated `license` wire value (1 = Network, 2 = Local,
        /// 3 = Free); an out-of-range one surfaces as
        /// [`SceError::NpdrmBadLicense`] instead.
        license: u32,
    },
    /// NPDRM license value is not 1, 2, or 3.
    #[error("SCE: NPDRM license value {got} is not 1, 2, or 3")]
    NpdrmBadLicense {
        /// Raw `license` field (u32 BE on the wire).
        got: u32,
    },
    /// SELF carries the debug/fself flag (high bit of `revision_flags`);
    /// neither decrypt path handles unencrypted SELFs.
    #[error("SCE: SELF is flagged debug/fself (revision_flags=0x{revision_flags:04x}); unencrypted SELFs are not in scope for the decrypt paths")]
    DebugSelfUnsupported {
        /// Raw `revision_flags` field from the SCE container header.
        revision_flags: u16,
    },
    /// The program identification header names a program type that is not
    /// the type of an application.
    #[error("SCE: SELF has program type {program_type}, not the type of an application")]
    NotAnApplication {
        /// The program type.
        program_type: u32,
    },
    /// The metadata does not hold exactly one section for the segment.
    #[error("SCE: the metadata does not hold one section for program segment {segment}")]
    SegmentSections {
        /// The index of the program segment.
        segment: u16,
    },
    /// The encrypted bytes of a segment have another size than the
    /// metadata gives.
    #[error("SCE: program segment {segment} has {got} encrypted bytes, and its metadata gives {expected}")]
    SegmentPayloadSize {
        /// The index of the program segment.
        segment: u16,
        /// The number of encrypted bytes.
        got: usize,
        /// The number that the metadata gives.
        expected: u64,
    },
    /// The metadata gives no digest for the segment.
    #[error("SCE: the metadata gives no digest for program segment {segment}")]
    SegmentNotHashed {
        /// The index of the program segment.
        segment: u16,
    },
    /// The metadata puts the segment's digest, or the digest's key, past the
    /// data-key table.
    #[error("SCE: the digest slots of program segment {segment} pass the data-key table")]
    SegmentDigestSlotOutOfRange {
        /// The index of the program segment.
        segment: u16,
    },
    /// The segment does not match the digest in the metadata.
    #[error("SCE: program segment {segment} does not match its digest")]
    SegmentDigest {
        /// The index of the program segment.
        segment: u16,
    },
    /// SCE-wrapped input in a build compiled without the `decrypt` feature.
    #[error("SCE: the image is SCE-wrapped, and this build was compiled without the `decrypt` cargo feature; supply a plaintext ELF or rebuild with `--features decrypt`")]
    DecryptFeatureDisabled,
}

impl SceError {
    /// A refusal every SCE-wrapped image in the run answers the same:
    /// the vault did not load, or holds no keyset for the image's class
    /// and revision.
    pub fn is_key_vault_refusal(&self) -> bool {
        matches!(
            self,
            SceError::Keys(_)
                | SceError::NoAppKey { .. }
                | SceError::NoNpdrmKey { .. }
                | SceError::NoLv2Key { .. }
                | SceError::NoLv1Key { .. }
                | SceError::RapPboxNotAPermutation { .. }
        )
    }
}

impl From<crate::keys::KeyVaultError> for SceError {
    fn from(e: crate::keys::KeyVaultError) -> Self {
        SceError::Keys(Box::new(e))
    }
}

#[cfg(test)]
#[path = "tests/key_vault_refusal_tests.rs"]
mod tests;
