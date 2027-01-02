use super::hypercall_entry_tests::{code, data_bytes, ordinals, word, POINTERS};
use super::hypercall_real_mode_switch_tests::mtmsrd;
use super::hypercall_tests::{li, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_IR;

const ENTRY: u64 = 0x10_0000;

/// The address of the window below 4 GiB: `li r11,75; nop; sc; b .`.
const WINDOW: u64 = 0x3000;

const SC: u64 = WINDOW + 8;

/// The address of the stub that switches to 32-bit mode: `li r5,MSR_IR;
/// mtmsrd r5,0;` and then the word at 0xFFFF_FFFC, the last word below
/// 4 GiB.
const STUB: u64 = 0xFFFF_FFF4;

/// The address of the caller: `bl .+8; nop; b .`. The return point of the
/// `bl` is 0x1_0000_3004, whose low-order 32 bits are the window's `nop`.
const CALLER: u64 = 0x1_0000_3000;

fn spin() -> u32 {
    word(PpuInstruction::B {
        offset: 0,
        aa: false,
        link: false,
    })
}

fn bctr() -> u32 {
    word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

/// `last` runs at 0xFFFF_FFFC in 32-bit mode. The code pointer is a 32-bit file word, so no doubleword names address 0.
fn sites(last: u32) -> Vec<(u64, Option<u16>)> {
    let stub = code(
        STUB,
        &[
            li(5, i16::try_from(MSR_IR).expect("a low MSR bit")),
            mtmsrd(5, false),
            last,
        ],
    );
    let zero = code(
        0,
        &[li(3, 0x3000), word(PpuInstruction::Mtctr { rs: 3 }), bctr()],
    );
    let bl = word(PpuInstruction::B {
        offset: 8,
        aa: false,
        link: true,
    });
    let caller = code(CALLER, &[bl, NOP, spin()]);
    let window = code(WINDOW, &[li(11, 75), NOP, PPC_SC_1, spin()]);
    let pointer = data_bytes(POINTERS, 0xFFFF_FFF4_u32.to_be_bytes().to_vec());
    ordinals(ENTRY, &[stub, zero, caller, window, pointer])
}

/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
#[test]
fn a_bcctr_at_0_runs_in_32_bit_mode_only_after_a_fall_through_from_0xffff_fffc() {
    assert_eq!(sites(NOP), [(SC, None)]);
    assert_eq!(sites(spin()), [(SC, Some(75))]);
}
