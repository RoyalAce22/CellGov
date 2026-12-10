//! The RSX advance pass refuses a semaphore release outside the
//! semaphore block of the label area, or at an unaligned offset, and
//! logs each refusal under its own site.

use super::*;

const OUT_OF_BLOCK: &str = "dispatch.rsx_label_offset_refused";
const UNALIGNED: &str = "dispatch.rsx_semaphore_offset_unaligned";

/// Run one offset-then-release FIFO under a label base. Returns the
/// label word, the landed-write count, and the out-of-block and
/// unaligned refusal-site counts.
fn release_at(sem_offset: u32) -> ([u8; 4], u64, (u64, u64)) {
    use cellgov_mem::{ByteRange, GuestAddr};
    const FIFO_BASE: u32 = 0x200;
    const LABEL_BASE: u32 = 0x4000;
    // No console probe sends a semaphore release or a report outside its
    // block. An RSX graphics exception can stop the GPU channel of the
    // shared console. The refusal therefore rests on the label-area layout.
    let mut rt = build_with_rsx_and_label_region(LABEL_BASE);
    rt.set_rsx_mirror_writes(true);
    rt.registry_mut()
        .register_with(|id| RsxOffsetReleaseDriverUnit {
            id,
            steps: Cell::new(0),
            fifo_base: FIFO_BASE,
            put_target: FIFO_BASE + 16,
            sem_offset,
            release_value: 0xCAFE_BABE,
        });
    for _ in 0..2 {
        let mut s = rt.step().unwrap();
        rt.commit_step(&mut s).unwrap();
    }
    assert_eq!(
        rt.rsx_cursor().get(),
        FIFO_BASE + 16,
        "offset {sem_offset:#x}"
    );
    let label = rt
        .memory()
        .read(ByteRange::new(GuestAddr::new(u64::from(LABEL_BASE + sem_offset)), 4).unwrap())
        .unwrap();
    (
        [label[0], label[1], label[2], label[3]],
        rt.rsx_label_writes_committed(),
        (
            rt.lv2_host().invariant_break_site_count(OUT_OF_BLOCK),
            rt.lv2_host().invariant_break_site_count(UNALIGNED),
        ),
    )
}

#[test]
fn a_semaphore_release_past_the_block_or_unaligned_is_refused_and_logged() {
    use cellgov_ps3_abi::lv2::rsx::reports::SEMAPHORE_BLOCK_SIZE;
    let last = SEMAPHORE_BLOCK_SIZE as u32 - 4;
    assert_eq!(release_at(last), (0xCAFE_BABEu32.to_be_bytes(), 1, (0, 0)));
    assert_eq!(release_at(last + 4), ([0; 4], 0, (1, 0)));
    assert_eq!(release_at(0x22), ([0; 4], 0, (0, 1)));
}
