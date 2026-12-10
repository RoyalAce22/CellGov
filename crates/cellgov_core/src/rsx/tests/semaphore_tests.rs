use super::RsxSemaphoreOffsets;
use cellgov_mem::lanes::{source, value_term};

#[test]
fn a_zero_3d_class_register_keeps_the_single_register_term() {
    let offsets = RsxSemaphoreOffsets {
        nv406e: 0x30,
        nv4097: 0,
    };
    assert_eq!(
        offsets.sync_term(),
        value_term(source::RSX_SEM_OFFSET, 0, &0x30u64)
    );
}

#[test]
fn exchanging_the_two_registers_moves_the_term() {
    let channel = RsxSemaphoreOffsets {
        nv406e: 0x30,
        nv4097: 0x20,
    };
    let three_d = RsxSemaphoreOffsets {
        nv406e: 0x20,
        nv4097: 0x30,
    };
    assert_ne!(channel.sync_term(), three_d.sync_term());
}
