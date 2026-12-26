//! A load that reads reserved-zero bytes and then faults logs each read
//! once, wherever its batch starts. When the batch ends ahead of the
//! load, the next batch runs the load again, and only that run logs.

use crate::PpuExecutionUnit;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
use cellgov_mem::{
    ByteRange, GuestAddr, GuestMemory, PageSize, ProvisionalRead, Region, RegionAccess,
};
use cellgov_time::Budget;

/// The base of the reserved-zero region; unmapped memory follows it.
const RESERVED: u64 = 0x1_0000;
const RESERVED_LEN: u64 = 0x1000;
/// The last word of the reserved-zero region, which r5 and r30 hold.
const LAST_WORD: u64 = RESERVED + RESERVED_LEN - 4;

const NOP: u32 = 0x6000_0000;
/// `lwz r3,-4(r5)`: it reads the word ahead of [`LAST_WORD`].
const LWZ_R3_R5_BEFORE: u32 = (32 << 26) | (3 << 21) | (5 << 16) | 0xFFFC;
/// `lmw r29,0(r30)`: invalid, and it loads r29 ahead of the collision.
const LMW_R29_R30: u32 = (46 << 26) | (29 << 21) | (30 << 16);
/// `lmw r30,0(r5)`: valid, and its second word is unmapped.
const LMW_R30_R5: u32 = (46 << 26) | (30 << 21) | (5 << 16);
/// `lswi r29,r30,8`: invalid, and it loads r29 ahead of the collision.
const LSWI_R29_R30_8: u32 = (31 << 26) | (29 << 21) | (30 << 16) | (8 << 11) | (597 << 1);
/// `lswi r6,r5,8`: valid, and its fifth byte is unmapped.
const LSWI_R6_R5_8: u32 = (31 << 26) | (6 << 21) | (5 << 16) | (8 << 11) | (597 << 1);

/// Runs `code` from 0 in batches of `budget` until it faults, and returns
/// the memory with its log.
fn run_to_fault(code: &[u32], budget: u64) -> GuestMemory {
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_be_bytes()).collect();
    let mut mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x1000, "flat", PageSize::Page4K),
        Region::with_access(
            RESERVED,
            RESERVED_LEN as usize,
            "reserved",
            PageSize::Page4K,
            RegionAccess::ReservedZeroReadable,
        ),
    ])
    .expect("two disjoint regions");
    mem.apply_commit(
        ByteRange::new(GuestAddr::new(0), bytes.len() as u64).expect("a range"),
        &bytes,
    )
    .expect("the memory holds the code");
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().set_gpr(5, LAST_WORD);
    unit.state_mut().set_gpr(30, LAST_WORD);
    for _ in 0..4 {
        let r = unit.run_until_yield(
            Budget::new(budget),
            &ExecutionContext::new(&mem),
            &mut Vec::new(),
        );
        if r.yield_reason == YieldReason::Fault {
            return mem;
        }
    }
    panic!("no fault in 4 batches");
}

#[test]
fn a_load_that_faults_past_a_reserved_read_logs_the_read_once_at_every_batch_position() {
    // An `lmw` reads the last word whole, and an `lswi` reads it a byte at
    // a time.
    let word: &[(u64, u32)] = &[(LAST_WORD, 4)];
    let bytes: &[(u64, u32)] = &[
        (LAST_WORD, 1),
        (LAST_WORD + 1, 1),
        (LAST_WORD + 2, 1),
        (LAST_WORD + 3, 1),
    ];
    for (load, reads) in [
        (LMW_R29_R30, word),
        (LMW_R30_R5, word),
        (LSWI_R29_R30_8, bytes),
        (LSWI_R6_R5_8, bytes),
    ] {
        // At a budget of 8, the load of the second and third cases faults
        // behind a retired instruction. The `lwz` of the third case logs a
        // read that the fault must keep.
        let ahead: &[(u64, u32)] = &[(LAST_WORD - 4, 4)];
        for (code, budget, earlier) in [
            (&[load][..], 8, &[][..]),
            (&[NOP, load], 8, &[]),
            (&[LWZ_R3_R5_BEFORE, load], 8, ahead),
            (&[NOP, load], 1, &[]),
        ] {
            let label = format!("{code:08x?}, budget {budget}");
            let mem = run_to_fault(code, budget);
            let expected: Vec<ProvisionalRead> = earlier
                .iter()
                .chain(reads)
                .map(|&(addr, len)| ProvisionalRead { addr, len, hits: 1 })
                .collect();
            assert_eq!(
                mem.provisional_read_count(),
                expected.len() as u64,
                "{label}"
            );
            assert_eq!(mem.drain_provisional_reads(), expected, "{label}");
        }
    }
}
