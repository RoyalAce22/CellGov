use super::hypercall_ctr_decrement_tests::{quiet, stub, window, QUIET_SC, SC, VECTOR};
use super::hypercall_entry_tests::{code, ordinals, word};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;

/// The real address of the window's `li r11,75`.
const WINDOW_REAL: u16 = 0x3000;

/// The address of the `sc` after the CTR write of a stub at [`VECTOR`].
const STUB_SC: u64 = VECTOR + 12;

/// [OFW-4.93 lv1 a:0x0F80] `mtctr r1` puts the table entry in CTR before the handler runs.
/// [PPC-Book1 p:26 s:2.4.2] The special registers that `sc` alters depend on the system service.
#[test]
fn a_real_mode_bctr_after_a_hypercall_leaves_every_site_unresolved() {
    let segments = [stub(VECTOR, WINDOW_REAL, &[PPC_SC_1]), window(&[]), quiet()];
    assert_eq!(
        ordinals(0, &segments),
        [(STUB_SC, None), (SC, None), (QUIET_SC, None)]
    );
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_real_mode_bctr_after_a_system_call_reaches_the_built_address() {
    let sc = word(PpuInstruction::Sc { lev: 0 });
    let segments = [stub(VECTOR, WINDOW_REAL, &[sc]), window(&[]), quiet()];
    assert_eq!(
        ordinals(0, &segments),
        [(SC, Some(75)), (QUIET_SC, Some(77))]
    );
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr`, forms of `mtspr`, copy RS into LR or CTR.
#[test]
fn an_mtctr_after_a_hypercall_ends_the_ctr_of_its_return() {
    let words = [
        PPC_SC_1,
        word(PpuInstruction::Addis {
            rt: 3,
            ra: 0,
            imm: 0,
        }),
        word(PpuInstruction::Ori {
            ra: 3,
            rs: 3,
            imm: WINDOW_REAL,
        }),
        word(PpuInstruction::Mtctr { rs: 3 }),
        word(PpuInstruction::Bcctr {
            bo: 0b10100,
            bi: 0,
            link: false,
        }),
    ];
    let segments = [code(VECTOR, &words), window(&[]), quiet()];
    assert_eq!(
        ordinals(0, &segments),
        [(VECTOR, None), (SC, Some(75)), (QUIET_SC, Some(77))]
    );
}
