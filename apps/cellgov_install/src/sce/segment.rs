//! Decrypts one program segment of an application SELF from the SELF's
//! headers and the encrypted bytes of the segment.
//!
//! [`super::decrypt_self_to_elf`] needs the whole file. The functions here
//! serve a loader that holds the headers first and reads the segment later.
//! They also check the segment's digest, which the metadata holds together
//! with the digest's key.
//!
//! They do not check the signature over the headers.

#![deny(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_lossless
)]

use hmac::{Hmac, Mac};
use sha1::Sha1;

use cellgov_ps3_abi::format::sce::{
    SCE_CAPABILITY_SIZE, SCE_METADATA_KIND_CAPABILITY, SCE_SECTION_DIGEST_SIZE,
    SCE_SECTION_DIGEST_SLOTS_SIZE, SCE_SECTION_HASH_HMAC_SHA1, SCE_SECTION_KIND_PHDR,
    SELF_PROGRAM_TYPE_APP,
};

use super::decrypt::{expand_payload, open_app_envelope, open_directory, MetadataDirectory};
use super::elf::inner_elf_segment_file_sizes;
use super::error::SceError;
use super::raw::{find_record, parse_program_identification, retail_revision};
use super::EncryptedSectionDescriptor;
use crate::keys::KeyVault;
use crate::npdrm::find_npd_header_info;

/// A segment whose metadata the keys opened.
struct OpenSegment {
    directory: MetadataDirectory,
    /// The section's index in the directory.
    index: usize,
    section: EncryptedSectionDescriptor,
    /// `p_filesz` of the segment's program header.
    file_size: usize,
}

/// Opens the metadata of the program segment `segment` of the SELF whose
/// headers are `headers`.
fn open(headers: &[u8], segment: u16, keys: &KeyVault) -> Result<OpenSegment, SceError> {
    let (hdr, revision) = retail_revision(headers)?;
    if let Some(npd) = find_npd_header_info(headers)? {
        return Err(SceError::NpdrmUnderAppOnlyPolicy {
            content_id: npd.content_id,
            license: npd.license as u32,
        });
    }
    let program_type = parse_program_identification(headers)?.program_type;
    if program_type != SELF_PROGRAM_TYPE_APP {
        return Err(SceError::NotAnApplication { program_type });
    }
    let sizes = inner_elf_segment_file_sizes(headers)?;
    let file_size =
        *sizes
            .get(usize::from(segment))
            .ok_or(SceError::SectionProgramIndexOutOfRange {
                prog_idx: usize::from(segment),
                e_phnum: sizes.len(),
            })?;
    let envelope = open_app_envelope(headers, &hdr, revision, keys)?;
    let directory = open_directory(headers, &hdr, &envelope)?;
    let mut sections = directory.descriptors().enumerate().filter(|(_, section)| {
        section.section_kind == SCE_SECTION_KIND_PHDR
            && section.program_segment_index == u32::from(segment)
    });
    let (Some((index, section)), None) = (sections.next(), sections.next()) else {
        return Err(SceError::SegmentSections { segment });
    };
    drop(sections);
    Ok(OpenSegment {
        directory,
        index,
        section,
        file_size,
    })
}

/// The capability bytes that the encrypted metadata of a SELF holds, or
/// `None` when it holds none.
///
/// The call also refuses a SELF whose metadata does not hold one section for
/// the program segment `segment`. It does not check the digest, the
/// encryption or the compression that the section names. Only
/// [`decrypt_self_segment`] refuses a segment for these.
///
/// # Errors
///
/// Returns a [`SceError`] in these cases:
/// - the headers do not parse;
/// - the SELF is a debug, an NPDRM or another non-application SELF;
/// - `segment` is not below `e_phnum`;
/// - no keyset of `keys` opens the headers;
/// - the metadata does not hold one section for the segment.
pub fn self_segment_capability(
    headers: &[u8],
    segment: u16,
    keys: &KeyVault,
) -> Result<Option<[u8; SCE_CAPABILITY_SIZE]>, SceError> {
    let open = open(headers, segment, keys)?;
    let what = "SCE metadata optional header";
    let headers = open.directory.optional_headers()?;
    find_record(headers, SCE_METADATA_KIND_CAPABILITY, what, what)?
        .map(|body| {
            body.try_into()
                .map_err(|_| SceError::HeaderOffsetOutOfRange {
                    what: "SCE metadata capability header",
                })
        })
        .transpose()
}

/// The plain bytes of the program segment `segment` of the SELF whose
/// headers are `headers`, from all the encrypted bytes `data` of the
/// segment. A compressed segment comes inflated.
///
/// # Errors
///
/// Returns a [`SceError`] in the cases of [`self_segment_capability`], and
/// in these:
/// - `data` has another size than the metadata gives;
/// - the section's encryption, key slots or compression do not give the
///   plain bytes;
/// - the metadata gives no digest of the segment, a digest past its data-key
///   table, or a digest that does not match;
/// - the plain bytes do not have the size that the program header gives.
pub fn decrypt_self_segment(
    headers: &[u8],
    segment: u16,
    data: &[u8],
    keys: &KeyVault,
) -> Result<Vec<u8>, SceError> {
    let OpenSegment {
        directory,
        index,
        section,
        file_size,
    } = open(headers, segment, keys)?;
    if section.payload_size != data.len() as u64 {
        return Err(SceError::SegmentPayloadSize {
            segment,
            got: data.len(),
            expected: section.payload_size,
        });
    }
    let stored = directory.decrypt_payload(index, &section, data)?;
    check_digest(&directory, segment, &section, &stored)?;
    let prog_idx = usize::from(segment);
    let past_bound = || SceError::SectionInflatesPastSegment {
        index,
        prog_idx,
        p_filesz: file_size,
    };
    let plain = expand_payload(index, &section, stored, file_size, past_bound)?;
    if plain.len() != file_size {
        return Err(SceError::SectionSizeMismatch {
            prog_idx,
            got: plain.len(),
            expected: file_size,
        });
    }
    Ok(plain)
}

/// Checks the HMAC-SHA1 digest of the bytes `stored` of a section.
///
/// The digest covers the decrypted bytes before the decompression. The
/// data-key table holds it in two slots, and its key in the next four.
fn check_digest(
    directory: &MetadataDirectory,
    segment: u16,
    section: &EncryptedSectionDescriptor,
    stored: &[u8],
) -> Result<(), SceError> {
    if section.sha1_hashed != SCE_SECTION_HASH_HMAC_SHA1 {
        return Err(SceError::SegmentNotHashed { segment });
    }
    let Some(slots) = directory.data_keys::<6>(section.sha1_slot) else {
        return Err(SceError::SegmentDigestSlotOutOfRange { segment });
    };
    let (digest, key) = slots.as_flattened().split_at(SCE_SECTION_DIGEST_SLOTS_SIZE);
    let mut mac =
        Hmac::<Sha1>::new_from_slice(key).expect("invariant: HMAC takes a key of any length");
    mac.update(stored);
    mac.verify_slice(&digest[..SCE_SECTION_DIGEST_SIZE])
        .map_err(|_| SceError::SegmentDigest { segment })
}
