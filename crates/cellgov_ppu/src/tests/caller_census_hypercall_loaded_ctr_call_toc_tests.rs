use super::hypercall_constant_join_tests::{descriptor, mtctr, DESCRIPTORS};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, word};
use super::hypercall_exit_toc_tests::translated_past;
use super::hypercall_real_mode_switch_tests::{mtmsrd, window, OUTSIDE, SC};
use super::*;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_IR, MSR_SF};

/// A TOC with MSR\[SF\] and MSR\[IR\] at 1, so an `mtmsrd` of it keeps
/// the mode.
const TOC_IR: u64 = MSR_SF | 0x1000 | MSR_IR;

/// A branch at `from` to `to`.
fn branch(from: u64, to: u64) -> u32 {
    word(PpuInstruction::B {
        offset: i32::try_from(to.wrapping_sub(from).cast_signed()).expect("a near branch"),
        aa: false,
        link: false,
    })
}

/// A call through CTR that a load gives: `ld r5,0(r4); mtctr r5; bcctrl`.
///
/// The code does not write r5, so the scan knows no constant of CTR and
/// takes it to hold a named address. No target is an address that no
/// segment holds, so nothing but the call itself can make the routine
/// leave the held code.
fn call_through_loaded_ctr() -> [u32; 3] {
    let ld = word(PpuInstruction::Ld {
        rt: 5,
        ra: 4,
        imm: 0,
    });
    let bcctrl = word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: true,
    });
    [ld, mtctr(5), bcctrl]
}

/// The window's site, with a function at [`OUTSIDE`] that runs the call,
/// then `mtmsrd r2` and a branch to the path past the window's `blr`.
///
/// A descriptor with the TOC [`TOC_IR`] names [`OUTSIDE`]. The TOC sets
/// MSR\[IR\], so the `mtmsrd` keeps the mode when r2 holds the TOC.
fn site() -> Vec<(u64, Option<u16>)> {
    let [load, copy, call] = call_through_loaded_ctr();
    let words = [
        load,
        copy,
        call,
        mtmsrd(2, false),
        branch(OUTSIDE + 16, SC + 8),
    ];
    let segments = [
        code(OUTSIDE, &words),
        window(76),
        translated_past(),
        data_bytes(DESCRIPTORS, descriptor(OUTSIDE, TOC_IR)),
    ];
    ordinals(0, &segments)
}

/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_through_a_loaded_ctr_can_enter_real_mode() {
    assert_eq!(site(), [(SC, None)]);
}
