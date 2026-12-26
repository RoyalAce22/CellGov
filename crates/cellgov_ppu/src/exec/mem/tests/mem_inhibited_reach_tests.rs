//! How much of its operand an `lmw` checks for caching-inhibited storage
//! and for unmapped bytes. The console cases put at most 16 bytes of an
//! operand ahead of a long view, so they do not show how far the check goes.
//!
//! Facts: `topic:hw.ppu_load_store.loads_before_fault`.

use super::caching_inhibited::BASE;
use super::*;

/// The first caching-inhibited byte, after a cacheable view at [`BASE`].
const SPLIT: u64 = BASE + 0x100;

/// What rN holds before the load.
fn marker(r: usize) -> u64 {
    0x5A5A_0000 + r as u64
}

/// [CBE-Handbook p:253 s:9.5.8] An lmw operand in caching-inhibited storage takes the alignment interrupt.
/// [CBE-Handbook p:290 s:9.10] A load's page-fault data storage interrupt precedes its alignment interrupt in caching-inhibited storage.
#[test]
fn an_lmw_that_runs_into_inhibited_storage_checks_its_own_operand_and_no_more() {
    // Each word of the cacheable view holds its own address.
    let low: Vec<u8> = (0..0x40u32)
        .flat_map(|w| (BASE as u32 + 4 * w).to_be_bytes())
        .collect();
    let high = [0xA5u8; 0x20];
    let alignment = ExecuteVerdict::Fault(PpuFault::alignment(SPLIT, false));
    let hole = ExecuteVerdict::MemFault(crate::exec::memory_helpers::unmapped(SPLIT + 0x18));
    // (rt, the EA, the length of the inhibited view, the verdict, the
    // words that the load keeps).
    for (rt, ea, len, want, kept) in [
        // Only the last word of the operand is inhibited, and the view
        // ends with the operand.
        (28, SPLIT - 12, 4, alignment, 3),
        // The view ends inside the last words of the operand.
        (24, SPLIT - 4, 0x18, hole, 1),
    ] {
        let views = [
            cellgov_mem::RegionView::plain(BASE, &low),
            cellgov_mem::RegionView {
                caching_inhibited: true,
                ..cellgov_mem::RegionView::plain(SPLIT, &high[..len])
            },
        ];
        let mut s = PpuState::new();
        s.set_gpr(3, ea);
        for r in usize::from(rt)..32 {
            s.set_gpr(r, marker(r));
        }
        let insn = PpuInstruction::Lmw { rt, ra: 3, imm: 0 };
        let v = execute(
            &insn,
            &mut s,
            uid(),
            &views,
            &mut Vec::new(),
            &mut StoreBuffer::new(),
        );
        assert_eq!(v, want, "{insn:?} at {ea:#x}");
        for (i, r) in (usize::from(rt)..32).enumerate() {
            let value = if i < kept {
                ea + 4 * i as u64
            } else {
                marker(r)
            };
            assert_eq!(s.gpr[r], value, "{insn:?} at {ea:#x}: r{r}");
        }
    }
}
