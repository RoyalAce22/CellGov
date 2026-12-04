//! Case tables shared by the memory tests: the store table, the
//! register seeding and the one `SharedWriteIntent` match.

use crate::exec::test_support::exec_with_mem;
use crate::exec::ExecuteVerdict;
use crate::instruction::PpuInstruction;
use crate::state::PpuState;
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
/// Panics at the first failing row; the message names the row and its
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
