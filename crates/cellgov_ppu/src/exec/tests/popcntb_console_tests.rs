//! RA and RS at the interrupt of a `popcntb`, held to the
//! `ppu_popcntb_kept_registers` capture from the reference console.
//!
//! Facts: `hw.ppu.popcntb.kept_registers`.

use crate::decode::decode;
use crate::exec::fault::PpuFault;
use crate::exec::test_support::exec_no_mem;
use crate::exec::ExecuteVerdict;
use crate::instruction::PpuInstruction;
use crate::state::PpuState;

/// `popcntb r28,r29`, the probe's word.
const POPCNTB_R28_R29: u32 = 0x7FBC_00F4;

/// The marker of a finished run ("KEPT").
const DONE: u32 = 0x4B45_5054;

/// The event data that the 4.93 kernel gives an illegal-instruction
/// interrupt.
const EVENT_ILLEGAL: u64 = 0x0400_0000;

/// What the probe puts in r28 and r29 ahead of the word.
const PRESET: [u64; 2] = [0xA0A1_A2A3_B0B1_B21C, 0xA0A1_A2A3_B0B1_B21D];

#[test]
fn a_popcntb_leaves_ra_and_rs_as_the_console_does_at_its_illegal_instruction_interrupt() {
    let path =
        cellgov_micro_suite::required_capture!("ppu_popcntb_kept_registers", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    assert_eq!(payload.len(), 96, "payload length");
    let words: Vec<u32> = payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_be_bytes(*w))
        .collect();
    let double = |i: usize| (u64::from(words[i]) << 32) | u64::from(words[i + 1]);
    assert_eq!((words[0], words[1]), (DONE, 0), "the probe finished");
    // The event is the child's, the child stopped at the word, and every
    // register read answered.
    assert_eq!((words[6], words[7], words[12]), (1, 0, 1), "the event");
    assert_eq!((words[13], words[14]), (1, 0), "the reads");
    assert_eq!(double(10), EVENT_ILLEGAL, "the event data");

    let insn = decode(POPCNTB_R28_R29).expect("the word decodes");
    assert_eq!(insn, PpuInstruction::Popcntb { ra: 28, rs: 29 });
    let mut state = PpuState::new();
    state.set_gpr(28, PRESET[0]);
    state.set_gpr(29, PRESET[1]);
    let verdict = exec_no_mem(&insn, &mut state);
    assert_eq!(verdict, ExecuteVerdict::Fault(PpuFault::illegal("popcntb")));
    let cellgov = [state.gpr[28], state.gpr[29]];
    assert_eq!(cellgov, [double(16), double(18)], "r28 and r29");
}
