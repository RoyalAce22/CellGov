use super::super::storage::tests::{Machine, FIRST_CONTEXT};
use super::*;
use cellgov_ps3_abi::lv1::call::{GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_FREE};

/// One step: a new context, or the free of one, with a system mode.
#[derive(Debug, Clone, Copy)]
enum Step {
    New(u64),
    Free(u64),
}

/// - [OFW-4.93 lv1 a:0x214F40-0x214F60] tests bits 0x80, 0x200 and 0x100.
/// - [OFW-4.93 lv1 a:0x2159C8-0x2159F4] tests bits 0x100, 0x200 and 0x80.
/// - [OFW-4.93 lv1 a:0x21D224-0x21D2B4] keeps the count and writes the bit.
/// - [OFW-4.93 lv1 a:0x215128-0x215144] sets the bit at 0x405018.
/// - [OFW-4.93 lv1 a:0x215AB4-0x215AD4] clears the bit at 0x405018.
#[test]
fn the_registers_follow_the_system_modes_of_the_contexts() {
    use Step::{Free, New};
    const SET: Option<bool> = Some(true);
    const CLEAR: Option<bool> = Some(false);
    const BELOW: u32 = u32::MAX;
    // A step, and the count and the two bits after it.
    type After = (Step, u32, bool, Option<bool>);
    #[rustfmt::skip]
    let rows: [&[After]; 7] = [
        &[(New(0x820), 0, false, None), (Free(0x820), 0, false, None)],
        &[(New(0x200), 1, true, None), (New(0x200), 2, true, None),
          (Free(0x200), 1, true, None), (Free(0x200), 0, false, None)],
        // A raise to a count of 0 writes no register.
        &[(New(0x80), BELOW, false, None), (Free(0x80), 0, false, None)],
        &[(New(0x80), BELOW, false, None), (New(0x200), 0, false, None),
          (Free(0x80), 1, true, None), (Free(0x200), 0, false, None)],
        // From a count below 0, the order of the two steps decides the bit.
        // The raise to 0 then keeps a bit that is set.
        &[(New(0x80), BELOW, false, None), (New(0x280), BELOW, true, None),
          (New(0x200), 0, true, None)],
        &[(New(0x280), 0, false, None), (New(0x80), BELOW, false, None),
          (Free(0x280), BELOW, true, None)],
        // The first free clears a bit that the second context also set.
        &[(New(0x100), 0, false, SET), (New(0x100), 0, false, SET),
          (Free(0x100), 0, false, CLEAR), (Free(0x100), 0, false, CLEAR)],
    ];
    for row in rows {
        let mut registers = GpuModeRegisters::default();
        for &(step, count, bit_407570, bit_405018) in row {
            registers = match step {
                New(mode) => registers.with_context(mode),
                Free(mode) => registers.without_context(mode),
            };
            let expected = GpuModeRegisters {
                count,
                bit_407570,
                bit_405018,
            };
            assert_eq!(registers, expected, "{step:x?} of {row:x?}");
        }
    }
}

/// - [OFW-4.93 lv1 a:0x21EC34-0x21EC54] clears the bit at the open.
/// - [OFW-4.93 lv1 a:0x2150C0-0x2150C8] raises the count for bit 0x200.
/// - [OFW-4.93 lv1 a:0x215B40-0x215B48] lowers it in the destructor.
#[test]
fn the_calls_change_the_registers_of_the_state() {
    let mut machine = Machine::with_memory();
    let registers = |machine: &Machine| machine.hv.groups().gpu().mode_registers();
    let at_open = GpuModeRegisters {
        count: 0,
        bit_407570: false,
        bit_405018: None,
    };
    assert_eq!(registers(&machine), at_open);
    let expected = |count, bit| GpuModeRegisters {
        count,
        bit_407570: bit,
        bit_405018: Some(bit),
    };
    let context = [0x5A5A_5A5A, 0x300];
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    assert_eq!(registers(&machine), expected(1, true));
    assert_eq!(machine.call(GPU_CONTEXT_FREE, &[FIRST_CONTEXT]), 0);
    assert_eq!(registers(&machine), expected(0, false));
}
