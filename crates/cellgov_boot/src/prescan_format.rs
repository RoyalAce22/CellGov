//! The events of a prescan report: collapse reserved-primary
//! [`EncodingNotRecognized`] rows into one synthetic `data-in-text`
//! event when [`CoverageMode`] cannot prove which walked bytes were
//! instructions.
//!
//! [`EncodingNotRecognized`]: cellgov_ppu::instruction::PpuDecodeError::EncodingNotRecognized

use cellgov_diag::{event, Event};
use cellgov_ppu::instruction::PpuDecodeError;
use cellgov_ppu::prescan::{CoverageMode, ElfTextCoverage, PrescanGap, PrescanReport};

use cellgov_log::guest_bytes;

/// True for raw words whose primary opcode is reserved/illegal in
/// the PowerPC PPU ISA. Primary 0 only.
pub fn is_reserved_primary(raw: u32) -> bool {
    (raw >> 26) == 0
}

/// The prescan report as a sequence of events.
///
/// In [`CoverageMode::SectionFilteredAnonymous`] and
/// [`CoverageMode::SegmentFallback`], reserved-primary
/// `EncodingNotRecognized` gaps fold into a single synthetic
/// `data-in-text` event; each other gap has its own event. Other
/// coverage modes do not bucket.
pub fn prescan_events(
    report: &PrescanReport,
    coverage: &ElfTextCoverage,
    elf_path: &str,
) -> Vec<Event> {
    let mut out = Vec::new();
    let mode_note = match coverage.mode {
        CoverageMode::SectionFilteredAnonymous => {
            " (section names absent; precision is segment-grade)"
        }
        _ => "",
    };
    let mode = format!("{:?}", coverage.mode);
    out.push(event!(
        "prescan",
        "prescan: walked {segments} segments, {bytes} bytes, {instructions} instructions \
         ({accepted} accepted, {stubbed} stubbed, {rejected} rejected) in {elf}; coverage \
         mode={mode}{note}",
        segments = coverage.executable_segments,
        bytes = coverage.bytes_scanned,
        instructions = report.words_scanned,
        accepted = report.words_accepted,
        stubbed = report.words_stubbed,
        rejected = report.words_rejected,
        elf = elf_path.to_string(),
        mode = mode.clone(),
        note = mode_note,
    ));

    if !report.has_gaps() {
        out.push(event!(
            "prescan_no_gaps",
            "prescan: no rejected encodings in walked text",
        ));
        return out;
    }

    let bucket_eligible = matches!(
        coverage.mode,
        CoverageMode::SectionFilteredAnonymous | CoverageMode::SegmentFallback
    );

    let mut bucket_distinct: u64 = 0;
    let mut bucket_words: u64 = 0;
    let mut verbatim: Vec<&PrescanGap> = Vec::new();
    for gap in &report.gaps {
        let bucketable = bucket_eligible
            && matches!(gap.error,
                PpuDecodeError::EncodingNotRecognized { raw } if is_reserved_primary(raw));
        if bucketable {
            bucket_distinct += 1;
            bucket_words += gap.occurrences;
        } else {
            verbatim.push(gap);
        }
    }
    let verbatim_words: u64 = verbatim.iter().map(|g| g.occurrences).sum();
    debug_assert_eq!(
        bucket_words + verbatim_words,
        report.words_rejected,
        "prescan formatter conservation broken: bucket {bucket_words} + verbatim {verbatim_words} != rejected {}",
        report.words_rejected,
    );

    let printed_distinct = verbatim.len() + if bucket_distinct > 0 { 1 } else { 0 };
    out.push(event!(
        "prescan_gaps",
        "prescan: {encodings} distinct rejected encoding(s):",
        encodings = printed_distinct,
    ));
    if bucket_distinct > 0 {
        out.push(event!(
            "prescan_data_in_text",
            "  data-in-text (reserved primary 0, {mode}): {encodings} distinct encodings, \
             {words} words",
            mode,
            encodings = bucket_distinct,
            words = bucket_words,
        ));
    }
    for gap in verbatim {
        // The text of an error can have the instruction word in it.
        let word = format!("0x{:08x}", gap.error.raw());
        let error = gap.error.to_string();
        out.push(event!(
            "prescan_gap",
            "  {count}x  {error}",
            count = gap.occurrences,
            error = error.replace(&word, &guest_bytes(4, &word)),
        ));
    }
    out.push(event!(
        "prescan_reach",
        "prescan: runtime DecoderArmUnimplemented / EncodingNotRecognized is \
         the co-equal backstop for code outside this static reach",
    ));
    out
}

#[cfg(test)]
#[path = "tests/prescan_format_tests.rs"]
mod tests;
