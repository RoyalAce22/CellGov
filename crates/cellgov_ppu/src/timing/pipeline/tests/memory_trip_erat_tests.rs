//! A load from memory takes a shorter trip when the data ERAT holds its
//! 4 KB block: [`k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES`] against
//! [`k::PPU_MEMORY_LOAD_ERAT_MISS_CYCLES`].

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// Line 0 of a 4 KB block that a fresh model's ERAT and caches do not
/// hold.
const BLOCK: u64 = 0x100_0000;

/// `ld r20, 2176(r11)`: line 17 of [`BLOCK`], which no row's access
/// before it reaches.
const LD: I = I::Ld {
    rt: 20,
    ra: 11,
    imm: 17 * k::PPU_CACHE_LINE_BYTES as i16,
};
/// `add r21, r20, r20`, which waits for the load's data.
const ADD: I = I::Add {
    rt: 21,
    ra: 20,
    rb: 20,
    oe: false,
    rc: false,
};

/// The cycles from the load's issue to the issue of the `add` that uses
/// its data, after the accesses `before`.
fn trip(before: &[I]) -> u64 {
    let mut timing = PpeTiming::new();
    let mut state = PpuState::new();
    state.set_gpr(11, BLOCK);
    let program: Vec<I> = before.iter().copied().chain([LD, ADD]).collect();
    let mut cycles = Vec::new();
    for (i, insn) in program.iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.push(issued[0]);
    }
    let n = cycles.len();
    cycles[n - 1] - cycles[n - 2]
}

#[test]
fn a_load_from_memory_takes_the_shorter_trip_once_an_access_put_its_block_in_the_erat() {
    // Each row: its name, the accesses before the load, and the load's
    // trip. Rows are sorted by name.
    let rows: [(&str, Vec<I>, u64); 3] = [
        (
            "a dcbt of another line of its block",
            vec![I::Dcbt {
                ra: 0,
                rb: 11,
                th: 0,
            }],
            k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES,
        ),
        (
            "a dcbz of another line of its block",
            vec![I::Dcbz { ra: 0, rb: 11 }],
            k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES,
        ),
        (
            "no access before it",
            vec![],
            k::PPU_MEMORY_LOAD_ERAT_MISS_CYCLES,
        ),
    ];
    for (name, before, want) in rows {
        assert_eq!(trip(&before), want, "{name}");
    }
}
