//! `execute` turns on the unit-use bit of the facility that an
//! instruction needs, for a thread with no supervisor registers and
//! after the instruction completes.

use crate::exec::test_support::uid;
use crate::exec::{execute, ExecuteVerdict};
use crate::state::PpuState;
use crate::store_buffer::StoreBuffer;
use crate::supervisor::SupervisorState;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_FP, MSR_VXU};

/// `fadd f1,f1,f1`.
const FADD: u32 = 0xFC21_082A;
/// `vaddubm v1,v1,v1`.
const VADDUBM: u32 = 0x1021_0800;
/// `li r3,1`.
const LI_R3_1: u32 = 0x3860_0001;
/// `lfd f1,0(r3)`.
const LFD_F1_0_R3: u32 = 0xC823_0000;

/// Run the instruction `word` on `state` over one mapped page of zeros
/// and return its verdict.
fn run(state: &mut PpuState, word: u32) -> ExecuteVerdict {
    let insn = crate::decode::decode(word).expect("the word decodes");
    let page = [0u8; 0x1000];
    let views = [cellgov_mem::RegionView::plain(0, &page)];
    let mut effects = Vec::new();
    let mut stores = StoreBuffer::new();
    execute(&insn, state, uid(), &views, &mut effects, &mut stores)
}

#[test]
fn a_title_thread_turns_on_the_unit_that_an_instruction_uses() {
    let mut state = PpuState::new();
    assert_eq!(run(&mut state, LI_R3_1), ExecuteVerdict::Continue);
    assert_eq!(state.units_used(), 0, "an integer instruction uses no unit");
    assert_eq!(run(&mut state, FADD), ExecuteVerdict::Continue);
    assert_eq!(state.units_used(), MSR_FP);
    assert_eq!(run(&mut state, VADDUBM), ExecuteVerdict::Continue);
    assert_eq!(state.units_used(), MSR_FP | MSR_VXU);
    assert!(state.hash_is_current());

    let mut vector_first = PpuState::new();
    assert_eq!(run(&mut vector_first, VADDUBM), ExecuteVerdict::Continue);
    assert_eq!(vector_first.units_used(), MSR_VXU);
}

#[test]
fn a_thread_with_supervisor_registers_turns_on_no_unit_use_bit() {
    let mut state = PpuState::new();
    state.set_supervisor(Some(SupervisorState::new(MSR_FP | MSR_VXU)));
    assert_eq!(run(&mut state, FADD), ExecuteVerdict::Continue);
    assert_eq!(run(&mut state, VADDUBM), ExecuteVerdict::Continue);
    assert_eq!(state.units_used(), 0);
}

#[test]
fn a_faulting_instruction_turns_on_no_unit_use_bit() {
    let mut state = PpuState::new();
    state.set_gpr(3, 0xFFFF_0000);
    assert!(matches!(
        run(&mut state, LFD_F1_0_R3),
        ExecuteVerdict::MemFault(_)
    ));
    assert_eq!(state.units_used(), 0);
}
