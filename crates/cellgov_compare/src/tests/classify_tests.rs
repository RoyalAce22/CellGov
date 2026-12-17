//! Byte-divergence classification against ELF-header, proc-param, OPD-slot, and sync-id ranges.

use super::*;
use crate::observation::{NamedMemoryRegion, ObservationMetadata, ObservedOutcome};
use cellgov_ps3_abi::lv2::process::SYS_MUTEX_OBJECT;
use strum::VariantArray;

#[test]
fn divergence_class_variants_are_distinct_and_labels_are_unique() {
    let labels: std::collections::BTreeSet<String> = DivergenceClass::VARIANTS
        .iter()
        .map(|c| c.to_string())
        .collect();
    assert_eq!(
        labels.len(),
        DivergenceClass::VARIANTS.len(),
        "DivergenceClass label collision under to_string(): {labels:?}",
    );
}

fn region(name: &str, addr: u64, length: u64) -> NamedMemoryRegion {
    NamedMemoryRegion {
        name: name.to_string(),
        addr,
        data: vec![0u8; length as usize],
    }
}

fn div(offset: u64, length: u64) -> ByteDivergence {
    ByteDivergence {
        offset,
        length,
        a_byte: 0,
        b_byte: 1,
    }
}

fn obs_with(regions: Vec<NamedMemoryRegion>) -> Observation {
    Observation {
        outcome: ObservedOutcome::Completed,
        memory_regions: regions,
        events: Vec::new(),
        state_hashes: None,
        metadata: ObservationMetadata {
            runner: "cellgov".to_string(),
            steps: Some(1),
        },
        tty_log: Vec::new(),
        identity: crate::identity::RunIdentity::default(),
        runner_firmware: None,
    }
}

#[test]
fn divergence_class_display_strings_are_stable() {
    assert_eq!(format!("{}", DivergenceClass::ElfHeader), "ElfHeader");
    assert_eq!(format!("{}", DivergenceClass::SysProcParam), "SysProcParam");
    assert_eq!(format!("{}", DivergenceClass::HleOpdSlot), "HleOpdSlot");
    assert_eq!(
        format!("{}", DivergenceClass::SyncPrimitiveId),
        "SyncPrimitiveId",
    );
    assert_eq!(format!("{}", DivergenceClass::Identity), "Identity");
    assert_eq!(format!("{}", DivergenceClass::Unclassified), "Unclassified");
}

#[test]
fn divergence_class_is_non_semantic_for_four_known_classes_only() {
    assert!(DivergenceClass::ElfHeader.is_non_semantic());
    assert!(DivergenceClass::SysProcParam.is_non_semantic());
    assert!(DivergenceClass::HleOpdSlot.is_non_semantic());
    assert!(DivergenceClass::SyncPrimitiveId.is_non_semantic());
    assert!(!DivergenceClass::Identity.is_non_semantic());
    assert!(!DivergenceClass::Unclassified.is_non_semantic());
}

#[test]
fn identity_ranges_classify_before_every_non_semantic_class() {
    // The word at 0x40 holds each runner's kernel-id shape, which
    // classifies SyncPrimitiveId with no populated range. Each context
    // has overlapping ranges, as a release build can.
    // The OPD slots at 0x0 and 0x4 hold in-window pointers, so a run
    // there classifies HleOpdSlot with no identity range.
    let mut a = region_with_word(0x860000, 0x40, CELLGOV_MUTEX_ID);
    let mut b = region_with_word(0x860000, 0x40, RUNNER_MUTEX_ID);
    for r in [&mut a, &mut b] {
        r.data[0..4].copy_from_slice(&0x0100_0000u32.to_be_bytes());
        r.data[4..8].copy_from_slice(&0x0100_0010u32.to_be_bytes());
    }
    let opd: Range<u64> = 0x860000..0x860010;
    let handle: Range<u64> = 0x860020..0x860024;
    let base = ClassifierContext {
        elf_header_range: Some(0x860080..0x8600c0),
        sys_proc_param_range: Some(0x8600c0..0x860100),
        hle_opd_ranges: vec![opd],
        sync_primitive_id_ranges: vec![handle],
        identity_ranges: Vec::new(),
    };
    // (name, identity range, run offset, run length, expected class)
    let cases: [(&str, Range<u64>, u64, u64, DivergenceClass); 13] = [
        (
            "elf header holds a run inside identity",
            0x860090..0x860098,
            0x90,
            4,
            DivergenceClass::Identity,
        ),
        (
            "elf header holds a run part in identity",
            0x860090..0x860098,
            0x94,
            8,
            DivergenceClass::Unclassified,
        ),
        (
            "elf header run ending where identity starts",
            0x860094..0x86009c,
            0x90,
            4,
            DivergenceClass::ElfHeader,
        ),
        (
            "elf header run starting where identity ends",
            0x860090..0x860098,
            0x98,
            4,
            DivergenceClass::ElfHeader,
        ),
        (
            "hle opd holds a run inside identity",
            0x860000..0x860008,
            0x0,
            4,
            DivergenceClass::Identity,
        ),
        (
            "hle opd holds a run part in identity",
            0x860004..0x860008,
            0x0,
            8,
            DivergenceClass::Unclassified,
        ),
        (
            "kernel handle word inside identity",
            0x860040..0x860044,
            0x40,
            4,
            DivergenceClass::Identity,
        ),
        (
            "kernel handle word part in identity",
            0x860042..0x860048,
            0x40,
            4,
            DivergenceClass::Unclassified,
        ),
        (
            "run leaves identity",
            0x860040..0x860044,
            0x40,
            5,
            DivergenceClass::Unclassified,
        ),
        (
            "sync id range holds a run inside identity",
            0x860020..0x860024,
            0x20,
            4,
            DivergenceClass::Identity,
        ),
        (
            "sync id range part in identity",
            0x860022..0x860028,
            0x20,
            4,
            DivergenceClass::Unclassified,
        ),
        (
            "sys proc param holds a run inside identity",
            0x8600c0..0x8600c8,
            0xc0,
            8,
            DivergenceClass::Identity,
        ),
        (
            "sys proc param holds a run part in identity",
            0x8600c4..0x8600c8,
            0xc0,
            8,
            DivergenceClass::Unclassified,
        ),
    ];
    for (name, identity, offset, length, expected) in cases {
        let ctx = ClassifierContext {
            identity_ranges: vec![identity],
            ..base.clone()
        };
        assert_eq!(
            classify(&div(offset, length), a.addr, &ctx, &a.data, &b.data),
            expected,
            "{name}",
        );
    }
}

#[test]
fn sync_primitive_id_range_classifies_when_populated() {
    let r = region("data", 0x860000, 0x10000);
    let range: Range<u64> = 0x862000..0x862004;
    let ctx = ClassifierContext {
        sync_primitive_id_ranges: vec![range],
        ..ClassifierContext::default()
    };
    assert_eq!(
        classify(&div(0x2000, 4), r.addr, &ctx, &r.data, &r.data),
        DivergenceClass::SyncPrimitiveId,
    );
    assert_eq!(
        classify(&div(0x2004, 4), r.addr, &ctx, &r.data, &r.data),
        DivergenceClass::Unclassified,
    );
}

/// The [`ClassifierContext`] range field a [`RangeCase`] populates.
#[derive(Debug, Clone, Copy)]
enum RangeField {
    ElfHeader,
    SysProcParam,
}

/// One single-range classification case over a code region at 0x10000.
struct RangeCase {
    name: &'static str,
    field: RangeField,
    range: Range<u64>,
    region_len: u64,
    off: u64,
    len: u64,
    expected: DivergenceClass,
}

#[test]
fn range_boundaries_classify_as_recorded() {
    use RangeField::{ElfHeader, SysProcParam};
    let cases = [
        RangeCase {
            name: "elf header offset inside range",
            field: ElfHeader,
            range: 0x10000..0x10040,
            region_len: 0x40,
            off: 0x35,
            len: 1,
            expected: DivergenceClass::ElfHeader,
        },
        RangeCase {
            name: "elf header offset just past end",
            field: ElfHeader,
            range: 0x10000..0x10040,
            region_len: 0x40,
            off: 0x40,
            len: 1,
            expected: DivergenceClass::Unclassified,
        },
        RangeCase {
            name: "run straddling elf header end",
            field: ElfHeader,
            range: 0x10000..0x10040,
            region_len: 0x80,
            off: 0x38,
            len: 0x10,
            expected: DivergenceClass::Unclassified,
        },
        RangeCase {
            name: "run exactly filling elf header range",
            field: ElfHeader,
            range: 0x10000..0x10040,
            region_len: 0x40,
            off: 0x00,
            len: 0x40,
            expected: DivergenceClass::ElfHeader,
        },
        RangeCase {
            name: "run at elf header range start",
            field: ElfHeader,
            range: 0x10000..0x10040,
            region_len: 0x40,
            off: 0x00,
            len: 1,
            expected: DivergenceClass::ElfHeader,
        },
        RangeCase {
            name: "run ending at elf header range end",
            field: ElfHeader,
            range: 0x10000..0x10040,
            region_len: 0x40,
            off: 0x3F,
            len: 1,
            expected: DivergenceClass::ElfHeader,
        },
        RangeCase {
            name: "run inside populated sys_proc_param range",
            field: SysProcParam,
            range: 0x10700..0x10720,
            region_len: 0x800,
            off: 0x710,
            len: 0x10,
            expected: DivergenceClass::SysProcParam,
        },
    ];
    assert_eq!(cases.len(), 7);
    for case in &cases {
        let r = region("code", 0x10000, case.region_len);
        let mut ctx = ClassifierContext::default();
        match case.field {
            ElfHeader => ctx.elf_header_range = Some(case.range.clone()),
            SysProcParam => ctx.sys_proc_param_range = Some(case.range.clone()),
        }
        assert_eq!(
            classify(&div(case.off, case.len), r.addr, &ctx, &r.data, &r.data),
            case.expected,
            "{}: field {:?} range {:#x?} region_len {:#x} off {:#x} len {:#x}",
            case.name,
            case.field,
            case.range,
            case.region_len,
            case.off,
            case.len,
        );
    }
}

#[test]
fn empty_context_returns_unclassified_for_any_divergence() {
    let r = region("code", 0x10000, 0x40);
    let ctx = ClassifierContext::default();
    assert_eq!(
        classify(&div(0x10, 1), r.addr, &ctx, &r.data, &r.data),
        DivergenceClass::Unclassified
    );
}

#[test]
fn hle_opd_range_classifies_when_populated() {
    let mut r = region("data", 0x820000, 0x10000);
    let mut r_b = r.clone();
    let opd_range: Range<u64> = 0x824000..0x824400;
    // Fill every touched slot with in-window pointers sharing their
    // high 16 bits; the two runners disagree only in slot-index bits.
    for off in (0x4100..0x4200).step_by(4) {
        r.data[off..off + 4].copy_from_slice(&0x0082_1004u32.to_be_bytes());
        r_b.data[off..off + 4].copy_from_slice(&0x0082_1010u32.to_be_bytes());
    }
    let ctx = ClassifierContext {
        hle_opd_ranges: vec![opd_range],
        ..ClassifierContext::default()
    };
    let class = classify(&div(0x4100, 0x100), r.addr, &ctx, &r.data, &r_b.data);
    assert_eq!(class, DivergenceClass::HleOpdSlot);
}

#[test]
fn hle_opd_ranges_check_every_entry() {
    let mut r = region("data", 0x820000, 0x10000);
    let mut r_b = r.clone();
    for off in [0x0usize, 0x4000, 0x8000] {
        r.data[off..off + 4].copy_from_slice(&0x0082_1004u32.to_be_bytes());
        r_b.data[off..off + 4].copy_from_slice(&0x0082_1010u32.to_be_bytes());
    }
    let ctx = ClassifierContext {
        hle_opd_ranges: vec![0x820000..0x820004, 0x824000..0x824004, 0x828000..0x828004],
        ..ClassifierContext::default()
    };
    for off in [0x0u64, 0x4000, 0x8000] {
        assert_eq!(
            classify(&div(off, 4), r.addr, &ctx, &r.data, &r_b.data),
            DivergenceClass::HleOpdSlot
        );
    }
    assert_eq!(
        classify(&div(0x1000, 4), r.addr, &ctx, &r.data, &r_b.data),
        DivergenceClass::Unclassified
    );
}

/// The doc-claimed failure modes for the HleOpdSlot waiver, each
/// refusing containment-based classification: a diverging toc word
/// (zero is outside the pointer window), a pointer that left user
/// memory, and a slot past the region image's end.
#[test]
fn hle_opd_slot_refuses_non_pointer_shapes() {
    let mk = |a_val: u32, b_val: u32| {
        let mut r = region("data", 0x820000, 0x10000);
        let mut r_b = r.clone();
        r.data[0x4000..0x4004].copy_from_slice(&a_val.to_be_bytes());
        r_b.data[0x4000..0x4004].copy_from_slice(&b_val.to_be_bytes());
        (r, r_b)
    };
    let opd_range: Range<u64> = 0x824000..0x824400;
    let ctx = ClassifierContext {
        hle_opd_ranges: vec![opd_range],
        ..ClassifierContext::default()
    };

    // toc-shaped divergence: one side zero.
    let (r, r_b) = mk(0x0082_1004, 0);
    assert_eq!(
        classify(&div(0x4000, 4), r.addr, &ctx, &r.data, &r_b.data),
        DivergenceClass::Unclassified
    );

    // pointer crossed out of the user-memory window.
    let (r, r_b) = mk(0x0082_1004, 0x5000_0000);
    assert_eq!(
        classify(&div(0x4000, 4), r.addr, &ctx, &r.data, &r_b.data),
        DivergenceClass::Unclassified
    );

    // both in-window: waives regardless of how far apart the two
    // backends placed their resolved code.
    let (r, r_b) = mk(0x0082_1004, 0x0F83_1004);
    assert_eq!(
        classify(&div(0x4000, 4), r.addr, &ctx, &r.data, &r_b.data),
        DivergenceClass::HleOpdSlot
    );

    let (r, r_b) = mk(0x0082_1004, 0x0082_1010);
    assert_eq!(
        classify(&div(0x4000, 4), r.addr, &ctx, &r.data, &r_b.data),
        DivergenceClass::HleOpdSlot
    );
}

#[test]
fn hle_opd_slot_past_region_end_refuses() {
    // Range extends past the region image; a slot the image cannot
    // back must not waive.
    let r = region("data", 0x820000, 0x4002);
    let opd_range: Range<u64> = 0x824000..0x824400;
    let ctx = ClassifierContext {
        hle_opd_ranges: vec![opd_range],
        ..ClassifierContext::default()
    };
    assert_eq!(
        classify(&div(0x4000, 2), r.addr, &ctx, &r.data, &r.data),
        DivergenceClass::Unclassified
    );
}

/// A one-byte divergence inside a slot still checks the whole
/// covering 4-byte slot in both images.
#[test]
fn hle_opd_partial_slot_run_checks_covering_slot() {
    let mut r = region("data", 0x820000, 0x10000);
    let mut r_b = r.clone();
    r.data[0x4000..0x4004].copy_from_slice(&0x0082_1004u32.to_be_bytes());
    r_b.data[0x4000..0x4004].copy_from_slice(&0x0082_1010u32.to_be_bytes());
    let opd_range: Range<u64> = 0x824000..0x824400;
    let ctx = ClassifierContext {
        hle_opd_ranges: vec![opd_range],
        ..ClassifierContext::default()
    };
    assert_eq!(
        classify(&div(0x4003, 1), r.addr, &ctx, &r.data, &r_b.data),
        DivergenceClass::HleOpdSlot
    );
}

#[test]
fn from_observation_sets_elf_header_from_first_code_region() {
    let cases: [(&str, Vec<NamedMemoryRegion>); 2] = [
        (
            "code region beside a data region",
            vec![
                region("code", 0x10000, 0x800000),
                region("data", 0x820000, 0x80000),
            ],
        ),
        (
            "duplicated code region",
            vec![
                region("code", 0x10000, 0x800000),
                region("code", 0x20000, 0x800000),
            ],
        ),
    ];
    for (name, regions) in cases {
        let ctx = ClassifierContext::from_observation(&obs_with(regions))
            .unwrap_or_else(|e| panic!("{name}: from_observation refused: {e:?}"));
        assert_eq!(ctx.elf_header_range, Some(0x10000..0x10040), "{name}");
        assert!(ctx.sys_proc_param_range.is_none(), "{name}");
        assert!(ctx.hle_opd_ranges.is_empty(), "{name}");
    }
}

#[test]
fn from_observation_rejects_observation_without_code_region() {
    let err =
        ClassifierContext::from_observation(&obs_with(vec![region("data", 0x820000, 0x80000)]))
            .expect_err("observation without code region must Err");
    assert_eq!(err, ClassifierContextError::MissingCodeRegion);
}

#[test]
fn from_observation_rejects_short_code_region() {
    let err = ClassifierContext::from_observation(&obs_with(vec![region("code", 0x10000, 16)]))
        .expect_err("code region shorter than ELF_HEADER_SIZE must Err");
    assert_eq!(
        err,
        ClassifierContextError::ShortCodeRegion {
            len: 16,
            needed: ELF_HEADER_SIZE,
        }
    );
}

#[test]
fn existing_fixture_offsets_classify_as_elf_header() {
    // 0x35 is the low byte of ELF64 `e_ehsize` (BE).
    // 0x17 is the low byte of ELF64 `e_version` (BE).
    let r = region("code", 0x10000, 0x800000);
    let ctx = ClassifierContext::from_observation(&obs_with(vec![r.clone()]))
        .expect("well-formed code region must classify");
    assert_eq!(
        classify(&div(0x35, 1), r.addr, &ctx, &r.data, &r.data),
        DivergenceClass::ElfHeader
    );
    assert_eq!(
        classify(&div(0x17, 1), r.addr, &ctx, &r.data, &r.data),
        DivergenceClass::ElfHeader
    );
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "ClassifierContext ranges overlap")]
fn overlapping_ranges_panic_disjoint_check_in_debug() {
    let ctx = ClassifierContext {
        elf_header_range: Some(0x10000..0x10040),
        sys_proc_param_range: Some(0x10020..0x10080),
        hle_opd_ranges: Vec::new(),
        sync_primitive_id_ranges: Vec::new(),
        identity_ranges: Vec::new(),
    };
    ctx.debug_assert_disjoint();
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "identity_ranges")]
fn an_identity_range_overlapping_a_handle_slot_panics_disjoint_check_in_debug() {
    let handle: Range<u64> = 0x862000..0x862004;
    let identity: Range<u64> = 0x862002..0x862008;
    let ctx = ClassifierContext {
        sync_primitive_id_ranges: vec![handle],
        identity_ranges: vec![identity],
        ..ClassifierContext::default()
    };
    ctx.debug_assert_disjoint();
}

#[test]
fn abutting_ranges_pass_disjoint_check() {
    let ctx = ClassifierContext {
        elf_header_range: Some(0x10000..0x10040),
        sys_proc_param_range: Some(0x10040..0x10080),
        hle_opd_ranges: Vec::new(),
        sync_primitive_id_ranges: Vec::new(),
        identity_ranges: Vec::new(),
    };
    ctx.debug_assert_disjoint();
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "is inverted")]
fn inverted_range_panics_disjoint_check_in_debug() {
    #[allow(
        clippy::reversed_empty_ranges,
        reason = "range inversion is the regression under test"
    )]
    let ctx = ClassifierContext {
        elf_header_range: Some(0x10040..0x10000),
        sys_proc_param_range: None,
        hle_opd_ranges: Vec::new(),
        sync_primitive_id_ranges: Vec::new(),
        identity_ranges: Vec::new(),
    };
    ctx.debug_assert_disjoint();
}

fn region_with_word(addr: u64, offset: usize, word: u32) -> NamedMemoryRegion {
    let mut r = region("data", addr, 0x100);
    r.data[offset..offset + 4].copy_from_slice(&word.to_be_bytes());
    r
}

/// A `sys_mutex` id as the comparison runner's dumps spell one: the
/// [`SYS_MUTEX_OBJECT`] class id in the top byte over that runner's
/// own per-class index.
const RUNNER_MUTEX_ID: u32 = (SYS_MUTEX_OBJECT << 24) | 0x300;

/// A `sys_mutex` id as CellGov's kernel-id table mints one.
const CELLGOV_MUTEX_ID: u32 =
    cellgov_ps3_abi::lv2::kernel_id::compose(SYS_MUTEX_OBJECT, 0x12, 0x26);

#[test]
fn a_word_holding_each_runners_kernel_id_shape_classifies_without_a_populated_range() {
    let a = region_with_word(0x860000, 0x40, CELLGOV_MUTEX_ID);
    let b = region_with_word(0x860000, 0x40, RUNNER_MUTEX_ID);
    let ctx = ClassifierContext::default();
    // The bytes agree at 0x40 (the class id) and at 0x43 (0x00), and
    // differ at 0x41..0x43: the generation and slot against the
    // runner's index.
    assert_eq!(
        classify(&div(0x41, 2), a.addr, &ctx, &a.data, &b.data),
        DivergenceClass::SyncPrimitiveId
    );
    assert_eq!(
        classify(&div(0x42, 1), a.addr, &ctx, &a.data, &b.data),
        DivergenceClass::SyncPrimitiveId
    );
    assert_eq!(
        classify(&div(0x40, 4), b.addr, &ctx, &b.data, &a.data),
        DivergenceClass::SyncPrimitiveId,
        "sides may arrive in either order"
    );
}

#[test]
fn a_word_with_only_one_kernel_id_shape_stays_unclassified() {
    let ctx = ClassifierContext::default();
    let cg = region_with_word(0x860000, 0x40, CELLGOV_MUTEX_ID);
    let zero = region_with_word(0x860000, 0x40, 0);
    assert_eq!(
        classify(&div(0x40, 4), cg.addr, &ctx, &cg.data, &zero.data),
        DivergenceClass::Unclassified,
        "a handle CellGov minted against nothing on the other side is a real gap"
    );
    let runner = region_with_word(0x860000, 0x40, RUNNER_MUTEX_ID);
    assert_eq!(
        classify(&div(0x40, 4), runner.addr, &ctx, &runner.data, &zero.data),
        DivergenceClass::Unclassified
    );
}

#[test]
fn a_run_crossing_a_word_boundary_is_not_a_handle_pair() {
    let ctx = ClassifierContext::default();
    let mut a = region_with_word(0x860000, 0x40, CELLGOV_MUTEX_ID);
    let mut b = region_with_word(0x860000, 0x40, RUNNER_MUTEX_ID);
    a.data[0x44] = 1;
    b.data[0x44] = 2;
    assert_eq!(
        classify(&div(0x40, 5), a.addr, &ctx, &a.data, &b.data),
        DivergenceClass::Unclassified
    );
}
