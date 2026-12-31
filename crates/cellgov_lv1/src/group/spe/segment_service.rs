//! The two things that a run gives the hypervisor for the program segment
//! requests of hypercall 99: the service that turns encrypted bytes into
//! plain bytes, and the page table search of the SPE's memory accesses.
//!
//! The hypervisor holds no key and reads no host file. A request in a run
//! with no service is a refusal.
//!
//! Both are configuration, as the firmware version is, and no state hash
//! covers them. The plain bytes that a request lands are in guest memory,
//! and the hash of the memory covers those.

use std::fmt;
use std::sync::Arc;

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::format::elf::{
    ELF_E_TYPE_OFFSET, ELF_PHENTSIZE, ET_PRX, PHDR_P_FILESZ_OFFSET,
};
use cellgov_ps3_abi::format::sce::{SELF_ELF_HEADER_OFFSET, SELF_PROGRAM_HEADERS_OFFSET};
use cellgov_ps3_abi::lv1::spe::segment_request::{
    SEGMENT_PARAMETER_BYTES, SEGMENT_PARAMETER_DESTINATION, SEGMENT_PARAMETER_HEADER,
    SEGMENT_PARAMETER_INDEX, SEGMENT_PARAMETER_QUEUE, SEGMENT_PARAMETER_RECORD,
    SEGMENT_RECORD_CAPABILITY_BYTES,
};
use cellgov_ps3_abi::lv1::spe::slb::SPE_SLB_ENTRIES;

/// The service that stands for the program of a type 1 SPE.
///
/// Each method is a function of its inputs and of the service alone: the
/// same request and the same bytes give the same result on each host.
///
/// The trait asks for no [`fmt::Debug`], because a service can hold keys.
/// The debug form of a run tells only whether it has a service.
pub trait SegmentService: Send + Sync {
    /// A value that names the service.
    ///
    /// Two services with the same identity give the same results, except
    /// where one of them refuses a program with [`SegmentRefusal::NoKey`].
    /// The value holds nothing that comes from a key, so it cannot tell a
    /// wrong key from the right one.
    fn identity(&self) -> [u8; 32];

    /// Accepts `request`, before the guest gives any encrypted byte.
    ///
    /// # Errors
    ///
    /// Returns the [`SegmentRefusal`] of a request that the service does not
    /// serve. The reason tells whether the guest sees a failed authentication
    /// or the run stops.
    fn start(&self, request: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal>;

    /// The plain bytes of the segment of `request`, from `data`, which holds
    /// all its encrypted bytes in order.
    ///
    /// The number of plain bytes is [`SegmentRequest::plain_len`]. The run
    /// stops with a refusal for another number, and no byte lands.
    ///
    /// # Errors
    ///
    /// Returns the [`SegmentRefusal`] of a segment that fails a check. No
    /// plain byte then reaches the guest.
    fn plain_bytes(&self, request: &SegmentRequest, data: &[u8])
        -> Result<Vec<u8>, SegmentRefusal>;
}

/// What a [`SegmentService`] gives for a request that it accepts.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct SegmentStart {
    /// The bytes for the first half of the control record of the request:
    /// the capability that the encrypted metadata of the SELF holds. With
    /// `None`, the half keeps the 0 that the guest put there.
    ///
    /// CellGov assumes that the console's program writes these bytes there.
    /// The assumption rests on how the kernel fills and checks the record.
    /// The suite `segment_service_firmware` checks that the capability of
    /// each encrypted SELF of the installed 4.93 firmware passes the
    /// kernel's checks.
    ///
    /// No source tells whether the program also writes the second half, or
    /// what it writes for a SELF with no such capability. CellGov declares
    /// that it writes nothing in both cases.
    ///
    /// Facts: `lv1.spe.self_request_origin_of_a_file`, `lv1.spe.self_request_record`,
    /// `lv1.spe.self_request_record_check`, `lv1.spe.self_request_record_fill`,
    /// `lv1.spe.self_request_record_load_check`, `lv1.spe.self_request_record_needs`,
    /// `lv1.spe.self_request_record_origin`, `lv1.spe.self_request_record_plain_half`.
    pub capability: Option<[u8; SEGMENT_RECORD_CAPABILITY_BYTES]>,
}

impl fmt::Debug for SegmentStart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SegmentStart")
            .field("has_capability", &self.capability.is_some())
            .finish()
    }
}

/// Why a [`SegmentService`] does not serve a request.
///
/// The guest sees one value, a failed authentication, for [`Self::NoKey`] and
/// [`Self::Damaged`]. The value tells no byte of the segment and of no key.
/// The other two are limits of CellGov, and the run stops by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SegmentRefusal {
    /// The service holds no key for the program.
    ///
    /// CellGov declares that the guest sees a failed authentication. The
    /// console can hold a key that the service lacks, and it then serves the
    /// program.
    #[error("the service holds no key for the program")]
    NoKey,
    /// The program or the segment fails a check.
    #[error("the segment is damaged: {what}")]
    Damaged {
        /// The check that failed.
        what: &'static str,
    },
    /// The service does not serve a program of this form. The run stops,
    /// because a refusal would be a guess about the console. The 4.93 kernel
    /// has a path for an NPDRM program after an accepted request, so the
    /// console serves that form.
    ///
    /// Facts: `lv1.spe.self_request_npdrm_grant`, `lv1.spe.self_request_npdrm_mark`.
    #[error("the service does not serve {what}")]
    Unsupported {
        /// The request, as the refusal of the run names it.
        what: &'static str,
    },
    /// The host has no memory for the plain bytes. The run stops, because
    /// the guest's result must not depend on the host.
    #[error("the host has no memory for the plain bytes of the segment")]
    NoHostMemory,
}

/// One request that the service refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the request of SPE {spe} for program segment {segment} is refused: {reason}")]
pub struct RefusedSegment {
    /// The spe id.
    pub spe: u64,
    /// The index of the segment.
    pub segment: u16,
    /// The service's reason.
    pub reason: SegmentRefusal,
}

/// The parameter block of a request and the SELF header that it names, as
/// the guest's memory held them at the start of the request.
#[derive(Clone, PartialEq, Eq)]
pub struct SegmentRequest {
    parameters: [u8; SEGMENT_PARAMETER_BYTES],
    header: Vec<u8>,
}

impl fmt::Debug for SegmentRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SegmentRequest")
            .field("segment", &self.segment())
            .field("header_bytes", &self.header.len())
            .finish_non_exhaustive()
    }
}

/// The doubleword at `offset` of a parameter block.
fn doubleword(parameters: &[u8; SEGMENT_PARAMETER_BYTES], offset: usize) -> u64 {
    parameters[offset..]
        .first_chunk()
        .map_or(0, |bytes| u64::from_be_bytes(*bytes))
}

/// The address of the SELF header in the parameter block `parameters`.
pub(super) fn header_address(parameters: &[u8; SEGMENT_PARAMETER_BYTES]) -> u64 {
    doubleword(parameters, SEGMENT_PARAMETER_HEADER)
}

impl SegmentRequest {
    /// A request with the parameter block `parameters` and the SELF header
    /// `header`.
    pub fn new(parameters: [u8; SEGMENT_PARAMETER_BYTES], header: Vec<u8>) -> Self {
        Self { parameters, header }
    }

    /// The bytes of the parameter block. See
    /// [`cellgov_ps3_abi::lv1::spe::segment_request`] for its fields.
    pub fn parameters(&self) -> &[u8; SEGMENT_PARAMETER_BYTES] {
        &self.parameters
    }

    /// The bytes of the SELF header, as long as the header says.
    pub fn header(&self) -> &[u8] {
        &self.header
    }

    /// The index of the segment.
    pub fn segment(&self) -> u16 {
        doubleword(&self.parameters, SEGMENT_PARAMETER_INDEX) as u16
    }

    /// Whether the ELF header in the SELF header is that of a PRX module.
    pub fn is_module(&self) -> bool {
        let e_type = || {
            let at = u64::from_be_bytes(*self.header.get(SELF_ELF_HEADER_OFFSET..)?.first_chunk()?);
            let at = usize::try_from(at).ok()?.checked_add(ELF_E_TYPE_OFFSET)?;
            Some(u16::from_be_bytes(*self.header.get(at..)?.first_chunk()?))
        };
        e_type() == Some(ET_PRX)
    }

    /// The number of plain bytes of the segment, or `None` when the header
    /// holds no program header with the segment's index.
    ///
    /// It is `p_filesz` of the program header. A compressed segment has this
    /// size after the decompression.
    pub fn plain_len(&self) -> Option<u64> {
        let doubleword =
            |at: usize| Some(u64::from_be_bytes(*self.header.get(at..)?.first_chunk()?));
        let table = usize::try_from(doubleword(SELF_PROGRAM_HEADERS_OFFSET)?).ok()?;
        let entry = usize::from(self.segment()) * ELF_PHENTSIZE;
        doubleword(table.checked_add(entry + PHDR_P_FILESZ_OFFSET)?)
    }

    /// The effective address of the queue's head.
    pub(super) fn queue(&self) -> u64 {
        doubleword(&self.parameters, SEGMENT_PARAMETER_QUEUE)
    }

    /// The effective address that the plain bytes go to.
    pub(super) fn destination(&self) -> u64 {
        doubleword(&self.parameters, SEGMENT_PARAMETER_DESTINATION)
    }

    /// The effective address of the control record.
    pub(super) fn record(&self) -> u64 {
        doubleword(&self.parameters, SEGMENT_PARAMETER_RECORD)
    }
}

/// The registers that translate the effective addresses of an SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeTables {
    /// The ESID and the VSID doubleword of each SLB entry, by index.
    pub slb: [(u64, u64); SPE_SLB_ENTRIES as usize],
    /// The page table's real address and size, as SDR1 holds them.
    pub sdr: u64,
    /// The two large page sizes, as HID6\[LB\] holds them.
    pub page_sizes: u8,
}

/// The page that translates an effective address of an SPE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpePage {
    /// The page's first effective address.
    pub ea: u64,
    /// The real address of [`Self::ea`].
    pub ra: u64,
    /// The page's length in bytes.
    pub len: u64,
    /// The real address and the new value of each byte of the page table
    /// entry that the access changes: R, and C for a write.
    pub entry_writes: Vec<(u64, u8)>,
}

/// Why a search gives no page for an address of an SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no page for {what}")]
pub struct SpePageError {
    /// The case, as the refusal of the request names it.
    pub what: &'static str,
}

/// The search of the page table in the memory for the page of an effective
/// address. The last argument tells whether the access writes.
///
/// The access is privileged, as lv1 sets the SPE up. The search writes no
/// memory. Its error says why no page translates the address.
///
/// Facts: `lv1.spe.type_1_interrupts.storage_key`, `lv1.spe.translation_of_a_type_1_spe.state_register`.
pub type SpeTranslator = fn(&SpeTables, &GuestMemory, u64, bool) -> Result<SpePage, SpePageError>;

/// The service and the page table search of a run.
///
/// Two values are equal when both have the same [`SegmentService::identity`]
/// or no service, and both have a search or none.
#[derive(Clone, Default)]
pub(crate) struct SegmentConfig {
    pub(crate) service: Option<Arc<dyn SegmentService>>,
    pub(crate) translate: Option<SpeTranslator>,
}

impl fmt::Debug for SegmentConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SegmentConfig")
            .field("has_service", &self.service.is_some())
            .field("has_translate", &self.translate.is_some())
            .finish()
    }
}

impl PartialEq for SegmentConfig {
    fn eq(&self, other: &Self) -> bool {
        let identity = |config: &Self| config.service.as_ref().map(|service| service.identity());
        identity(self) == identity(other) && self.translate.is_some() == other.translate.is_some()
    }
}

impl Eq for SegmentConfig {}
