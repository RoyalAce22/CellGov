//! Case tables shared by the memory tests: the store, load and fault
//! tables, the register seeding and the one `SharedWriteIntent` match.

use crate::exec::test_support::{exec_with_mem, uid};
use crate::exec::{execute, ExecuteVerdict};
use crate::instruction::PpuInstruction;
use crate::state::PpuState;
use crate::store_buffer::StoreBuffer;
use cellgov_effects::Effect;

/// Length of the zeroed region a table row runs against, mapped at
/// guest address 0.
pub(super) const ROW_REGION_LEN: usize = 0x4000;

/// A state with each `(index, value)` pair of `gprs` and `fprs` set.
pub(super) fn seeded_state(gprs: &[(usize, u64)], fprs: &[(usize, u64)]) -> PpuState {
    let mut s = PpuState::new();
    for &(k, v) in gprs {
        s.set_gpr(k, v);
    }
    for &(k, v) in fprs {
        s.set_fpr(k, v);
    }
    s
}

/// The start address, length and bytes of a `SharedWriteIntent`.
///
/// # Panics
///
/// Panics with `row` in the message when `effect` is another variant.
pub(super) fn write_intent<'e>(effect: &'e Effect, row: &str) -> (u64, u64, &'e [u8]) {
    match effect {
        Effect::SharedWriteIntent { range, bytes, .. } => {
            (range.start().raw(), range.length(), bytes.bytes())
        }
        other => panic!("row {row}: expected SharedWriteIntent, got {other:?}"),
    }
}

/// One store that completes and stages exactly one write.
pub(super) struct StoreCase {
    /// Row key; the table is sorted by it.
    pub name: &'static str,
    pub insn: PpuInstruction,
    pub gprs: &'static [(usize, u64)],
    pub fprs: &'static [(usize, u64)],
    /// Guest address and big-endian bytes of the one staged write.
    pub expect: (u64, &'static [u8]),
    /// GPR index and value an update form leaves in RA; `None` means
    /// no GPR changes.
    pub ra_after: Option<(usize, u64)>,
    /// What the row pins beyond the plain store, or empty.
    pub note: &'static str,
}

/// Runs each row against a zeroed region and checks the verdict, the
/// one write and every GPR and FPR: only `ra_after` may change.
///
/// # Panics
///
/// Panics at the first failing row. The message names the row and its
/// inputs.
pub(super) fn run_store_cases(cases: &[StoreCase]) {
    assert!(!cases.is_empty(), "the store table has no rows");
    let mem = vec![0u8; ROW_REGION_LEN];
    for case in cases {
        let row = format!(
            "{} ({:?}, gprs {:x?}, fprs {:x?}; {})",
            case.name, case.insn, case.gprs, case.fprs, case.note
        );
        let mut s = seeded_state(case.gprs, case.fprs);
        let mut effects = Vec::new();
        let v = exec_with_mem(&case.insn, &mut s, 0, &mem, &mut effects);
        assert_eq!(v, ExecuteVerdict::Continue, "row {row}: verdict");
        assert_eq!(effects.len(), 1, "row {row}: effects {effects:?}");
        let (start, len, bytes) = write_intent(&effects[0], &row);
        let (want_start, want_bytes) = case.expect;
        assert_eq!(start, want_start, "row {row}: write address");
        assert_eq!(len, want_bytes.len() as u64, "row {row}: write length");
        assert_eq!(bytes, want_bytes, "row {row}: write bytes");
        // [PPC-Book1 p:40 s:3.3.3] A store writes storage, and an update form also writes EA to RA.
        // [PPC-Book1 p:108 s:4.6.3] A float store writes storage and, for an update form, RA only.
        let mut want = seeded_state(case.gprs, case.fprs);
        if let Some((ra, ea)) = case.ra_after {
            want.set_gpr(ra, ea);
        }
        assert_eq!(
            s.gpr.as_array(),
            want.gpr.as_array(),
            "row {row}: GPRs after the store"
        );
        assert_eq!(
            s.fpr.as_array(),
            want.fpr.as_array(),
            "row {row}: FPRs after the store"
        );
    }
}

/// One register a load writes, with the value it holds afterwards.
#[derive(Debug)]
pub(super) enum LoadExpect {
    Gpr(usize, u64),
    Fpr(usize, u64),
}

/// One load that completes and stages no write.
pub(super) struct LoadCase {
    /// Row key; the table is sorted by it.
    pub name: &'static str,
    pub insn: PpuInstruction,
    /// Guest address and bytes patched into the zeroed region.
    pub mem: (usize, &'static [u8]),
    pub gprs: &'static [(usize, u64)],
    pub fprs: &'static [(usize, u64)],
    /// Every target register the load writes, apart from RA.
    pub expect: &'static [LoadExpect],
    /// GPR index and value an update form leaves in RA; `None` means
    /// the load writes no RA.
    pub ra_after: Option<(usize, u64)>,
    /// What the row pins beyond the plain load, or empty.
    pub note: &'static str,
}

/// Runs each row against a zeroed region holding the row's bytes and
/// checks the verdict, that every effect is a read intent, and every
/// GPR and FPR: only `expect` and `ra_after` may change.
///
/// # Panics
///
/// Panics at the first failing row. The message names the row and its
/// inputs.
pub(super) fn run_load_cases(cases: &[LoadCase]) {
    assert!(!cases.is_empty(), "the load table has no rows");
    for case in cases {
        let row = format!(
            "{} ({:?}, mem {:x?}, gprs {:x?}, fprs {:x?}; {})",
            case.name, case.insn, case.mem, case.gprs, case.fprs, case.note
        );
        let mut mem = vec![0u8; ROW_REGION_LEN];
        let (at, bytes) = case.mem;
        mem[at..at + bytes.len()].copy_from_slice(bytes);
        let mut s = seeded_state(case.gprs, case.fprs);
        let mut effects = Vec::new();
        let v = exec_with_mem(&case.insn, &mut s, 0, &mem, &mut effects);
        assert_eq!(v, ExecuteVerdict::Continue, "row {row}: verdict");
        assert!(
            effects
                .iter()
                .all(|e| matches!(e, Effect::SharedReadIntent { .. })),
            "row {row}: a load stages no write: {effects:?}"
        );
        // [PPC-Book1 p:34 s:3.3.2] A load writes RT, and an update form also writes EA to RA.
        // [PPC-Book1 p:104 s:4.6.2] A float load writes FRT and, for an update form, RA only.
        let mut want = seeded_state(case.gprs, case.fprs);
        for e in case.expect {
            match *e {
                LoadExpect::Gpr(r, v) => want.set_gpr(r, v),
                LoadExpect::Fpr(r, v) => want.set_fpr(r, v),
            }
        }
        if let Some((ra, ea)) = case.ra_after {
            want.set_gpr(ra, ea);
        }
        assert_eq!(
            s.gpr.as_array(),
            want.gpr.as_array(),
            "row {row}: GPRs after the load (expect {:x?}, ra_after {:x?})",
            case.expect,
            case.ra_after
        );
        assert_eq!(
            s.fpr.as_array(),
            want.fpr.as_array(),
            "row {row}: FPRs after the load (expect {:x?})",
            case.expect
        );
    }
}

/// One load or store with an update or invalid form that does not
/// complete.
pub(super) struct FaultCase {
    /// Row key; the table is sorted by it.
    pub name: &'static str,
    pub insn: PpuInstruction,
    /// Length and fill byte of the region mapped at 0; a length of 0
    /// maps no region.
    pub mem: (usize, u8),
    pub gprs: &'static [(usize, u64)],
    pub fprs: &'static [(usize, u64)],
    /// Whether the store buffer starts full, away from every row's EA.
    pub buffer_full: bool,
    pub expect: ExecuteVerdict,
    /// What the row pins, or empty.
    pub note: &'static str,
}

/// Runs each row and checks the exact verdict, that no effect is
/// emitted, that the store buffer is as it started, and that every
/// GPR and FPR keeps its seeded value.
///
/// # Panics
///
/// Panics at the first failing row. The message names the row and its
/// inputs.
pub(super) fn run_fault_cases(cases: &[FaultCase]) {
    assert!(!cases.is_empty(), "the fault table has no rows");
    for case in cases {
        let row = format!(
            "{} ({:?}, mem {:x?}, gprs {:x?}, fprs {:x?}, buffer_full {}; {})",
            case.name, case.insn, case.mem, case.gprs, case.fprs, case.buffer_full, case.note
        );
        let mem = vec![case.mem.1; case.mem.0];
        let views: Vec<cellgov_mem::RegionView<'_>> = if mem.is_empty() {
            Vec::new()
        } else {
            vec![cellgov_mem::RegionView::plain(0, &mem)]
        };
        let mut store_buf = StoreBuffer::new();
        if case.buffer_full {
            for i in 0..=64u64 {
                if store_buf.is_full() {
                    break;
                }
                store_buf
                    .insert(0x3000 + i * 4, 4, i as u128)
                    .expect("staged");
            }
            assert!(store_buf.is_full(), "row {row}: buffer did not fill");
        }
        let staged = store_buf.snapshot();
        let mut s = seeded_state(case.gprs, case.fprs);
        let mut effects = Vec::new();
        let v = execute(
            &case.insn,
            &mut s,
            uid(),
            &views,
            &mut effects,
            &mut store_buf,
        );
        assert_eq!(v, case.expect, "row {row}: verdict");
        assert!(effects.is_empty(), "row {row}: effects {effects:?}");
        assert_eq!(
            store_buf.snapshot(),
            staged,
            "row {row}: store-buffer entries"
        );
        let want = seeded_state(case.gprs, case.fprs);
        assert_eq!(
            s.gpr.as_array(),
            want.gpr.as_array(),
            "row {row}: GPRs after the fault"
        );
        assert_eq!(
            s.fpr.as_array(),
            want.fpr.as_array(),
            "row {row}: FPRs after the fault"
        );
    }
}
