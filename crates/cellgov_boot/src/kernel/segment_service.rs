//! The service that decrypts the program segments that the kernel requests
//! with hypercall 99, with the operator's keys.
//!
//! The service serves application SELFs. A missing key and a damaged segment
//! give the guest a failed authentication, and [`KernelServices`]' run reports
//! the reason. A program of another form stops the run by name. No reason
//! holds a key or a byte of the program.
//!
//! The service checks the digest of each segment. No source tells what else
//! the console's program checks. CellGov declares that it accepts a request
//! without two checks:
//! - the signature over the SELF's headers;
//! - the fields of the parameter block other than the header and the index,
//!   such as the values of the process that loads.
//!
//! Facts: `lv1.spe.self_request_block_0`, `lv1.spe.self_request_block_48`,
//! `lv1.spe.self_request_block_56`, `lv1.spe.self_request_block_64`,
//! `lv1.spe.self_request_block_96`.

use std::sync::Arc;

use cellgov_core::Runtime;
use cellgov_install::keys::{KeyVault, SelfClass};
use cellgov_install::manifest::sha256_of;
use cellgov_install::sce::{decrypt_self_segment, self_segment_capability, SceError, CAN_DECRYPT};
use cellgov_lv1::{RefusedSegment, SegmentRefusal, SegmentRequest, SegmentService, SegmentStart};
use cellgov_ps3_abi::format::sce::SCE_MAGIC;

use super::acquire::is_key_gap;
use super::from_entry::{run_kernel_in, start_kernel, KernelRun, KernelRunError, Threads};
use crate::KeyVaultSource;

/// Decrypts the segments of application SELFs with the keys of a vault.
///
/// It has no debug form, because it holds keys.
pub struct SelfSegmentService {
    keys: KeyVault,
    identity: [u8; 32],
}

/// Why a boot has no [`SelfSegmentService`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SegmentServiceUnavailable {
    /// This build has no `decrypt` feature.
    #[error("this build cannot decrypt a program segment; rebuild with `--features decrypt`")]
    DecryptDisabled,
    /// The operator's key vault did not load.
    #[error("no program segment can be decrypted: key vault: {reason}")]
    Vault {
        /// The vault loader's own account of the refusal.
        reason: String,
    },
}

impl SelfSegmentService {
    /// A service with the operator's vault from `keys`.
    ///
    /// A vault that lacks a key gives a service all the same. The service
    /// refuses each program that needs the key.
    ///
    /// # Errors
    ///
    /// Returns the first [`SegmentServiceUnavailable`] that applies, in
    /// variant order.
    pub fn new(keys: &dyn KeyVaultSource) -> Result<Self, SegmentServiceUnavailable> {
        if !CAN_DECRYPT {
            return Err(SegmentServiceUnavailable::DecryptDisabled);
        }
        // The magic asks the source for the vault of an encrypted image.
        let keys =
            keys.vault_for(&SCE_MAGIC)
                .map_err(|error| SegmentServiceUnavailable::Vault {
                    reason: error.to_string(),
                })?;
        Ok(Self {
            keys: keys.clone(),
            identity: identity(keys),
        })
    }
}

/// The identity of a service with the vault `keys`: a digest of the key
/// revisions that the vault holds an APP keyset for, and of the number of
/// APP keysets with no revision. No byte of a key goes into it.
///
/// Two vaults that hold different keys for one revision have the same
/// identity. At most one of the two keys opens a SELF.
fn identity(keys: &KeyVault) -> [u8; 32] {
    let mut named = b"cellgov self segment service 1".to_vec();
    named.extend((keys.unlabeled_count(SelfClass::App) as u64).to_be_bytes());
    for revision in keys.labeled_revisions(SelfClass::App) {
        named.extend(revision.to_be_bytes());
    }
    sha256_of(&named)
}

impl SegmentService for SelfSegmentService {
    fn identity(&self) -> [u8; 32] {
        self.identity
    }

    fn start(&self, request: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal> {
        self_segment_capability(request.header(), request.segment(), &self.keys)
            .map(|capability| SegmentStart { capability })
            .map_err(|error| refusal(&error))
    }

    fn plain_bytes(
        &self,
        request: &SegmentRequest,
        data: &[u8],
    ) -> Result<Vec<u8>, SegmentRefusal> {
        decrypt_self_segment(request.header(), request.segment(), data, &self.keys)
            .map_err(|error| refusal(&error))
    }
}

/// The refusal that the hypervisor takes for the decryption's `error`.
///
/// Damage in the key envelope of a SELF looks like a key that the vault
/// lacks, so it is [`SegmentRefusal::NoKey`].
fn refusal(error: &SceError) -> SegmentRefusal {
    if is_key_gap(error) {
        return SegmentRefusal::NoKey;
    }
    let damaged = |what| SegmentRefusal::Damaged { what };
    let unsupported = |what| SegmentRefusal::Unsupported { what };
    match error {
        SceError::DebugSelfUnsupported { .. } => {
            unsupported("the program segment request of a debug SELF")
        }
        SceError::NpdrmUnderAppOnlyPolicy { .. } | SceError::NpdrmBadLicense { .. } => {
            unsupported("the program segment request of an NPDRM program")
        }
        SceError::NotAnApplication { .. } => {
            unsupported("the program segment request of a program that is not an application")
        }
        SceError::UnknownEncryptionKind { .. } => {
            unsupported("a program segment with an unknown encryption")
        }
        SceError::UnknownCompressionKind { .. } => {
            unsupported("a program segment with an unknown compression")
        }
        SceError::SegmentNotHashed { .. } => unsupported("a program segment with no digest"),
        SceError::DecryptFeatureDisabled => {
            unsupported("a program segment request in a build without the `decrypt` feature")
        }
        SceError::SectionOutputTooLarge { .. } => SegmentRefusal::NoHostMemory,
        SceError::SegmentDigest { .. } => damaged("the digest of the segment"),
        SceError::SegmentPayloadSize { .. } => damaged("the number of encrypted bytes"),
        SceError::ZlibDecompress { .. } => damaged("the compressed bytes"),
        SceError::SectionInflatesPastSegment { .. } | SceError::SectionSizeMismatch { .. } => {
            damaged("the number of plain bytes")
        }
        // The checks of the headers and of the metadata, and the key gaps,
        // which returned above. The arm names each remaining error, so a new
        // error does not compile until this function gives it a refusal.
        SceError::AesCbcDecryptFailed
        | SceError::BadElfClass { .. }
        | SceError::BadElfEntSize { .. }
        | SceError::BadMagic { .. }
        | SceError::HeaderOffsetOutOfRange { .. }
        | SceError::InnerElfBadMagic { .. }
        | SceError::KeyEnvelopePadding
        | SceError::Keys(_)
        | SceError::MetadataHeadersTruncated { .. }
        | SceError::MetadataTooSmall
        | SceError::NoAppKey { .. }
        | SceError::NoCandidateOpensEnvelope { .. }
        | SceError::NoLv1Key { .. }
        | SceError::NoLv2Key { .. }
        | SceError::NoNpdrmKey { .. }
        | SceError::NoRapForNpdrmTitle { .. }
        | SceError::NoUsableSection
        | SceError::RapPboxNotAPermutation { .. }
        | SceError::RapRead { .. }
        | SceError::ReconstructedBadMagic { .. }
        | SceError::ReconstructedElfTooLarge { .. }
        | SceError::SectionKeyIvIndexOutOfRange { .. }
        | SceError::SectionPastFile { .. }
        | SceError::SectionPastReconstructedElf { .. }
        | SceError::SectionProgramIndexOutOfRange { .. }
        | SceError::SectionsPastPlaintextSize { .. }
        | SceError::SegmentDigestSlotOutOfRange { .. }
        | SceError::SegmentSections { .. }
        | SceError::TooSmall { .. } => damaged("the headers of the SELF"),
    }
}

/// What a host gives to a kernel run besides the kernel.
///
/// Each part is optional. The run stops by name at the first request that
/// needs a part that is not there.
#[derive(Clone, Default)]
pub struct KernelServices {
    /// The service for the program segments that the kernel requests.
    pub segments: Option<Arc<dyn SegmentService>>,
}

/// What a kernel run with [`KernelServices`] produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedKernelRun {
    /// The run.
    pub run: KernelRun,
    /// Each program segment request that ended with a failed authentication
    /// for the kernel, in order.
    pub refused_segments: Vec<RefusedSegment>,
}

/// The run of [`run_kernel_from_entry`](super::run_kernel_from_entry) with
/// what `services` gives.
///
/// # Errors
///
/// Returns the errors of [`run_kernel_from_entry`](super::run_kernel_from_entry).
pub fn run_kernel_with_services(
    elf: &[u8],
    firmware: &str,
    step_cap: usize,
    services: &KernelServices,
) -> Result<ServedKernelRun, KernelRunError> {
    let (mut rt, threads) = start_kernel(elf, firmware, step_cap)?;
    Ok(run_served_kernel(&mut rt, firmware, threads, services))
}

/// Runs `threads` in `rt` with what `services` gives. The `rt` of the call
/// has no step yet.
pub(super) fn run_served_kernel(
    rt: &mut Runtime,
    firmware: &str,
    threads: Threads,
    services: &KernelServices,
) -> ServedKernelRun {
    if let Some(segments) = &services.segments {
        rt.set_segment_service(Arc::clone(segments));
    }
    let run = run_kernel_in(rt, firmware, threads);
    ServedKernelRun {
        run,
        refused_segments: rt.hypervisor().refused_segments().to_vec(),
    }
}

#[cfg(test)]
#[path = "tests/segment_service_tests.rs"]
mod tests;
