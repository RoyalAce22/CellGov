use super::hypercall_constant_escape_tests::{built, call_routine, BUILDER, ROUTINE};
use super::hypercall_ctr_decrement_tests::window;
use super::hypercall_entry_tests::{code, elf, pointers, word};
use super::hypercall_tests::li;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::{PPC_BLR, PPC_NOP};

/// The words of [`BUILDER`] that build a constant whose escape walk
/// stopped at a limit, for the builder `builder` and the routine
/// `routine` at [`ROUTINE`], or no routine when `routine` is empty.
fn cut_off_walks(builder: &[u32], routine: &[u32]) -> Vec<u64> {
    let mut segments = vec![window(&[]), code(BUILDER, builder), pointers(&[BUILDER])];
    if !routine.is_empty() {
        segments.push(code(ROUTINE, routine));
    }
    hypercall_losses(&elf(0, &segments))
        .expect("the ELF scans")
        .cut_off_walks
}

/// The builder builds 0x3005 with `lis` and `ori`, and each row runs the
/// built GPR into one walk. The walk stops at its call depth in a routine
/// that calls itself, and at its step limit past 2048 `nop`s. A walk that
/// ends with the GPR overwritten stops at no limit.
///
/// The routine that calls itself only when a CR bit is set copies r3 one
/// GPR further on each call, so r11 holds the constant first in the
/// routine that the eighth call enters. The ninth call, its own, is past
/// the depth, and its not-taken path stores r11: the walk escapes there
/// and does not stop at the limit.
///
/// [PPC-Book1 p:20 s:2.4.1] A `bc` with BO = 011at branches only when CR bit BI is 1, and LK = 1 sets LR whether or not the branch is taken.
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
#[test]
fn the_scan_reports_each_built_constant_whose_escape_walk_stopped_at_a_limit() {
    let self_call = word(PpuInstruction::B {
        offset: 0,
        aa: false,
        link: true,
    });
    // addi r11,r10,0 down to addi r4,r3,0; bcl 12,2,routine;
    // std r11,0(r1); b .
    let mut copying_self_call: Vec<u32> = (3..11)
        .rev()
        .map(|ra| {
            word(PpuInstruction::Addi {
                rt: ra + 1,
                ra,
                imm: 0,
            })
        })
        .collect();
    copying_self_call.extend([
        word(PpuInstruction::Bc {
            bo: 0b01100,
            bi: 2,
            offset: -32,
            aa: false,
            link: true,
        }),
        word(PpuInstruction::Std {
            rs: 11,
            ra: 1,
            imm: 0,
        }),
        word(PpuInstruction::B {
            offset: 0,
            aa: false,
            link: false,
        }),
    ]);
    let nops = vec![PPC_NOP; 2050];
    // The walk from the `lis` steps the `ori`, the `nop`s and the `li`, so
    // 2046 `nop`s make 2048 steps and 2047 make 2049. The walk from the
    // `ori` steps one less.
    let nops_to_the_limit = vec![PPC_NOP; 2046];
    let nops_past_the_limit = vec![PPC_NOP; 2047];
    type Row = (&'static str, Vec<u32>, Vec<u32>, Vec<u64>);
    let rows: [Row; 6] = [
        (
            "a call whose routine calls itself past the call depth",
            built(0, 0x3005, &[call_routine(2), li(0, 0), PPC_BLR]),
            vec![self_call, PPC_BLR],
            vec![BUILDER, BUILDER + 4],
        ),
        (
            "a conditional call past the call depth whose not-taken path stores the GPR",
            built(3, 0x3005, &[call_routine(2), li(3, 0), PPC_BLR]),
            copying_self_call,
            vec![],
        ),
        (
            "a run of words past the step limit",
            built(9, 0x3005, &[nops, vec![li(9, 0), PPC_BLR]].concat()),
            vec![],
            vec![BUILDER, BUILDER + 4],
        ),
        (
            "a run of words that ends at the step limit",
            built(
                9,
                0x3005,
                &[nops_to_the_limit, vec![li(9, 0), PPC_BLR]].concat(),
            ),
            vec![],
            vec![],
        ),
        (
            "a run of words that ends one past the step limit",
            built(
                9,
                0x3005,
                &[nops_past_the_limit, vec![li(9, 0), PPC_BLR]].concat(),
            ),
            vec![],
            vec![BUILDER],
        ),
        (
            "a walk that ends with the GPR overwritten",
            built(9, 0x3005, &[li(9, 0), PPC_BLR]),
            vec![],
            vec![],
        ),
    ];
    for (name, builder, routine, expected) in rows {
        assert_eq!(cut_off_walks(&builder, &routine), expected, "{name}");
    }
}
