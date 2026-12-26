//! A mask call of a supervisor program for a status bit that the physical
//! SPU already set.

use cellgov_ps3_abi::lv1::call::SET_SPE_INTERRUPT_MASK;

use super::*;

#[test]
fn a_mask_of_the_idle_mailbox_bit_copies_the_status_and_a_second_one_is_refused() {
    const SHADOW: u32 = 30;
    let mut program = Program::new();
    program.push([li(SHADOW, SHADOW_PAGE << 12), oris(SHADOW, SHADOW, ESID_EA)]);
    // The class 2 status of a new Raw SPU on the console, whose mailbox is
    // empty. The kernel's own mask 7 does not hold that bit.
    let path = cellgov_micro_suite::required_capture!("spu_raw_lifecycle", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let idle = u64::from(u32::from_be_bytes(payload.as_chunks::<4>().0[77]));
    let masks = [(7, 0), (idle as u32, idle)];
    let set = |program: &mut Program, mask| {
        program.push([mr(3, 26), li(4, 2), li(5, mask)]);
        program.push(hypercall(SET_SPE_INTERRUPT_MASK));
    };
    for (mask, _) in masks {
        set(&mut program, mask);
        program.push([mr(8, 3)]);
        program.push(send_r8());
        program.send_load(None, ld(8, SHADOW, 0x150));
    }
    let at = program.next();
    set(&mut program, idle as u32);

    let run = program.run();
    let KernelRunStop::Refused(HypercallRefusal::UnmodelledInput { number, pc, .. }) = run.stop
    else {
        panic!("{:x?}", run.stop);
    };
    assert_eq!((number, pc), (SET_SPE_INTERRUPT_MASK, at + 4 * 4));
    let words: Vec<u64> = run
        .console
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word))
        .collect();
    let expected: Vec<u64> = masks.iter().flat_map(|&(_, copy)| [0, copy]).collect();
    assert_eq!(words, expected, "{words:x?}");
}
