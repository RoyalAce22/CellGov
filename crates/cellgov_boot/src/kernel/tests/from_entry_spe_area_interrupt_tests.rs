//! A mask call of a supervisor program for a status bit that the physical
//! SPU already set, and a status clear that leaves such a bit.

use cellgov_ps3_abi::lv1::call::SET_SPE_INTERRUPT_MASK;

use super::run::SPU_STOP;
use super::*;

#[test]
fn a_mask_of_the_idle_mailbox_bit_copies_the_status_and_a_second_one_copies_nothing() {
    const SHADOW: u32 = 30;
    let mut program = Program::new();
    program.push([li(SHADOW, SHADOW_PAGE << 12), oris(SHADOW, SHADOW, ESID_EA)]);
    // The class 2 status of a new Raw SPU on the console, whose mailbox is
    // empty. The kernel's own mask 7 does not hold that bit.
    let path = cellgov_micro_suite::required_capture!("spu_raw_lifecycle", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let idle = u64::from(u32::from_be_bytes(payload.as_chunks::<4>().0[77]));
    // Before the last mask, the SPU stops and sets S. The SPU sends no second
    // packet before a store to the status register [CBEA p:273 s:21.7], so
    // the copy lacks S.
    let masks = [
        (7, 0),
        (idle as u32, idle),
        (0, idle),
        (idle as u32 | 0x2, idle),
    ];
    let set = |program: &mut Program, mask| {
        program.push([mr(3, 26), li(4, 2), li(5, mask)]);
        program.push(hypercall(SET_SPE_INTERRUPT_MASK));
    };
    for (row, (mask, _)) in masks.into_iter().enumerate() {
        if row == 3 {
            program.start_spu(&[SPU_STOP]);
            program.wait_for_stop();
        }
        set(&mut program, mask);
        program.push([mr(8, 3)]);
        program.push(send_r8());
        program.send_load(None, ld(8, SHADOW, 0x150));
    }
    // The mask holds the bit that stays set after the clear of S, so the SPU
    // sends a packet at the clear [CBEA p:273 s:21.7]. The next stop sends
    // none, and the copy lacks its S.
    program.push([mr(3, 26), li(4, 2), li(5, 0x2), li(6, 0)]);
    program.push(hypercall(CLEAR_SPE_INTERRUPT_STATUS));
    program.push([mr(8, 3)]);
    program.push(send_r8());
    program.start_spu(&[SPU_STOP]);
    program.wait_for_stop();
    program.send_load(None, ld(8, SHADOW, 0x150));
    // S is set again. A mask with S copies nothing, because the packet of the
    // clear is the one that the SPU sends before the next store to the status.
    set(&mut program, idle as u32 | 0x2);
    program.push([mr(8, 3)]);
    program.push(send_r8());
    program.send_load(None, ld(8, SHADOW, 0x150));
    program.push(hypercall(STOP_CALL));

    let run = program.run();
    assert!(
        matches!(run.stop, KernelRunStop::Refused(HypercallRefusal::Unmodelled { number, .. })
            if number == STOP_CALL),
        "{:x?}",
        run.stop
    );
    let words: Vec<u64> = run
        .console
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word))
        .collect();
    let mut expected: Vec<u64> = masks.iter().flat_map(|&(_, copy)| [0, copy]).collect();
    expected.extend([0, idle, 0, idle]);
    assert_eq!(words, expected, "{words:x?}");
}
