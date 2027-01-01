//! Prescan-report rendering -- decode-gap bucketing and coverage lines.

use super::*;
use cellgov_ppu::instruction::Locator;

/// The text of each event of the report of `r`.
fn format_prescan_report(r: &PrescanReport, c: &ElfTextCoverage, elf_path: &str) -> Vec<String> {
    let events = prescan_events(r, c, elf_path);
    events.iter().map(cellgov_log::message).collect()
}

/// A synthetic mix of reserved and recognized primaries plus an unimplemented SPR.
/// The report formatter accepts an unrecognized encoding for primary 14 even though the decoder does not emit one.
fn mixed_report() -> PrescanReport {
    PrescanReport {
        words_scanned: 1000,
        words_accepted: 700,
        words_stubbed: 50,
        words_rejected: 1247 + 664 + 134 + 5 + 7,
        gaps: vec![
            PrescanGap {
                error: PpuDecodeError::EncodingNotRecognized { raw: 0x0000_0000 },
                occurrences: 1247,
            },
            PrescanGap {
                error: PpuDecodeError::EncodingNotRecognized { raw: 0x0000_0001 },
                occurrences: 664,
            },
            PrescanGap {
                error: PpuDecodeError::EncodingNotRecognized { raw: 0x0000_0150 },
                occurrences: 134,
            },
            PrescanGap {
                error: PpuDecodeError::DecoderArmUnimplemented {
                    locator: Locator::Spr {
                        op_mnemonic: "mfspr",
                        spr: 18,
                    },
                    mnemonic: "mfdsisr",
                    raw: (31u32 << 26) | (3u32 << 21) | (18u32 << 16) | (339u32 << 1),
                },
                occurrences: 5,
            },
            PrescanGap {
                error: PpuDecodeError::EncodingNotRecognized { raw: 0x3800_0000 },
                occurrences: 7,
            },
        ],
    }
}

fn coverage_with_mode(mode: CoverageMode) -> ElfTextCoverage {
    ElfTextCoverage {
        executable_segments: 1,
        sections_scanned: 4,
        bytes_scanned: 1_000_000,
        mode,
    }
}

#[test]
fn reserved_primary_predicate_admits_only_primary_zero() {
    assert!(is_reserved_primary(0x0000_0000));
    assert!(is_reserved_primary(0x0000_0001));
    assert!(is_reserved_primary(0x03FF_FFFF));
    assert!(!is_reserved_primary(0x0400_0000)); // primary 1
    assert!(!is_reserved_primary(0x3800_0000)); // primary 14 (addi)
    assert!(!is_reserved_primary(0x7C00_0000)); // primary 31
}

#[test]
fn anonymous_mode_buckets_primary_zero_and_keeps_others_verbatim() {
    let r = mixed_report();
    let c = coverage_with_mode(CoverageMode::SectionFilteredAnonymous);
    let lines = format_prescan_report(&r, &c, "<synth>");
    let bucket_line = lines
        .iter()
        .find(|l| l.contains("data-in-text"))
        .expect("bucket fires");
    assert!(bucket_line.contains(": 3 encodings, "));
    assert!(bucket_line.contains(&format!("{} words", 1247 + 664 + 134)));
    let verbatim: Vec<&String> = lines.iter().filter(|l| l.starts_with("  ")).collect();
    assert_eq!(verbatim.len(), 3, "1 bucket + 2 verbatim rows");
    assert!(lines.iter().any(|l| l.contains("missing mfdsisr")));
    let word = guest_bytes(4, "0x38000000");
    let unknown = format!("  7x  no documented encoding for raw {word}");
    assert!(lines.contains(&unknown), "{lines:?}");
}

#[test]
fn segment_fallback_mode_buckets_primary_zero_too() {
    let r = mixed_report();
    let c = coverage_with_mode(CoverageMode::SegmentFallback);
    let lines = format_prescan_report(&r, &c, "<synth>");
    assert!(lines.iter().any(|l| l.contains("data-in-text")));
    assert!(lines.iter().any(|l| l.contains("missing mfdsisr")));
    assert!(lines.iter().any(
        |l| cellgov_log::without_marks(l).contains("no documented encoding for raw 0x38000000")
    ));
}

#[test]
fn section_filtered_named_prints_every_row_verbatim() {
    // In SectionFiltered (named), every reported row is a real
    // gap by contract -- no bucketing is allowed.
    let r = mixed_report();
    let c = coverage_with_mode(CoverageMode::SectionFiltered);
    let lines = format_prescan_report(&r, &c, "<synth>");
    assert!(!lines.iter().any(|l| l.contains("data-in-text")));
    let row_count = lines.iter().filter(|l| l.starts_with("  ")).count();
    assert_eq!(row_count, r.gaps.len(), "every gap prints verbatim");
}

#[test]
fn a_report_with_no_gaps_is_the_one_line_of_counts() {
    let r = PrescanReport::default();
    let c = coverage_with_mode(CoverageMode::NotRun);
    let lines = format_prescan_report(&r, &c, "<synth>");
    let counts = "prescan: <synth>: 1 segments, 1000000 bytes, 0 instructions, 0 accepted, \
                  0 stubbed, 0 rejected, mode NotRun";
    assert_eq!(lines, [counts]);
}

#[test]
fn conservation_identity_holds_in_every_mode() {
    // Brief: bucketed_occurrences + verbatim_occurrences ==
    // report.words_rejected, in every mode, every time.
    for mode in [
        CoverageMode::SectionFilteredAnonymous,
        CoverageMode::SegmentFallback,
        CoverageMode::SectionFiltered,
        CoverageMode::NotRun,
    ] {
        let r = mixed_report();
        let c = coverage_with_mode(mode);
        // The debug_assert inside prescan_events is the
        // primary guard; the test verifies it doesn't fire on
        // any mode. (Distinct-row maths is harder to assert
        // mode-blind, so we just confirm the function runs
        // clean.)
        let _ = format_prescan_report(&r, &c, "<synth>");
    }
}

#[test]
fn the_counts_name_the_coverage_mode() {
    let r = mixed_report();
    for mode in [
        CoverageMode::SectionFilteredAnonymous,
        CoverageMode::SectionFiltered,
        CoverageMode::SegmentFallback,
        CoverageMode::NotRun,
    ] {
        let c = coverage_with_mode(mode);
        let lines = format_prescan_report(&r, &c, "<synth>");
        assert!(lines[0].ends_with(&format!(", mode {mode:?}")), "{lines:?}");
    }
}

#[test]
fn the_header_counts_each_encoding_that_the_data_row_folds() {
    // Three of the five encodings have primary opcode 0, and one row
    // holds them.
    let r = mixed_report();
    let c = coverage_with_mode(CoverageMode::SectionFilteredAnonymous);
    let lines = format_prescan_report(&r, &c, "<synth>");
    assert_eq!(lines[1], "prescan: 5 rejected encodings:");
}
