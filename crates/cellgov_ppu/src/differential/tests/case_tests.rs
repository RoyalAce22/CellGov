use super::*;

#[test]
fn a_seeded_fpscr_drops_the_bits_the_ppe_does_not_implement() {
    // The `ppu_fpscr_ni_write` capture reads both bits clear after `mtfsf`, `mtfsfi`, and `mtfsb1`.
    let mut snapshot = PpuStateSnapshot::zero();
    snapshot.fpscr = 0x0000_0807;
    let mut state = PpuState::new();
    snapshot.apply(&mut state);
    assert_eq!(state.fpscr(), 0x0000_0003);
}

/// [PPC-Book1 p:87 s:4.2.2] VX is the OR of the invalid-operation bits and FEX the OR of each exception bit with its enable.
#[test]
fn a_seeded_fpscr_takes_the_summaries_an_fpscr_write_gives() {
    // The `ppu_mcrfs_ox` capture gives the first row's expected value.
    let mut state = PpuState::new();
    for (seed, want) in [
        (0x9F00_0000, 0xBF00_0000),
        (0x6000_0000, 0x0000_0000),
        (0x0400_0010, 0x4400_0010),
    ] {
        let mut snapshot = PpuStateSnapshot::zero();
        snapshot.fpscr = seed;
        snapshot.apply(&mut state);
        assert_eq!(state.fpscr(), want, "seed {seed:#010x}");
    }
}
