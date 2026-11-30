//! A dcbst, dcbf or icbi at a byte of an unmodelled span runs, because
//! it takes no value from the byte: at a byte no device owns, and at a
//! register word whose read model answers nothing. A load of the byte
//! after it still stops there.
//!
//! [PPC-Book2 p:18 s:3.2] A cache management instruction is treated as a Load only for translation, program order, protection, reference and change recording, and access ordering.

use super::*;
use crate::fault_codes::{FAULT_DATA_STORAGE, FAULT_REFUSED_REGISTER, FAULT_UNMODELLED_STORAGE};

/// DSISR bit 1 (0x4000_0000) in the low half of a data storage fault code,
/// the code the unit gives a load at a byte no region holds.
const DSISR_NO_TRANSLATION_HIGH: u32 = 0x4000;

/// A dcbst, dcbf or icbi with RA = 0 and RB = r5: X-form, primary
/// opcode 31, extended opcode `xo`.
const fn block_form(xo: u32) -> u32 {
    (31 << 26) | (5 << 11) | (xo << 1)
}

const DCBST: u32 = block_form(54);
const DCBF: u32 = block_form(86);
const ICBI: u32 = block_form(982);

/// Page 8 of the segment maps the device span.
const SPAN_PAGE: u64 = 8;
const SPAN_EA: u64 = SEGMENT + (SPAN_PAGE << 12);
/// The register word at the span's first byte answers no read.
const REGISTER_OFFSET: u64 = 0;
/// A byte of the span that is no register word and no device owns.
const PLAIN_OFFSET: u64 = 0x100;

/// Memory with `code` at [`CODE_RA`], page [`SPAN_PAGE`] mapped onto the
/// unmodelled span at [`SPAN`], and a register word at its first byte
/// that answers no read.
fn span_memory(code: &[u32]) -> GuestMemory {
    let mut mem = GuestMemory::new(0x8_0000);
    map_page(&mut mem, 0, CODE_RA);
    map_page(&mut mem, SPAN_PAGE, SPAN);
    for (i, word) in code.iter().enumerate() {
        put(&mut mem, CODE_RA + 4 * i as u64, &word.to_be_bytes());
    }
    mem.declare_unmodelled(SPAN, 0x1000).unwrap();
    mem.declare_registers(&[(SPAN, RegisterWord::UNKNOWN)], refuse)
        .unwrap();
    mem
}

/// A thread that does not translate, at the code's first word.
fn real_unit() -> PpuExecutionUnit {
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().pc = CODE_RA;
    unit
}

/// The unit, the address of the span byte at `offset` and the first pc.
fn on_thread(translating: bool, offset: u64) -> (PpuExecutionUnit, u64, u64) {
    if translating {
        (kernel_unit(), SPAN_EA + offset, SEGMENT)
    } else {
        (real_unit(), SPAN + offset, CODE_RA)
    }
}

#[test]
fn a_cache_block_instruction_at_an_unmodelled_byte_runs_on_either_thread() {
    let mut ran = 0;
    for insn in [DCBST, DCBF, ICBI] {
        for offset in [PLAIN_OFFSET, REGISTER_OFFSET] {
            for translating in [true, false] {
                let mem = span_memory(&[insn]);
                let (unit, at, pc) = on_thread(translating, offset);
                let (r, effects, unit) = run(unit, &mem, at);
                let what =
                    format!("insn {insn:#010x} offset {offset:#x} translating {translating}");
                assert_eq!(stop(&r), (None, None, None, None), "{what}");
                assert_eq!(unit.state().pc, pc + 4, "{what}");
                assert_eq!(writes(&effects), 0, "{what}");
                ran += 1;
            }
        }
    }
    assert_eq!(ran, 12);
}

#[test]
fn a_load_after_a_cache_block_instruction_at_an_unmodelled_byte_still_stops_there() {
    let cases = [
        (PLAIN_OFFSET, FAULT_UNMODELLED_STORAGE),
        (REGISTER_OFFSET, FAULT_REFUSED_REGISTER),
    ];
    let mut ran = 0;
    for (offset, code) in cases {
        for translating in [true, false] {
            let mem = span_memory(&[DCBF, LWZ]);
            let (mut unit, at, pc) = on_thread(translating, offset);
            unit.state_mut().set_gpr(5, at);
            let ctx = ExecutionContext::new(&mem);
            let mut effects = Vec::new();
            let what = format!("offset {offset:#x} translating {translating}");
            let first = unit.run_until_yield(Budget::new(2), &ctx, &mut effects);
            assert_eq!(first.fault, None, "{what}");
            assert_eq!(unit.state().pc, pc + 4, "{what}");
            let second = unit.run_until_yield(Budget::new(2), &ctx, &mut effects);
            // A thread that does not translate holds no view of a span
            // byte, so its load takes the same data storage code as a
            // load at any byte no region holds, and not the stop at an
            // owned byte.
            // [PPC-Book3 p:67 s:5.5] DSISR bit 1 marks a data access with data relocation on whose translation neither PTEG holds.
            let expected = if translating {
                FaultKind::Guest(code)
            } else {
                FaultKind::Guest(FAULT_DATA_STORAGE | DSISR_NO_TRANSLATION_HIGH)
            };
            assert_eq!(second.fault, Some(expected), "{what}");
            assert_eq!(unit.state().pc, pc + 4, "{what}");
            ran += 1;
        }
    }
    assert_eq!(ran, 4);
}
