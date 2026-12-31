use super::tests::Machine;
use super::*;
use cellgov_ps3_abi::lv1::call::{GPU_CONTEXT_ALLOCATE, GPU_DEVICE_MAP};

/// The real address of the region of device 8.
///
/// Facts: `lv1.gpu.device_table.device_8`,
/// `lv1.gpu.device_table.rows_9_and_12`, `topic:lv1.gpu.real_addresses`.
const DEVICE_8: u64 = 0x280_8FF1_0000;

#[test]
fn the_page_of_device_8_is_zero_until_a_store_and_a_load_gives_the_stored_word() {
    let mut machine = Machine::with_memory();
    assert_eq!(machine.call(GPU_DEVICE_MAP, &[8]), 0);
    let context = [0x5A5A_5A5A, 0x820];
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    assert_eq!(machine.words(DEVICE_8, 0x400), [0; 0x400]);

    // Entry 4, which the shell stores and loads.
    // Facts: `lv1.gpu.device_8_page.shell_entry_4_load`,
    // `lv1.gpu.device_8_page.shell_entry_4_store`.
    let entry = ByteRange::new(GuestAddr::new(DEVICE_8 + 0x40), 4).expect("range");
    let stored = 2_u32.to_be_bytes();
    machine.mem.apply_commit(entry, &stored).expect("the store");
    assert_eq!(machine.words(DEVICE_8 + 0x3C, 3), [0, 2, 0]);
}
