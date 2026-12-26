use super::super::storage::tests::{Machine, FIRST_CONTEXT};
use super::*;
use crate::answer::{HypercallDisposition, HypercallRefusal};
use cellgov_ps3_abi::lv1::call::{ALLOCATE_MEMORY, GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_ATTRIBUTE};

/// - [OFW-4.93 lv1 a:0x2229FC-0x222A50] checks the size first.
/// - [OFW-4.93 lv1 a:0x222A90-0x222A9C] looks for the region.
/// - [OFW-4.93 lv1 a:0x2CE798-0x2CE7A8] finds none for the end of a region.
/// - [OFW-4.93 lv1 a:0x222AC0-0x222AD4] needs 2 MB from r5.
#[test]
fn a_set_up_gets_the_r3_of_the_first_check_that_its_buffer_fails() {
    const MB_2: u64 = 0x20_0000;
    // The lookup gives the end of a 3 MB region the base of that region.
    const REGION: u64 = 0x30_0000;
    const SIZE: u64 = 0xFFFF_FFEF;
    const NO_REGION: u64 = 0xFFFF_FFFA;
    const TOO_SHORT: u64 = 0xFFFF_FFFB;
    let mut machine = Machine::with_memory();
    let context = [0x5A5A_5A5A, 0x200];
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    assert_eq!(machine.call(ALLOCATE_MEMORY, &[REGION, 20, 0, 0]), 0);
    let regions = machine.hv.groups().memory().regions().regions();
    let base = regions[0].lpar_address;
    let real_mode = real_mode_size("4.93").expect("the real mode size");
    let unheld = 0x7000_2000_0000;
    // Each row: r5, r6 and lv1's r3 or the refusal.
    let rows = [
        (unheld, MB_2 - 1, Ok(SIZE)),
        (0, MB_2 - 1, Ok(SIZE)),
        (unheld, MB_2, Err(REGION_NOT_HELD.what)),
        (0, MB_2, Err(GPU_RUNS_LIST.what)),
        (0, 1 << 32, Err(GPU_RUNS_LIST.what)),
        (real_mode - MB_2, MB_2, Err(GPU_RUNS_LIST.what)),
        (real_mode - MB_2 + 1, MB_2, Ok(TOO_SHORT)),
        (real_mode - 1, MB_2, Ok(TOO_SHORT)),
        (real_mode, MB_2, Ok(NO_REGION)),
        (base, MB_2, Err(GPU_RUNS_LIST.what)),
        (base + REGION - MB_2, REGION, Err(GPU_RUNS_LIST.what)),
        (base + REGION - MB_2 + 1, MB_2, Ok(TOO_SHORT)),
        (base + REGION - 1, MB_2, Ok(TOO_SHORT)),
        (base + REGION, MB_2, Ok(NO_REGION)),
        (base + REGION + 1, MB_2, Ok(NO_REGION)),
    ];
    for (address, size, expected) in rows {
        let inputs = [FIRST_CONTEXT, 0x600, address, size, 0x1000];
        let got = match machine.dispatch(GPU_CONTEXT_ATTRIBUTE, &inputs) {
            HypercallDisposition::Answered(answer) => {
                assert_eq!((answer.changes, answer.effects), (vec![], vec![]));
                Ok(answer.r3)
            }
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => {
                Err(what)
            }
            other => panic!("{address:#x} {size:#x}: {other:?}"),
        };
        assert_eq!(got, expected, "{address:#x} {size:#x}");
    }
}
