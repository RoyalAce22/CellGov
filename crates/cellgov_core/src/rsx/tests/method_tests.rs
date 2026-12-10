//! NV command-header decoding, method-table registration, and NV406E/NV4097 handler behavior.

use super::*;

fn hdr(cmd: u32) -> NvMethodHeader {
    decode_header(cmd)
}

// Mask both fields so a typo cannot silently set a control-flow flag bit.
fn method_header(method: u32, count: u32) -> u32 {
    ((count & NV_COUNT_MASK_11) << NV_COUNT_SHIFT) | (method & NV_METHOD_MASK)
}

fn method_header_ni(method: u32, count: u32) -> u32 {
    method_header(method, count) | NV_FLAG_NON_INCREMENT
}

#[test]
fn nop_is_zero_count_increment() {
    let h = hdr(0x0000_0000);
    assert_eq!(h, NvMethodHeader::normal(NvCommandKind::Increment, 0, 0));
}

#[test]
fn increment_normal_method() {
    let h = hdr(method_header(NV406E_SET_REFERENCE as u32, 1));
    assert_eq!(h.kind, NvCommandKind::Increment);
    assert_eq!(h.method, NV406E_SET_REFERENCE);
    assert_eq!(h.count, 1);
}

#[test]
fn increment_semaphore_pair() {
    let off = hdr(method_header(NV406E_SEMAPHORE_OFFSET as u32, 1));
    let rel = hdr(method_header(NV406E_SEMAPHORE_RELEASE as u32, 1));
    assert_eq!(off.method, 0x0064);
    assert_eq!(rel.method, 0x006C);
    assert_eq!(off.count, 1);
    assert_eq!(rel.count, 1);
}

#[test]
fn non_increment_method() {
    let h = hdr(method_header_ni(0x1818, 32));
    assert_eq!(h.kind, NvCommandKind::NonIncrement);
    assert_eq!(h.method, 0x1818);
    assert_eq!(h.count, 32);
}

#[test]
fn count_field_spans_11_bits() {
    let h = hdr(method_header(0x0100, 2047));
    assert_eq!(h.count, 2047);
    let h = hdr(method_header(0x0100, 0x7FF));
    assert_eq!(h.count, 0x7FF);
}

#[test]
fn method_address_preserves_subchannel_bits() {
    let h = hdr(method_header(GCM_FLIP_COMMAND as u32, 1));
    assert_eq!(h.method, 0xFEAC);
}

#[test]
fn method_address_zero_in_low_bits() {
    let raw = method_header(0x0053, 1);
    let h = hdr(raw);
    assert_eq!(h.method, 0x0050, "low 2 bits masked off");
}

/// Control-flow and malformed header words, each with the kind it
/// decodes to. A `Malformed` row carries the raw word verbatim.
const DECODE: &[(&str, u32, NvCommandKind)] = &[
    (
        "old jump",
        0x2000_1000 | NV_FLAG_JUMP,
        NvCommandKind::Jump { offset: 0x1000 },
    ),
    (
        "old jump to bit 18",
        NV_FLAG_JUMP | 0x0004_0000,
        NvCommandKind::Jump {
            offset: 0x0004_0000,
        },
    ),
    (
        "old jump to the maximum 29-bit offset",
        NV_FLAG_JUMP | 0x1FFF_FFFC,
        NvCommandKind::Jump {
            offset: 0x1FFF_FFFC,
        },
    ),
    (
        "old jump with bit 31 set",
        0x8000_0000 | NV_FLAG_JUMP,
        NvCommandKind::Malformed {
            raw: 0x8000_0000 | NV_FLAG_JUMP,
        },
    ),
    (
        "new jump",
        NV_FLAG_NEW_JUMP | 0x0003_0000,
        NvCommandKind::NewJump {
            offset: 0x0003_0000,
        },
    ),
    (
        "call",
        NV_FLAG_CALL | 0x0010_1000,
        NvCommandKind::Call {
            offset: 0x0010_1000,
        },
    ),
    ("return", NV_FLAG_RETURN, NvCommandKind::Return),
    (
        "return with extra bits",
        NV_FLAG_RETURN | 0x0004_0000,
        NvCommandKind::Malformed {
            raw: NV_FLAG_RETURN | 0x0004_0000,
        },
    ),
    (
        "return with a stray method",
        NV_FLAG_RETURN | 0x0000_0050,
        NvCommandKind::Malformed {
            raw: NV_FLAG_RETURN | 0x0000_0050,
        },
    ),
    (
        "bit 31 alone",
        0x8000_0000,
        NvCommandKind::Malformed { raw: 0x8000_0000 },
    ),
    (
        "reserved bit 16",
        0x0001_0000,
        NvCommandKind::Malformed { raw: 0x0001_0000 },
    ),
    // The pusher tests only the low two bits for a new JUMP, so it reads
    // this word as a new JUMP to 0x2000_0000. The narrower bits 31..=29
    // screen in `decode_header` refuses it.
    (
        "jump plus new jump",
        NV_FLAG_JUMP | NV_FLAG_NEW_JUMP,
        NvCommandKind::Malformed {
            raw: NV_FLAG_JUMP | NV_FLAG_NEW_JUMP,
        },
    ),
    (
        "return plus call decodes as a call",
        NV_FLAG_RETURN | NV_FLAG_CALL,
        NvCommandKind::Call {
            offset: NV_FLAG_RETURN & NV_CALL_OFFSET_MASK,
        },
    ),
    (
        "return plus new jump decodes as a new jump",
        NV_FLAG_RETURN | NV_FLAG_NEW_JUMP,
        NvCommandKind::NewJump {
            offset: NV_FLAG_RETURN & NV_NEW_JUMP_OFFSET_MASK,
        },
    ),
    (
        "call with bit 31 set drops the high bit",
        0x8000_0000 | NV_FLAG_CALL,
        NvCommandKind::Call { offset: 0 },
    ),
    (
        "call with the jump flag drops the jump bit",
        NV_FLAG_JUMP | NV_FLAG_CALL,
        NvCommandKind::Call {
            offset: NV_FLAG_JUMP & NV_CALL_OFFSET_MASK,
        },
    ),
];

#[test]
fn header_words_decode_as_recorded() {
    assert_eq!(DECODE.len(), 16);
    for &(name, raw, expected) in DECODE {
        assert_eq!(hdr(raw).kind, expected, "{name}: header {raw:#010x}");
    }
}

#[test]
fn table_new_is_empty() {
    let t = NvMethodTable::new();
    assert_eq!(t.len(), 0);
    assert!(t.is_empty());
}

#[test]
fn table_lookup_unregistered_method_returns_none() {
    let t = NvMethodTable::new();
    assert!(t.lookup(NV406E_SEMAPHORE_OFFSET).is_none());
    assert!(t.lookup(NV4097_GET_REPORT).is_none());
    assert!(t.lookup(GCM_FLIP_COMMAND).is_none());
}

fn fresh_state() -> (RsxFifoCursor, RsxSemaphoreOffsets, Vec<Effect>) {
    (
        RsxFifoCursor::new(),
        RsxSemaphoreOffsets::default(),
        Vec::new(),
    )
}

fn ctx_for<'a>(
    cursor: &'a mut RsxFifoCursor,
    sem_offsets: &'a mut RsxSemaphoreOffsets,
    emitted: &'a mut Vec<Effect>,
) -> NvDispatchContext<'a> {
    NvDispatchContext {
        cursor,
        sem_offsets,
        label_base: 0,
        emitted,
        now: GuestTicks::ZERO,
        labels_refused: 0,
        labels_unaligned: 0,
        reports_unmodeled: 0,
    }
}

fn noop_handler(_ctx: &mut NvDispatchContext<'_>, _args: &[u32]) {}

#[test]
fn table_register_inserts_and_returns_none_on_fresh_slot() {
    let mut t = NvMethodTable::new();
    let prior = t.register(NV406E_SEMAPHORE_OFFSET, noop_handler);
    assert!(prior.is_none());
    assert_eq!(t.len(), 1);
    assert!(t.lookup(NV406E_SEMAPHORE_OFFSET).is_some());
}

#[test]
fn table_register_replaces_prior_handler() {
    fn handler_a(_ctx: &mut NvDispatchContext<'_>, _args: &[u32]) {}
    fn handler_b(_ctx: &mut NvDispatchContext<'_>, _args: &[u32]) {}
    let mut t = NvMethodTable::new();
    t.register(NV406E_SEMAPHORE_OFFSET, handler_a);
    let prior = t.register(NV406E_SEMAPHORE_OFFSET, handler_b);
    assert!(prior.is_some());
    assert_eq!(t.len(), 1, "same slot replaced, not appended");
}

#[test]
fn table_register_unique_succeeds_on_fresh_slot() {
    let mut t = NvMethodTable::new();
    let result = t.register_unique(NV406E_SEMAPHORE_OFFSET, noop_handler);
    assert!(result.is_ok());
    assert_eq!(t.len(), 1);
}

#[test]
fn table_register_unique_fails_on_collision_with_method_id() {
    fn handler_a(_ctx: &mut NvDispatchContext<'_>, _args: &[u32]) {}
    fn handler_b(_ctx: &mut NvDispatchContext<'_>, _args: &[u32]) {}
    let mut t = NvMethodTable::new();
    t.register_unique(NV406E_SEMAPHORE_OFFSET, handler_a)
        .unwrap();
    let err = t
        .register_unique(NV406E_SEMAPHORE_OFFSET, handler_b)
        .expect_err("collision must surface");
    assert_eq!(
        err.method, NV406E_SEMAPHORE_OFFSET,
        "error carries the offending method id"
    );
    assert_eq!(t.len(), 1, "failed unique-registration does not mutate");
}

// Reset TRUN_*_CALLS before each test that reuses trun_*_handler.
use std::sync::atomic::{AtomicU32, Ordering};
static TRUN_A_CALLS: AtomicU32 = AtomicU32::new(0);
static TRUN_B_CALLS: AtomicU32 = AtomicU32::new(0);
fn trun_a_handler(_ctx: &mut NvDispatchContext<'_>, _args: &[u32]) {
    TRUN_A_CALLS.fetch_add(1, Ordering::SeqCst);
}
fn trun_b_handler(_ctx: &mut NvDispatchContext<'_>, _args: &[u32]) {
    TRUN_B_CALLS.fetch_add(1, Ordering::SeqCst);
}

#[test]
fn table_register_unique_does_not_overwrite_on_failure() {
    // Side-channel check: a lookup-returns-Some assertion would
    // pass even if the overwrite had succeeded, so observe which
    // handler actually fires via its counter.
    TRUN_A_CALLS.store(0, Ordering::SeqCst);
    TRUN_B_CALLS.store(0, Ordering::SeqCst);

    let mut t = NvMethodTable::new();
    t.register_unique(NV406E_SEMAPHORE_OFFSET, trun_a_handler)
        .unwrap();
    let _ = t.register_unique(NV406E_SEMAPHORE_OFFSET, trun_b_handler);

    let h = t
        .lookup(NV406E_SEMAPHORE_OFFSET)
        .expect("handler still registered");
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    h(&mut ctx, &[]);

    assert_eq!(
        TRUN_A_CALLS.load(Ordering::SeqCst),
        1,
        "handler_a fired (prior handler preserved)"
    );
    assert_eq!(
        TRUN_B_CALLS.load(Ordering::SeqCst),
        0,
        "handler_b did NOT fire (overwrite attempted and rejected)"
    );
}

// --- NV406E semaphore handlers ---

#[test]
fn nv406e_semaphore_offset_sets_only_the_channel_class_register() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    nv406e_semaphore_offset(&mut ctx, &[0x1234_5678]);
    assert_eq!(
        sem_offsets,
        RsxSemaphoreOffsets {
            nv406e: 0x1234_5678,
            nv4097: 0,
        }
    );
    assert!(emitted.is_empty(), "offset handler emits nothing");
}

#[test]
fn nv406e_semaphore_release_emits_label_write_with_current_offset() {
    let mut cursor = RsxFifoCursor::new();
    let mut sem_offsets = RsxSemaphoreOffsets {
        nv406e: 0x80,
        nv4097: 0,
    };
    let mut emitted: Vec<Effect> = Vec::new();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    nv406e_semaphore_release(&mut ctx, &[0xAABB_CCDD]);
    assert_eq!(
        emitted.as_slice(),
        &[Effect::RsxLabelWrite {
            offset: 0x80,
            value: 0xAABB_CCDD,
        }]
    );
}

/// Offset handler, release handler, offset argument, release argument,
/// and the value the release writes.
type SemaphorePair = (
    &'static str,
    NvMethodHandler,
    NvMethodHandler,
    u32,
    u32,
    u32,
);

const SEMAPHORE_PAIRS: &[SemaphorePair] = &[
    (
        "nv406e",
        nv406e_semaphore_offset,
        nv406e_semaphore_release,
        0x100,
        42,
        42,
    ),
    // 0xAADD_CCBB is the pre-swap of 0xAABB_CCDD.
    (
        "nv4097 back end",
        nv4097_set_semaphore_offset,
        nv4097_back_end_write_semaphore_release,
        0x10,
        0xAADD_CCBB,
        0xAABB_CCDD,
    ),
];

#[test]
fn an_offset_then_release_pair_writes_at_the_stored_offset() {
    assert_eq!(SEMAPHORE_PAIRS.len(), 2);
    for &(name, set_offset, release, offset, arg, value) in SEMAPHORE_PAIRS {
        let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
        let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
        set_offset(&mut ctx, &[offset]);
        release(&mut ctx, &[arg]);
        assert_eq!(
            emitted.as_slice(),
            &[Effect::RsxLabelWrite { offset, value }],
            "{name}: offset {offset:#x}, release {arg:#010x}"
        );
    }
}

/// Two offset writes in order, the release handler, the offset the
/// release writes at, and the release argument.
type InterleavedOffsets = (
    &'static str,
    [(NvMethodHandler, u32); 2],
    NvMethodHandler,
    u32,
    u32,
);

/// Two offset writes, one per class, then a release of one class: the
/// release reads its own class's offset.
const INTERLEAVED_CLASS_OFFSETS: &[InterleavedOffsets] = &[
    (
        "nv4097 back-end release after an nv406e offset",
        [
            (nv4097_set_semaphore_offset, 0x20),
            (nv406e_semaphore_offset, 0x14),
        ],
        nv4097_back_end_write_semaphore_release,
        0x20,
        0xAABB_CCDD,
    ),
    (
        "nv406e release after an nv4097 offset",
        [
            (nv406e_semaphore_offset, 0x14),
            (nv4097_set_semaphore_offset, 0x20),
        ],
        nv406e_semaphore_release,
        0x14,
        0xAABB_CCDD,
    ),
];

#[test]
fn a_release_reads_its_own_class_offset_after_the_other_class_sets_one() {
    assert_eq!(INTERLEAVED_CLASS_OFFSETS.len(), 2);
    for &(name, offsets, release, offset, arg) in INTERLEAVED_CLASS_OFFSETS {
        let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
        let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
        for (set_offset, value) in offsets {
            set_offset(&mut ctx, &[value]);
        }
        release(&mut ctx, &[arg]);
        assert_eq!(ctx.labels_unaligned, 0, "{name}: refused as unaligned");
        let written = emitted
            .iter()
            .map(|effect| match *effect {
                Effect::RsxLabelWrite { offset, .. } => Some(offset),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(written, [Some(offset)], "{name}: label write offsets");
    }
}

#[test]
fn nv406e_release_without_prior_offset_writes_at_offset_zero() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    nv406e_semaphore_release(&mut ctx, &[9]);
    assert_eq!(
        emitted.as_slice(),
        &[Effect::RsxLabelWrite {
            offset: 0,
            value: 9,
        }]
    );
}

// --- NV406E_SET_REFERENCE handler ---

#[test]
fn nv406e_set_reference_stores_arg_into_cursor_current_reference() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    nv406e_set_reference(&mut ctx, &[0xCAFE_BABE]);
    assert_eq!(cursor.current_reference(), 0xCAFE_BABE);
    assert_eq!(
        sem_offsets,
        RsxSemaphoreOffsets::default(),
        "reference handler must not touch the semaphore offsets"
    );
    assert!(emitted.is_empty(), "reference handler emits no effect");
}

#[test]
fn nv406e_set_reference_overwrites_prior_reference() {
    let mut cursor = RsxFifoCursor::new();
    cursor.set_reference(0x1111);
    let mut sem_offsets = RsxSemaphoreOffsets::default();
    let mut emitted: Vec<Effect> = Vec::new();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    nv406e_set_reference(&mut ctx, &[0x2222]);
    assert_eq!(
        cursor.current_reference(),
        0x2222,
        "later SET_REFERENCE overwrites earlier one; Sony reference semantics are last-writer-wins"
    );
}

// --- NV4097 GCM_FLIP_COMMAND handler ---

#[test]
fn nv4097_flip_buffer_emits_rsx_flip_request_with_buffer_index() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    nv4097_flip_buffer(&mut ctx, &[3]);
    assert_eq!(
        emitted.as_slice(),
        &[Effect::RsxFlipRequest { buffer_index: 3 }]
    );
}

#[test]
fn nv4097_flip_buffer_truncates_large_arg_to_buffer_index_byte() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    nv4097_flip_buffer(&mut ctx, &[0x1234_56FF]);
    assert_eq!(
        emitted.as_slice(),
        &[Effect::RsxFlipRequest { buffer_index: 0xFF }]
    );
}

// --- NV4097 GET_REPORT handler ---

fn ctx_with_time<'a>(
    cursor: &'a mut RsxFifoCursor,
    sem_offsets: &'a mut RsxSemaphoreOffsets,
    emitted: &'a mut Vec<Effect>,
    now: GuestTicks,
) -> NvDispatchContext<'a> {
    ctx_with_time_and_label_base(cursor, sem_offsets, emitted, now, 0)
}

fn ctx_with_time_and_label_base<'a>(
    cursor: &'a mut RsxFifoCursor,
    sem_offsets: &'a mut RsxSemaphoreOffsets,
    emitted: &'a mut Vec<Effect>,
    now: GuestTicks,
    label_base: u32,
) -> NvDispatchContext<'a> {
    NvDispatchContext {
        cursor,
        sem_offsets,
        label_base,
        emitted,
        now,
        labels_refused: 0,
        labels_unaligned: 0,
        reports_unmodeled: 0,
    }
}

#[test]
fn nv4097_get_report_emits_label_write_at_arg_offset() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_with_time(
        &mut cursor,
        &mut sem_offsets,
        &mut emitted,
        // 399 ticks are 125 ns.
        GuestTicks::new(399),
    );
    let report_arg = 0x0100_0040u32;
    nv4097_get_report(&mut ctx, &[report_arg]);
    assert_eq!(
        emitted.as_slice(),
        &[Effect::RsxReportTimerWrite {
            offset: 0x0100_0040,
            value: 125,
        }]
    );
}

#[test]
fn nv4097_get_report_writes_guest_time_in_nanoseconds() {
    fn emit_with_time(ticks: u64) -> u32 {
        let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
        let mut ctx = ctx_with_time(
            &mut cursor,
            &mut sem_offsets,
            &mut emitted,
            GuestTicks::new(ticks),
        );
        nv4097_get_report(&mut ctx, &[0x0u32]);
        match emitted[0] {
            Effect::RsxReportTimerWrite { value, .. } => value,
            _ => panic!("expected RsxReportTimerWrite"),
        }
    }
    assert_eq!(emit_with_time(0), 0);
    assert_eq!(emit_with_time(3_192), 1_000);
    // A partial nanosecond rounds down.
    assert_eq!(emit_with_time(3), 0);
    assert_eq!(emit_with_time(4), 1);
    // Truncation to low 32 bits is the oracle's timestamp-slot contract.
    let past_u32 = cellgov_time::nsec_to_ticks(0x1_0000_0001) + 1;
    assert_eq!(emit_with_time(past_u32), 1);
}

#[test]
fn nv4097_get_report_passes_full_u32_as_offset() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_with_time(
        &mut cursor,
        &mut sem_offsets,
        &mut emitted,
        GuestTicks::new(3_192),
    );
    nv4097_get_report(&mut ctx, &[0xFF12_3456u32]);
    assert_eq!(
        emitted.as_slice(),
        &[Effect::RsxReportTimerWrite {
            offset: 0xFF12_3456,
            value: 1_000,
        }]
    );
}

/// The argument's offset field is relative to the report block, so a
/// base-relative dispatch has to clear the semaphore and notify
/// blocks in front of it.
#[test]
fn a_report_offset_lands_in_the_report_block_under_a_label_base() {
    use cellgov_ps3_abi::lv2::rsx::driver_info_init::REPORTS_REPORT_OFFSET;
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_with_time_and_label_base(
        &mut cursor,
        &mut sem_offsets,
        &mut emitted,
        GuestTicks::new(3_192),
        0x3020_0000,
    );
    nv4097_get_report(&mut ctx, &[0x30]);
    assert_eq!(
        emitted.as_slice(),
        &[
            Effect::RsxReportTimerWrite {
                offset: REPORTS_REPORT_OFFSET + 0x30,
                value: 0,
            },
            Effect::RsxReportTimerWrite {
                offset: REPORTS_REPORT_OFFSET + 0x34,
                value: 1_000,
            },
        ]
    );
}

/// Under a label base the argument's top byte is the report type, as
/// libgcm's SetReport packs it; the record lands at the low 24 bits.
#[test]
fn a_report_type_in_the_top_byte_does_not_move_the_record() {
    use cellgov_ps3_abi::lv2::rsx::driver_info_init::REPORTS_REPORT_OFFSET;
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_with_time_and_label_base(
        &mut cursor,
        &mut sem_offsets,
        &mut emitted,
        GuestTicks::new(5),
        0x3020_0000,
    );
    nv4097_get_report(&mut ctx, &[0x0100_0010]);
    let offsets: Vec<u32> = emitted
        .iter()
        .map(|e| match e {
            Effect::RsxReportTimerWrite { offset, .. } => *offset,
            other => panic!("expected RsxReportTimerWrite, got {other:?}"),
        })
        .collect();
    assert_eq!(
        offsets,
        [REPORTS_REPORT_OFFSET + 0x10, REPORTS_REPORT_OFFSET + 0x14]
    );
}

/// Report entry 0 must not resolve onto semaphore slot 0, which is
/// what an unbased offset of zero would hit.
#[test]
fn report_entry_zero_does_not_alias_semaphore_slot_zero() {
    use cellgov_ps3_abi::lv2::rsx::driver_info_init::REPORTS_REPORT_OFFSET;
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_with_time_and_label_base(
        &mut cursor,
        &mut sem_offsets,
        &mut emitted,
        GuestTicks::new(3),
        0x3020_0000,
    );
    nv4097_get_report(&mut ctx, &[0]);
    let Effect::RsxReportTimerWrite { offset, .. } = emitted[0] else {
        panic!("expected RsxReportTimerWrite");
    };
    assert_eq!(offset, REPORTS_REPORT_OFFSET);
    assert_ne!(offset, 0);
}

/// No other test varies the selected report DMA object, so this table
/// cannot join one. The refusal holds in the absolute regime too.
#[test]
fn a_report_through_a_non_local_report_dma_is_refused_in_either_regime() {
    // (what, label base, handle selected before the report, refused).
    let rows: [(&str, u32, Option<u32>, bool); 6] = [
        ("absolute, an arbitrary handle", 0, Some(0x1234_5678), true),
        ("absolute, no select", 0, None, false),
        (
            "absolute, the local report block",
            0,
            Some(CONTEXT_DMA_REPORT_LOCATION_LOCAL),
            false,
        ),
        (
            "label base, an arbitrary handle",
            0x3020_0000,
            Some(0x1234_5678),
            true,
        ),
        ("label base, no select", 0x3020_0000, None, false),
        (
            "label base, the local report block",
            0x3020_0000,
            Some(CONTEXT_DMA_REPORT_LOCATION_LOCAL),
            false,
        ),
    ];
    for (what, label_base, handle, refused) in rows {
        let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
        let mut ctx = ctx_with_time_and_label_base(
            &mut cursor,
            &mut sem_offsets,
            &mut emitted,
            GuestTicks::new(5),
            label_base,
        );
        if let Some(handle) = handle {
            nv4097_set_context_dma_report(&mut ctx, &[handle]);
        }
        nv4097_get_report(&mut ctx, &[0x10]);
        let unmodeled = ctx.reports_unmodeled;
        assert_eq!(
            (emitted.is_empty(), unmodeled),
            (refused, u32::from(refused)),
            "{what}: (nothing emitted, refusals)"
        );
    }
}

/// The semaphore families stay base-relative with no block offset --
/// only the report block sits behind one.
#[test]
fn a_semaphore_release_under_a_label_base_carries_the_bare_offset() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_with_time_and_label_base(
        &mut cursor,
        &mut sem_offsets,
        &mut emitted,
        GuestTicks::ZERO,
        0x3020_0000,
    );
    nv406e_semaphore_offset(&mut ctx, &[0x20]);
    nv406e_semaphore_release(&mut ctx, &[0xAABB_CCDD]);
    assert_eq!(
        emitted.as_slice(),
        &[Effect::RsxLabelWrite {
            offset: 0x20,
            value: 0xAABB_CCDD,
        }]
    );
}

/// What a label handler does with one write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LabelFate {
    Emits,
    OutOfBlock,
    Unaligned,
}

/// Handler, argument, semaphore offset, label base, and the fate of the
/// write. Each refused case counts one refusal on its own counter.
///
/// No console capture holds an unaligned semaphore release: it can
/// raise an RSX exception that wedges the shared GPU channel, so no
/// probe sends one. The `Unaligned` rows hold CellGov's refusal, which
/// writes no guest bytes; what the console's channel does after such a
/// release is not modeled.
const LABEL_BLOCK_BOUNDS: &[(&str, NvMethodHandler, u32, u32, u32, LabelFate)] = &[
    (
        "nv406e last semaphore word",
        nv406e_semaphore_release,
        1,
        0xFFC,
        0x3020_0000,
        LabelFate::Emits,
    ),
    (
        "nv406e half-word offset",
        nv406e_semaphore_release,
        1,
        0x2,
        0x3020_0000,
        LabelFate::Unaligned,
    ),
    (
        "nv406e odd offset in the absolute regime",
        nv406e_semaphore_release,
        1,
        0x1_0001,
        0,
        LabelFate::Unaligned,
    ),
    (
        "nv406e word across the block end",
        nv406e_semaphore_release,
        1,
        0xFFE,
        0x3020_0000,
        LabelFate::Unaligned,
    ),
    (
        "nv406e past the semaphore block",
        nv406e_semaphore_release,
        1,
        0x1000,
        0x3020_0000,
        LabelFate::OutOfBlock,
    ),
    (
        "nv4097 back end word-aligned offset",
        nv4097_back_end_write_semaphore_release,
        1,
        0x4,
        0x3020_0000,
        LabelFate::Unaligned,
    ),
    (
        "nv4097 back end 8-byte offset in the absolute regime",
        nv4097_back_end_write_semaphore_release,
        1,
        0x1_0008,
        0,
        LabelFate::Unaligned,
    ),
    (
        "nv4097 back end last aligned semaphore slot",
        nv4097_back_end_write_semaphore_release,
        1,
        0xFF0,
        0x3020_0000,
        LabelFate::Emits,
    ),
    (
        "nv4097 back end past the semaphore block",
        nv4097_back_end_write_semaphore_release,
        1,
        0x1400,
        0x3020_0000,
        LabelFate::OutOfBlock,
    ),
    (
        "nv4097 last report record",
        nv4097_get_report,
        0x7FF0,
        0,
        0x3020_0000,
        LabelFate::Emits,
    ),
    (
        "nv4097 timer across the block end",
        nv4097_get_report,
        0x7FFC,
        0,
        0x3020_0000,
        LabelFate::OutOfBlock,
    ),
    (
        "nv4097 past the report block",
        nv4097_get_report,
        0x8000,
        0,
        0x3020_0000,
        LabelFate::OutOfBlock,
    ),
];

#[test]
fn a_label_outside_its_method_block_or_unaligned_is_refused() {
    assert_eq!(LABEL_BLOCK_BOUNDS.len(), 12);
    for &(name, handler, arg, offset, label_base, fate) in LABEL_BLOCK_BOUNDS {
        let mut cursor = RsxFifoCursor::new();
        let mut sem_offsets = RsxSemaphoreOffsets {
            nv406e: offset,
            nv4097: offset,
        };
        let mut emitted: Vec<Effect> = Vec::new();
        let mut ctx = ctx_with_time_and_label_base(
            &mut cursor,
            &mut sem_offsets,
            &mut emitted,
            GuestTicks::new(5),
            label_base,
        );
        handler(&mut ctx, &[arg]);
        let counts = (ctx.labels_refused, ctx.labels_unaligned);
        let expected = (
            u32::from(fate == LabelFate::OutOfBlock),
            u32::from(fate == LabelFate::Unaligned),
        );
        assert_eq!(counts, expected, "{name}: (out of block, unaligned)");
        assert_eq!(
            !emitted.is_empty(),
            fate == LabelFate::Emits,
            "{name}: emitted {emitted:?}"
        );
    }
}

const HANDLERS: &[(&str, NvMethodHandler)] = &[
    ("gcm driver queue slot 0", gcm_driver_queue::<0>),
    ("nv406e semaphore offset", nv406e_semaphore_offset),
    ("nv406e semaphore release", nv406e_semaphore_release),
    (
        "nv406e set context dma semaphore",
        nv406e_set_context_dma_semaphore,
    ),
    ("nv406e set reference", nv406e_set_reference),
    ("nv4097 flip buffer", nv4097_flip_buffer),
    ("nv4097 get report", nv4097_get_report),
    (
        "nv4097 set context dma report",
        nv4097_set_context_dma_report,
    ),
    ("nv4097 set semaphore offset", nv4097_set_semaphore_offset),
    (
        "nv4097 back-end semaphore release",
        nv4097_back_end_write_semaphore_release,
    ),
];

#[test]
fn handlers_ignore_empty_args() {
    assert_eq!(HANDLERS.len(), 10);
    for &(name, handler) in HANDLERS {
        let mut cursor = RsxFifoCursor::new();
        cursor.set_reference(0xDEAD_BEEF);
        let untouched = RsxSemaphoreOffsets {
            nv406e: 0xDEAD_BEEF,
            nv4097: 0xFEED_FACE,
        };
        let mut sem_offsets = untouched;
        let mut emitted: Vec<Effect> = Vec::new();
        handler(
            &mut ctx_with_time(
                &mut cursor,
                &mut sem_offsets,
                &mut emitted,
                GuestTicks::new(5),
            ),
            &[],
        );
        assert_eq!(sem_offsets, untouched, "{name}: semaphore offsets moved");
        assert_eq!(
            cursor.current_reference(),
            0xDEAD_BEEF,
            "{name}: reference moved"
        );
        assert!(!cursor.methods_stopped(), "{name}: methods stopped");
        assert_eq!(cursor.report_dma(), None, "{name}: report dma selected");
        assert!(emitted.is_empty(), "{name}: emitted {emitted:?}");
    }
}

// --- NV4097 back-end semaphore handlers ---

#[test]
fn back_end_semaphore_value_swap_is_its_own_inverse() {
    for sample in [
        0x0000_0000u32,
        0xFFFF_FFFFu32,
        0x1122_3344u32,
        0xAA00_BBFFu32,
        0x1234_5678u32,
    ] {
        assert_eq!(
            back_end_semaphore_value_swap(back_end_semaphore_value_swap(sample)),
            sample,
            "swap is involutive on {sample:#010x}"
        );
    }
}

#[test]
fn back_end_semaphore_value_swap_exchanges_bytes_0_and_2() {
    assert_eq!(
        back_end_semaphore_value_swap(0x1122_3344),
        0x1144_3322,
        "bytes: [11 22 33 44] -> [11 44 33 22]"
    );
}

#[test]
fn nv4097_set_semaphore_offset_sets_only_the_3d_class_register() {
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    nv4097_set_semaphore_offset(&mut ctx, &[0x1234_5678]);
    assert_eq!(
        sem_offsets,
        RsxSemaphoreOffsets {
            nv406e: 0,
            nv4097: 0x1234_5678,
        }
    );
    assert!(emitted.is_empty());
}

#[test]
fn nv4097_back_end_release_emits_label_write_with_byte_swap() {
    let mut cursor = RsxFifoCursor::new();
    let mut sem_offsets = RsxSemaphoreOffsets {
        nv406e: 0,
        nv4097: 0x20,
    };
    let mut emitted: Vec<Effect> = Vec::new();
    let mut ctx = ctx_for(&mut cursor, &mut sem_offsets, &mut emitted);
    // fifo_arg is the already-pre-swapped value the guest wrote.
    let fifo_arg = 0x1144_3322u32;
    nv4097_back_end_write_semaphore_release(&mut ctx, &[fifo_arg]);
    assert_eq!(
        emitted.as_slice(),
        &[Effect::RsxLabelWrite {
            offset: 0x20,
            value: 0x1122_3344,
        }]
    );
}

type Registrar = fn(&mut NvMethodTable) -> Result<(), DuplicateRegistration>;

/// Each registrar, the addresses it owns in registration order, and
/// addresses it must leave to the unknown-method fallback.
const REGISTRARS: &[(&str, Registrar, &[u16], &[u16])] = &[
    // One method a slot; the address past slot 7 takes the fallback.
    (
        "gcm driver queue",
        register_gcm_driver_queue_handlers,
        &[
            GCM_DRIVER_QUEUE,
            GCM_DRIVER_QUEUE + 4,
            GCM_DRIVER_QUEUE + 8,
            GCM_DRIVER_QUEUE + 12,
            GCM_DRIVER_QUEUE + 16,
            GCM_DRIVER_QUEUE + 20,
            GCM_DRIVER_QUEUE + 24,
            GCM_DRIVER_QUEUE + 28,
        ],
        &[GCM_DRIVER_QUEUE + 32],
    ),
    (
        "nv406e context dma semaphore",
        register_nv406e_context_dma_semaphore_handler,
        &[NV406E_SET_CONTEXT_DMA_SEMAPHORE],
        &[],
    ),
    (
        "nv406e label",
        register_nv406e_label_handlers,
        &[NV406E_SEMAPHORE_OFFSET, NV406E_SEMAPHORE_RELEASE],
        &[],
    ),
    (
        "nv406e reference",
        register_nv406e_reference_handler,
        &[NV406E_SET_REFERENCE],
        &[],
    ),
    // Head 0 takes the fallback.
    (
        "nv4097 flip",
        register_nv4097_flip_handler,
        &[GCM_FLIP_COMMAND, GCM_FLIP_HEAD + 4],
        &[GCM_FLIP_HEAD],
    ),
    (
        "nv4097 report",
        register_nv4097_report_handler,
        &[NV4097_GET_REPORT, NV4097_SET_CONTEXT_DMA_REPORT],
        &[],
    ),
    (
        "nv4097 back-end semaphore",
        register_nv4097_back_end_semaphore_handlers,
        &[
            NV4097_SET_SEMAPHORE_OFFSET,
            NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE,
        ],
        &[],
    ),
];

#[test]
fn a_registrar_inserts_each_address() {
    assert_eq!(REGISTRARS.len(), 7);
    for &(name, register, owned, left) in REGISTRARS {
        let mut t = NvMethodTable::new();
        register(&mut t).unwrap_or_else(|e| panic!("{name}: fresh table refused: {e}"));
        assert_eq!(t.len(), owned.len(), "{name}: table size");
        for &method in owned {
            assert!(t.lookup(method).is_some(), "{name}: {method:#06x} missing");
        }
        for &method in left {
            assert!(t.lookup(method).is_none(), "{name}: {method:#06x} taken");
        }
    }
}

/// A registrar is not all-or-nothing: the addresses before the
/// collision stay registered and the addresses after it stay absent.
#[test]
fn a_registrar_refuses_each_preregistered_address() {
    assert_eq!(REGISTRARS.len(), 7);
    for &(name, register, owned, _) in REGISTRARS {
        for (taken_at, &taken) in owned.iter().enumerate() {
            let mut t = NvMethodTable::new();
            t.register_unique(taken, noop_handler).unwrap();
            let err = register(&mut t).expect_err("a pre-existing registration must collide");
            assert_eq!(err.method, taken, "{name}: collision at {taken:#06x}");
            for (at, &method) in owned.iter().enumerate() {
                assert_eq!(
                    t.lookup(method).is_some(),
                    at <= taken_at,
                    "{name}: collision at {taken:#06x}, registration of {method:#06x}"
                );
            }
        }
    }
}

/// libgcm_sys.sprx's `cellGcmSetFlip` sends head 1's flip method with
/// `0x8000_0000 | buffer_id`; the low byte is the buffer.
#[test]
fn the_head_one_flip_method_requests_a_flip_of_its_buffer() {
    let t = NvMethodTable::with_default_handlers();
    let handler = t.lookup(GCM_FLIP_HEAD + 4).expect("registered");
    let (mut cursor, mut sem_offsets, mut emitted) = fresh_state();
    handler(
        &mut ctx_for(&mut cursor, &mut sem_offsets, &mut emitted),
        &[0x8000_0002],
    );
    assert!(
        matches!(emitted[..], [Effect::RsxFlipRequest { buffer_index: 2 }]),
        "{emitted:?}"
    );
}

/// The envytools / nouveau project documents the NV4-family DMA
/// pusher header encoding -- method count at bit 18, plus the jump,
/// call, return and non-increment flag bits -- and the NV406E and
/// NV4097 class method addresses. libgcm_sys.sprx corroborates two of
/// them: it emits `0x0004_0064` and `0x0004_006C` headers for the
/// NV406E semaphore offset / release pair. `GCM_FLIP_COMMAND` is
/// libgcm's own extension method, outside the NV class set; the
/// firmware's libgcm emits `0x0004_E920 + 4 * head` for a head's flip
/// instead. The semaphore DMA select method and its two handles, and
/// the driver-queue method, are the values the console probes under
/// `tests/micro/rsx` send, so the replay tests of their captures never
/// take them from the code they hold to the console. The report DMA
/// select method is nouveau's `NV40TCL_DMA_QUERY`, and the reference
/// console's `lv2_rsx_answers` capture holds the local report handle in
/// the driver-info block after the two semaphore handles.
#[test]
fn nv_constant_values_pin_the_pusher_encoding_and_class_method_addresses() {
    assert_eq!(NV406E_SET_REFERENCE, 0x0050);
    assert_eq!(NV406E_SET_CONTEXT_DMA_SEMAPHORE, 0x0060);
    assert_eq!(CONTEXT_DMA_SEMAPHORE_R, 0x6661_6661);
    assert_eq!(CONTEXT_DMA_SEMAPHORE_RW, 0x6660_6660);
    assert_eq!(CONTEXT_DMA_REPORT_LOCATION_LOCAL, 0x6662_6660);
    assert_eq!(GCM_DRIVER_QUEUE, 0xE940);
    assert_eq!(NV406E_SEMAPHORE_OFFSET, 0x0064);
    assert_eq!(NV406E_SEMAPHORE_ACQUIRE, 0x0068);
    assert_eq!(NV406E_SEMAPHORE_RELEASE, 0x006C);
    assert_eq!(NV4097_NO_OPERATION, 0x0100);
    assert_eq!(NV4097_SET_CONTEXT_DMA_REPORT, 0x01A8);
    assert_eq!(NV4097_GET_REPORT, 0x1800);
    assert_eq!(GCM_FLIP_COMMAND, 0xFEAC);
    assert_eq!(GCM_FLIP_HEAD, 0xE920);
    assert_eq!(NV_FLAG_NON_INCREMENT, 0x4000_0000);
    assert_eq!(NV_FLAG_JUMP, 0x2000_0000);
    assert_eq!(NV_FLAG_CALL, 0x0000_0002);
    assert_eq!(NV_FLAG_RETURN, 0x0002_0000);
    assert_eq!(NV_COUNT_SHIFT, 18);
}

#[test]
fn with_default_handlers_registers_exactly_the_expected_method_ids() {
    let expected = [
        NV406E_SEMAPHORE_OFFSET,
        NV406E_SEMAPHORE_RELEASE,
        NV406E_SET_REFERENCE,
        NV406E_SET_CONTEXT_DMA_SEMAPHORE,
        GCM_FLIP_COMMAND,
        GCM_FLIP_HEAD + 4,
        GCM_DRIVER_QUEUE,
        GCM_DRIVER_QUEUE + 4,
        GCM_DRIVER_QUEUE + 8,
        GCM_DRIVER_QUEUE + 12,
        GCM_DRIVER_QUEUE + 16,
        GCM_DRIVER_QUEUE + 20,
        GCM_DRIVER_QUEUE + 24,
        GCM_DRIVER_QUEUE + 28,
        NV4097_GET_REPORT,
        NV4097_SET_CONTEXT_DMA_REPORT,
        NV4097_SET_SEMAPHORE_OFFSET,
        NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE,
    ];
    let table = NvMethodTable::with_default_handlers();
    assert_eq!(
        table.len(),
        expected.len(),
        "roster size shifted: expected {} handlers, found {}",
        expected.len(),
        table.len(),
    );
    for method in expected {
        assert!(
            table.lookup(method).is_some(),
            "expected method 0x{method:04x} missing from with_default_handlers roster",
        );
    }
}
