//! A `sync` after a load or a touch of a line the L2 does not hold.
//!
//! The `ppu_issue_load_miss_machines` capture shows that such loads and
//! touches take the L2's read-and-claim machines that store misses take:
//! - the seventh of a run of such loads waits for a machine;
//! - a load miss after six store misses waits for a machine;
//! - the fetch of a store miss and the fetch of a load or touch miss wait
//!   for each other.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The first line each access reaches. A fresh model's L2 does not hold
/// it or the lines after it.
const LINE: u64 = 0x100_0000;

/// The first of the registers that hold the offset of line `i` from
/// [`LINE`].
const OFFSETS: u8 = 12;

const SYNC: I = I::Sync { l: 0 };
const ADDI: I = I::Addi {
    rt: 3,
    ra: 4,
    imm: 1,
};

/// A `dcbf` of line `i`.
const fn dcbf(i: u8) -> I {
    I::Dcbf {
        ra: 11,
        rb: OFFSETS + i,
        l: 0,
    }
}

/// A `dcbt` of line `i`.
const fn dcbt(i: u8) -> I {
    I::Dcbt {
        ra: 11,
        rb: OFFSETS + i,
        th: 0,
    }
}

/// An `lwz` of line `i` into a register of its own, so no load waits for
/// another.
const fn lwz(i: u8) -> I {
    I::Lwz {
        rt: 20 + i,
        ra: 11,
        imm: i as i16 * k::PPU_CACHE_LINE_BYTES as i16,
    }
}

/// An `stw` to line `i`.
const fn stw(i: u8) -> I {
    I::Stw {
        rs: 10,
        ra: 11,
        imm: i as i16 * k::PPU_CACHE_LINE_BYTES as i16,
    }
}

/// Retires `insns` once as straight-line code into `timing`, and returns
/// the issue cycle of each op. The data ERAT holds [`LINE`]'s 4 KB block
/// first, so no touch waits for a translation.
fn retire(timing: &mut PpeTiming, insns: &[I]) -> Vec<u64> {
    timing.caches_mut().touch_translation(LINE, Some(LINE));
    let mut state = PpuState::new();
    state.set_gpr(11, LINE);
    for i in 0..8u8 {
        state.set_gpr(
            usize::from(OFFSETS + i),
            u64::from(i) * k::PPU_CACHE_LINE_BYTES,
        );
    }
    let mut cycles = Vec::new();
    for (i, insn) in insns.iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.extend_from_slice(&issued[..n]);
    }
    cycles
}

#[test]
fn a_touch_that_takes_its_request_at_once_lets_the_next_instruction_issue_beside_it() {
    let cycles = retire(&mut PpeTiming::new(), &[dcbt(0), ADDI]);
    assert_eq!(cycles, [cycles[0]; 2]);
}

#[test]
fn a_sync_waits_for_the_machine_of_a_load_or_touch_that_misses_the_l2() {
    // Each row: the instructions before the last `sync` and its `addi`,
    // the index of the instruction the `sync` waits for, and the cycles
    // from that instruction's issue before the `sync` can start its hold.
    let load = k::PPU_LOAD_MISS_RC_CYCLES;
    let flush = k::PPU_DCBF_MISS_SYNC_CYCLES;
    let store = k::PPU_STORE_MISS_FETCH_CYCLES;
    let rows: [(Vec<I>, usize, u64); 8] = [
        // A touch miss alone.
        (vec![dcbt(0)], 0, load),
        // The touch waits for the first `dcbf`'s machine, and the `sync`
        // waits for the touch's own task.
        ((1..7).map(dcbf).chain([dcbt(0)]).collect(), 0, flush + load),
        // The load waits for the first `dcbf`'s machine, and the `sync`
        // waits for the load's data, whose block the data ERAT holds.
        (
            (1..7).map(dcbf).chain([lwz(0)]).collect(),
            0,
            flush + k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES,
        ),
        // The store's fetch waits for the load's fetch.
        (vec![lwz(1), stw(0)], 0, load + store),
        // The store's fetch waits for the touch's fetch. No load holds the
        // `sync`, so it issues while the store is in the store queue.
        (
            vec![dcbt(1), stw(0)],
            0,
            load + store + k::PPU_SYNC_STORE_CYCLES,
        ),
        // The store's fetch waits for the last load's fetch, and then finds
        // a machine free.
        ((1..7).map(lwz).chain([stw(0)]).collect(), 5, load + store),
        // The load's fetch waits for the store's fetch, and the `sync`
        // waits for the load's data, whose block the data ERAT holds.
        (
            vec![stw(0), lwz(1)],
            0,
            store + k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES,
        ),
        // Six store misses keep every machine busy. Each request leaves
        // the L2 store queue one miss interval after the one before it. The
        // load's fetch waits for the last store's fetch, and then for the
        // wait of a load that finds every machine busy behind a store.
        (
            (0..6).map(stw).chain([lwz(6)]).collect(),
            0,
            5 * k::PPU_L2_MISS_REQUEST_CYCLES
                + store
                + k::PPU_LOAD_MISS_RC_FULL_STORE_CYCLES
                + k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES,
        ),
    ];
    for (body, waited, wait) in rows {
        let insns: Vec<I> = body.into_iter().chain([SYNC, ADDI]).collect();
        let n = insns.len();
        let cycles = retire(&mut PpeTiming::new(), &insns);
        assert_eq!(cycles.len(), n);
        let start = cycles[n - 2].max(cycles[waited] + wait);
        assert_eq!(
            cycles[n - 1],
            start + k::PPU_SYNC_CYCLES,
            "the sync after {n} instructions",
        );
    }
}
