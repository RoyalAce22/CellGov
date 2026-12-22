//! Function-boundary detection for PS3 PPU binaries via OPD
//! descriptor walking.
//!
//! PPC64 ELFv1 reaches every function through an 8-byte OPD
//! descriptor `{ u32 code, u32 toc }`. The map finds starts in
//! confidence order:
//! 1. the anchor OPDs: the entry descriptor of a main ELF, or every
//!    export descriptor of a PRX;
//! 2. a grow scan in both directions around each anchor;
//! 3. a sweep of all non-executable file-backed bytes, checked against
//!    the anchor TOC set.
//!
//! The map does not hold the functions of an SPU ELF that a
//! non-executable segment embeds.

use core::fmt;

use std::collections::{BTreeMap, BTreeSet};

use cellgov_ps3_abi::format::elf::{ELF_HEADER_SIZE, ET_PRX};

use crate::loader::{pt_load_segments, LoadError, LoadSegment};
use crate::sprx::{parse_prx, PrxParseError};

/// Upper bound on scan-discovered function starts, so a pathological
/// descriptor-shaped segment cannot allocate unbounded spans. Anchor
/// inserts (entry / exports) are not counted against it; their count
/// is already bounded by the parsed export table.
const MAX_FUNCTIONS: usize = 1 << 20;

/// Function spans discovered for one binary.
#[derive(Debug, Clone)]
pub struct FunctionMap {
    /// Sorted by `start`; spans never overlap.
    pub functions: Vec<FunctionSpan>,
    /// True when discovery stopped at `MAX_FUNCTIONS`; the map is
    /// then a prefix, not the full set.
    pub truncated: bool,
}

impl FunctionMap {
    /// The span containing `addr`, if any. Binary search.
    pub fn span_at(&self, addr: u32) -> Option<&FunctionSpan> {
        let idx = self.functions.partition_point(|s| s.start <= addr);
        let span = self.functions.get(idx.checked_sub(1)?)?;
        (addr < span.end).then_some(span)
    }

    /// Name every NID-named span the workspace NID table knows. A NID
    /// the table does not know keeps its `nid_<hex>` rendering.
    pub fn resolve_nids(&mut self) {
        for span in &mut self.functions {
            if let FunctionName::Nid(nid) = span.name {
                if let Some((_module, symbol)) = cellgov_ps3_abi::nid::lookup(nid) {
                    span.name = FunctionName::Known(symbol);
                }
            }
        }
    }
}

/// One discovered function: `[start, end)` in guest vaddr space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FunctionSpan {
    /// First instruction vaddr.
    pub start: u32,
    /// Exclusive end: next function start or end of the executable
    /// segment's file-backed range.
    pub end: u32,
    /// How the function is named; render via
    /// [`FunctionSpan::display_name`].
    pub name: FunctionName,
    /// How this start was discovered; consumers can filter.
    pub origin: FunctionOrigin,
}

impl FunctionSpan {
    /// Name for display: `sub_<start>` for synthetic spans,
    /// `nid_<NID>` for unresolved exports, the literal name
    /// otherwise.
    pub fn display_name(&self) -> impl fmt::Display + '_ {
        DisplayName(self)
    }
}

struct DisplayName<'a>(&'a FunctionSpan);

impl fmt::Display for DisplayName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.name {
            FunctionName::Known(name) => f.write_str(name),
            FunctionName::Nid(nid) => write!(f, "nid_{nid:08x}"),
            FunctionName::Synthetic => write!(f, "sub_{:08x}", self.0.start),
        }
    }
}

/// How a function is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionName {
    /// Export resolved via NID; [`FunctionMap::resolve_nids`] names the
    /// ones the NID table knows.
    Nid(u32),
    /// No name source; renders as `sub_<start>`.
    Synthetic,
    /// Entry point / `module_start` / `module_stop`.
    Known(&'static str),
}

/// Discovery source of a function start, in descending confidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionOrigin {
    /// The main ELF's `e_entry` descriptor.
    EntryOpd,
    /// A PRX export-table descriptor.
    ExportOpd,
    /// Validated descriptor found by the `.opd` region scan.
    OpdScan,
}

impl FunctionOrigin {
    /// Stable lowercase tag for output surfaces.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EntryOpd => "entry-opd",
            Self::ExportOpd => "export-opd",
            Self::OpdScan => "opd-scan",
        }
    }
}

/// Why a function map could not be built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FuncMapError {
    /// Input shorter than an ELF header.
    #[error("funcmap: input shorter than an ELF header")]
    TooSmall,
    /// Program headers failed to parse.
    #[error("funcmap: {0}")]
    Elf(#[from] LoadError),
    /// PRX-specific structures failed to parse.
    #[error("funcmap: {0}")]
    Prx(#[from] PrxParseError),
    /// Neither a main executable nor a PS3 PRX.
    #[error("funcmap: e_type 0x{0:04x} is neither ET_EXEC nor PS3 PRX")]
    UnsupportedElfType(u16),
}

/// ELF e_type for a main executable.
const ET_EXEC: u16 = 2;

struct Anchor {
    opd_vaddr: u64,
    code: u32,
    name: FunctionName,
    origin: FunctionOrigin,
}

/// Build the function map for a decrypted main ELF or PRX image.
///
/// # Errors
///
/// Fails on malformed ELF / PRX structure; an image with no valid
/// OPD anchors yields an empty map, not an error.
pub fn build(data: &[u8]) -> Result<FunctionMap, FuncMapError> {
    if data.len() < ELF_HEADER_SIZE {
        return Err(FuncMapError::TooSmall);
    }
    let e_type = u16::from_be_bytes([data[16], data[17]]);
    // pt_load_segments rejects non-ELF64 / non-big-endian images
    // (EI_CLASS / EI_DATA checks), so the raw e_type and e_entry
    // reads below only ever see the ELF64-BE layout.
    let segments = pt_load_segments(data)?;

    let (anchors, toc_set) = collect_anchors(data, &segments, e_type)?;
    let mut starts = Starts::seeded(&segments, &anchors);
    grow_scan(data, &segments, &toc_set, &anchors, &mut starts);
    sweep_scan(data, &segments, &toc_set, &mut starts);
    Ok(FunctionMap {
        functions: spans(&segments, starts.map),
        truncated: starts.truncated,
    })
}

/// The anchor OPDs for an image of type `e_type`, and the TOC values
/// they carry: the entry descriptor of a main ELF, or every export
/// descriptor of a PRX.
fn collect_anchors(
    data: &[u8],
    segments: &[LoadSegment],
    e_type: u16,
) -> Result<(Vec<Anchor>, BTreeSet<u32>), FuncMapError> {
    let mut anchors: Vec<Anchor> = Vec::new();
    let mut toc_set: BTreeSet<u32> = BTreeSet::new();

    match e_type {
        ET_EXEC => {
            let e_entry = u64::from_be_bytes(data[24..32].try_into().expect("8 bytes"));
            if let Some((code, toc)) = deref_opd(data, segments, e_entry) {
                // As in the PRX parser, toc == 0 marks a corrupt
                // descriptor; code == 0 is legal.
                if toc != 0 {
                    toc_set.insert(toc);
                    anchors.push(Anchor {
                        opd_vaddr: e_entry,
                        code,
                        name: FunctionName::Known("entry"),
                        origin: FunctionOrigin::EntryOpd,
                    });
                }
            }
        }
        ET_PRX => {
            let prx = parse_prx(data)?;
            // No toc == 0 guard here: `find_system_opd` already
            // returns None for corrupt descriptors, so a populated
            // `module_start` / `module_stop` carries a nonzero toc.
            for (opd, name) in [
                (prx.module_start, "module_start"),
                (prx.module_stop, "module_stop"),
            ] {
                if let Some(opd) = opd {
                    toc_set.insert(opd.toc);
                    anchors.push(Anchor {
                        opd_vaddr: opd.opd_vaddr as u64,
                        code: opd.code,
                        name: FunctionName::Known(name),
                        origin: FunctionOrigin::ExportOpd,
                    });
                }
            }
            for lib in &prx.exports {
                for export in &lib.functions {
                    let Some((code, toc)) = deref_opd(data, segments, export.vaddr as u64) else {
                        continue;
                    };
                    if toc == 0 {
                        continue;
                    }
                    toc_set.insert(toc);
                    anchors.push(Anchor {
                        opd_vaddr: export.vaddr as u64,
                        code,
                        name: FunctionName::Nid(export.nid),
                        origin: FunctionOrigin::ExportOpd,
                    });
                }
            }
        }
        other => return Err(FuncMapError::UnsupportedElfType(other)),
    }
    Ok((anchors, toc_set))
}

/// The function starts found so far, keyed by code address.
///
/// First writer wins: anchors carry names, scan hits do not.
struct Starts {
    map: BTreeMap<u32, (FunctionName, FunctionOrigin)>,
    /// Set once a scan hit arrives with [`MAX_FUNCTIONS`] starts held.
    truncated: bool,
}

impl Starts {
    /// The starts of every anchor whose code lies in an executable
    /// segment.
    fn seeded(segments: &[LoadSegment], anchors: &[Anchor]) -> Self {
        let mut map = BTreeMap::new();
        for anchor in anchors {
            if code_in_exec(segments, anchor.code) {
                map.entry(anchor.code)
                    .or_insert((anchor.name, anchor.origin));
            }
        }
        Self {
            map,
            truncated: false,
        }
    }

    /// Adds a scan-discovered start; `false` once the map holds
    /// [`MAX_FUNCTIONS`] starts.
    fn insert_scanned(&mut self, code: u32) -> bool {
        if self.map.len() >= MAX_FUNCTIONS {
            self.truncated = true;
            return false;
        }
        self.map
            .entry(code)
            .or_insert((FunctionName::Synthetic, FunctionOrigin::OpdScan));
        true
    }
}

/// Grow scan: the `.opd` data is a contiguous run of descriptors;
/// seed at each anchor and extend in 8-byte steps while entries
/// validate.
fn grow_scan(
    data: &[u8],
    segments: &[LoadSegment],
    toc_set: &BTreeSet<u32>,
    anchors: &[Anchor],
    starts: &mut Starts,
) {
    for anchor in anchors {
        for step in [8i64, -8] {
            let mut vaddr = anchor.opd_vaddr;
            loop {
                vaddr = vaddr.wrapping_add(step as u64);
                let Some(code) = validate_descriptor(data, segments, toc_set, vaddr) else {
                    break;
                };
                if !starts.insert_scanned(code) {
                    break;
                }
            }
        }
    }
}

/// Fallback sweep over all non-executable file-backed bytes;
/// the TOC-set check does the false-positive filtering. The walk
/// ends at the file end: nothing validates `p_filesz`, and a
/// claim far past the file would cost this loop one step per
/// claimed word.
fn sweep_scan(data: &[u8], segments: &[LoadSegment], toc_set: &BTreeSet<u32>, starts: &mut Starts) {
    for seg in segments.iter().filter(|s| !s.executable) {
        let backed = (data.len() as u64)
            .saturating_sub(seg.file_offset)
            .min(seg.filesz);
        let mut offset = 0u64;
        while offset.saturating_add(8) <= backed {
            // A segment near the top of the address space has fewer
            // addresses left than backed bytes.
            let Some(vaddr) = seg.vaddr.checked_add(offset) else {
                break;
            };
            offset += 4;
            let Some(code) = validate_descriptor(data, segments, toc_set, vaddr) else {
                continue;
            };
            if !starts.insert_scanned(code) {
                return;
            }
        }
    }
}

/// Spans: end = next start, clamped to the containing executable
/// segment's file-backed range.
fn spans(
    segments: &[LoadSegment],
    starts: BTreeMap<u32, (FunctionName, FunctionOrigin)>,
) -> Vec<FunctionSpan> {
    let ordered: Vec<(u32, FunctionName, FunctionOrigin)> = starts
        .into_iter()
        .map(|(start, (name, origin))| (start, name, origin))
        .collect();
    let mut functions = Vec::with_capacity(ordered.len());
    for (i, &(start, name, origin)) in ordered.iter().enumerate() {
        let seg_end = segments
            .iter()
            .find(|s| {
                s.executable
                    && (start as u64) >= s.vaddr
                    && (start as u64) < s.vaddr.saturating_add(s.filesz)
            })
            .map(|s| s.vaddr.saturating_add(s.filesz).min(u32::MAX as u64) as u32)
            .expect("starts are validated against executable segments");
        let end = match ordered.get(i + 1) {
            Some(&(next, _, _)) if next < seg_end => next,
            _ => seg_end,
        };
        functions.push(FunctionSpan {
            start,
            end,
            name,
            origin,
        });
    }
    functions
}

/// Read the `{ code, toc }` pair at `vaddr` if the full 8 bytes are
/// file-backed by one segment. Every dereference bounds-checks
/// against `data.len()`; `pt_load_segments` does not validate
/// offset sums.
fn deref_opd(data: &[u8], segments: &[LoadSegment], vaddr: u64) -> Option<(u32, u32)> {
    let seg = segments.iter().find(|s| {
        vaddr >= s.vaddr
            && vaddr
                .checked_add(8)
                .is_some_and(|e| e <= s.vaddr.saturating_add(s.filesz))
    })?;
    let off = usize::try_from(seg.file_offset.checked_add(vaddr - seg.vaddr)?).ok()?;
    if off.checked_add(8)? > data.len() {
        return None;
    }
    let code = u32::from_be_bytes(data[off..off + 4].try_into().expect("4 bytes"));
    let toc = u32::from_be_bytes(data[off + 4..off + 8].try_into().expect("4 bytes"));
    Some((code, toc))
}

/// Whether `code` is a plausible function start: 4-aligned and
/// inside an executable segment's file-backed range.
fn code_in_exec(segments: &[LoadSegment], code: u32) -> bool {
    code.is_multiple_of(4)
        && segments.iter().any(|s| {
            s.executable
                && (code as u64) >= s.vaddr
                && (code as u64) < s.vaddr.saturating_add(s.filesz)
        })
}

/// Validate a descriptor candidate at `vaddr`, returning its code
/// address. The `toc == 0` corrupt-descriptor rule applies exactly
/// as in the PRX export walk.
fn validate_descriptor(
    data: &[u8],
    segments: &[LoadSegment],
    toc_set: &BTreeSet<u32>,
    vaddr: u64,
) -> Option<u32> {
    let (code, toc) = deref_opd(data, segments, vaddr)?;
    (toc != 0 && toc_set.contains(&toc) && code_in_exec(segments, code)).then_some(code)
}

#[cfg(test)]
#[path = "tests/funcmap_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/funcmap_finding_tests.rs"]
mod finding_tests;

#[cfg(test)]
#[path = "tests/funcmap_resolve_tests.rs"]
mod resolve_tests;
