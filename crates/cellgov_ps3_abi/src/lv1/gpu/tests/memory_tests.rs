use super::*;

/// [OFW-4.93 lv1 a:0x211C1C-0x211C2C] `lis 0x10` and `li 1024`;
/// [OFW-4.93 lv1 a:0x211C30-0x211C48] `lis 0x30` and `li 4096`;
/// [OFW-4.93 lv1 a:0x2125B8-0x2125BC] `li 15`;
/// [OFW-4.93 lv1 a:0x212598] `li 8`.
#[test]
fn the_largest_accepted_amounts_take_every_unit_of_each_resource() {
    // The largest r4 to r7 that a console accepts
    // [PS3DEVWIKI-HV-SYSCALL-REF s:lv1_gpu_memory_allocate].
    let largest = [0x0FE0_0000, 512 * 1024, 3075 * 1024, 15, 8];
    for (resource, amount) in GPU_MEMORY_RESOURCES.iter().zip(largest) {
        assert_eq!(resource.units_for(amount), resource.units, "{amount:#x}");
    }
    assert_eq!(
        GPU_MEMORY_RESOURCES.map(|resource| resource.units),
        [254, 512, 768, 15, 8]
    );
}

/// [OFW-4.93 lv1 a:0x212290-0x212298] `divdu`, then `clrldi 32`.
#[test]
fn an_amount_rounds_down_and_keeps_the_low_word_of_the_quotient() {
    let [memory, r4, ..] = GPU_MEMORY_RESOURCES;
    let cases = [
        (r4, 0x3FF, 0),
        (r4, 0x400, 1),
        (r4, 0x7FF, 1),
        (memory, 1 << 52, 0),
        (memory, (1 << 52) + 0x10_0000, 1),
    ];
    for (resource, amount, units) in cases {
        assert_eq!(resource.units_for(amount), units, "{amount:#x}");
    }
}

/// [OFW-4.93 lv1 a:0x21238C-0x212394] `xoris 0x5a5a; xori 0x5a5a`.
#[test]
fn a_handle_is_the_slot_xor_the_handle_word() {
    let cases = [(0, 0x5A5A_5A5A), (1, 0x5A5A_5A5B), (15, 0x5A5A_5A55)];
    for (slot, handle) in cases {
        assert_eq!(gpu_memory_handle(slot), handle, "{slot}");
    }
}

/// [OFW-4.93 lv1 a:0x35BBA0-0x35BBDF] gives rows 11 and 10 of the area
/// table; [OFW-4.93 lv1 a:0x21CC00] `lis 0x2`.
#[test]
fn the_open_regions_have_the_mapped_sizes() {
    assert_eq!(
        GPU_OPEN_REGION_SIZES,
        [0x0FE0_0000, 0xC000, 0x4_0000, 0x2_0000]
    );
}
