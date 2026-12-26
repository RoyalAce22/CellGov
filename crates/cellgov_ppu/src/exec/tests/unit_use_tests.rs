//! Unit-use bits for title and supervisor threads.

use crate::exec::test_support::uid;
use crate::exec::{execute, ExecuteVerdict};
use crate::instruction::AsmText;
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

/// One instruction of each class, with the unit-use bits that it leaves in
/// a thread that starts with none.
///
/// [PPC-Book3 p:72 s:5.5.10] An attempt to execute a floating-point instruction with MSR\[FP\] = 0 takes the floating-point unavailable interrupt.
/// [PPC-Book1 p:86 s:4.1] The floating-point instructions include the compares, the moves, the loads and stores, and the FPSCR instructions.
/// [AltiVec-PEM p:2-9 s:2.5] An access to a vector register or the VSCR with MSR\[VXU\] = 0 takes the vector unavailable interrupt. The data stream instructions and the VRSAVE moves do not.
///
/// Facts: `topic:hw.ppu.unit_bits`.
const FIRST_USES: [(&str, u32, u64); 24] = [
    ("dss", 0x7C00_066C, 0),
    ("dst", 0x7C03_22AC, 0),
    ("dstst", 0x7C03_22EC, 0),
    ("fadds", 0xEC21_082A, MSR_FP),
    ("fcmpu", 0xFC01_0800, MSR_FP),
    ("fmr", 0xFC20_0890, MSR_FP),
    ("lfd", LFD_F1_0_R3, MSR_FP),
    ("lvsl", 0x7C20_180C, MSR_VXU),
    ("lvx", 0x7C20_18CE, MSR_VXU),
    ("mcrfs", 0xFC00_0080, MSR_FP),
    ("mffs", 0xFC20_048E, MSR_FP),
    ("mfvrsave", 0x7C80_42A6, 0),
    ("mfvscr", 0x1020_0604, MSR_VXU),
    ("mtfsb0", 0xFC00_008C, MSR_FP),
    ("mtfsf", 0xFDFE_0D8E, MSR_FP),
    ("mtvrsave", 0x7C80_43A6, 0),
    ("mtvscr", 0x1000_0E44, MSR_VXU),
    ("stfd", 0xD823_0000, MSR_FP),
    ("stfiwx", 0x7C20_1FAE, MSR_FP),
    ("stvx", 0x7C20_19CE, MSR_VXU),
    ("vaddubm", VADDUBM, MSR_VXU),
    ("vperm", 0x1021_086B, MSR_VXU),
    ("vsldoi", 0x1021_092C, MSR_VXU),
    ("vxor", 0x1021_0CC4, MSR_VXU),
];

/// Runs `word` over one mapped page of zeros.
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

    for (mnemonic, word, bits) in FIRST_USES {
        let insn = crate::decode::decode(word).expect("the word decodes");
        let text = AsmText {
            insn: &insn,
            addr: 0,
            symbols: None,
        }
        .to_string();
        assert_eq!(text.split_whitespace().next(), Some(mnemonic));
        let mut state = PpuState::new();
        assert_eq!(
            run(&mut state, word),
            ExecuteVerdict::Continue,
            "{mnemonic}"
        );
        assert_eq!(state.units_used(), bits, "{mnemonic}");
    }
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
fn execute_leaves_the_unit_use_bit_of_a_faulting_instruction_to_the_unit() {
    let mut state = PpuState::new();
    state.set_gpr(3, 0xFFFF_0000);
    assert!(matches!(
        run(&mut state, LFD_F1_0_R3),
        ExecuteVerdict::MemFault(_)
    ));
    assert_eq!(state.units_used(), 0);
}
