//! An access that takes no value from a device-owned byte runs: an lvlx
//! or lvrx whose bytes miss the owned ones, and a dcbst, dcbf or icbi at
//! an owned byte. A load of the byte after them still stops there.

use super::*;

/// An lvlx, lvrx, dcbst, dcbf or icbi with RA = 0 and RB = r5: X-form,
/// primary opcode 31, extended opcode `xo`, target v1.
const fn x_form(xo: u32) -> u32 {
    (31 << 26) | (1 << 21) | (5 << 11) | (xo << 1)
}

const LVLX: u32 = x_form(519);
const LVRX: u32 = x_form(551);
const LVLXL: u32 = x_form(775);
const LVRXL: u32 = x_form(807);
/// The cache-block instructions read RA and RB only, so their RT field
/// is zero.
const DCBST: u32 = x_form(54) & !(1 << 21);
const DCBF: u32 = x_form(86) & !(1 << 21);
const ICBI: u32 = x_form(982) & !(1 << 21);

/// The data quadword that holds the owned bytes, at its offset in the
/// data page.
const QUADWORD: u64 = 0x80;

/// The bytes of the data quadword: byte `i` holds `0xA0 + i`.
fn quadword_bytes() -> [u8; 16] {
    std::array::from_fn(|i| 0xA0 + i as u8)
}

/// [`memory`] with the data quadword's bytes, and with the owned bytes
/// from the real address `DATA_RA + owned_offset`.
fn memory_owning(code: &[u32], owned_offset: u64) -> GuestMemory {
    let mut mem = GuestMemory::new(0x8_0000);
    map_page(&mut mem, 0, CODE_RA);
    map_page(&mut mem, PAGE, DATA_RA);
    for (i, word) in code.iter().enumerate() {
        put(&mut mem, CODE_RA + 4 * i as u64, &word.to_be_bytes());
    }
    put(&mut mem, DATA_RA + QUADWORD, &quadword_bytes());
    mem.declare_unmodelled(SPAN, 0x1000).unwrap();
    let owned = RegisterWord::known((DATA_RA + owned_offset) as u32);
    mem.declare_registers(&[(SPAN, owned)], refuse).unwrap();
    mem.declare_register_owner(SPAN, at_word).unwrap();
    mem
}

/// [`kernel_unit`] with the vector facility available.
fn vector_kernel_unit() -> PpuExecutionUnit {
    let mut unit = kernel_unit();
    let mut sup = unit.state().supervisor().cloned().unwrap();
    sup.msr |= cellgov_ps3_abi::hw::ppu_supervisor::MSR_VXU;
    unit.state_mut().set_supervisor(Some(sup));
    unit
}

/// A thread that does not translate, at the code's first word.
fn real_unit() -> PpuExecutionUnit {
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().pc = CODE_RA;
    unit
}

/// [CBE-Handbook p:744 s:A.3.3 Table A-9] Note 4: lvlx accesses data only up to a 16-byte boundary, so it reads from EA to the end of the quadword.
#[test]
fn an_lvlx_whose_bytes_follow_the_owned_ones_loads_them() {
    for insn in [LVLX, LVLXL] {
        let mem = memory_owning(&[insn], QUADWORD);
        let (r, _, unit) = run(vector_kernel_unit(), &mem, PAGE_EA + QUADWORD + OWNED_LEN);
        assert_eq!(r.fault, None, "insn {insn:#010x}");
        let q = quadword_bytes();
        let mut expected = [0u8; 16];
        expected[..8].copy_from_slice(&q[8..]);
        assert_eq!(
            unit.state().vr[1],
            u128::from_be_bytes(expected),
            "insn {insn:#010x}"
        );
    }
}

/// [CBE-Handbook p:744 s:A.3.3 Table A-9] Note 4: lvrx accesses data only up to a 16-byte boundary, so it reads from the start of the quadword to EA.
#[test]
fn an_lvrx_whose_bytes_precede_the_owned_ones_loads_them() {
    for insn in [LVRX, LVRXL] {
        let mem = memory_owning(&[insn], QUADWORD + 8);
        let (r, _, unit) = run(vector_kernel_unit(), &mem, PAGE_EA + QUADWORD + 4);
        assert_eq!(r.fault, None, "insn {insn:#010x}");
        let q = quadword_bytes();
        let mut expected = [0u8; 16];
        expected[12..].copy_from_slice(&q[..4]);
        assert_eq!(
            unit.state().vr[1],
            u128::from_be_bytes(expected),
            "insn {insn:#010x}"
        );
    }
}

/// [CBE-Handbook p:744 s:A.3.3 Table A-9] Note 4: lvlx accesses data only up to a 16-byte boundary, so it reads from EA to the end of the quadword.
#[test]
fn an_lvlx_that_reaches_owned_bytes_stops_at_the_first_one() {
    let mem = memory_owning(&[LVLX], QUADWORD + 8);
    let (r, _, _) = run(vector_kernel_unit(), &mem, PAGE_EA + QUADWORD + 4);
    assert_eq!(
        stop(&r),
        (
            Some(FaultKind::Guest(FAULT_DEVICE_OWNED_STORAGE)),
            Some(PAGE_EA + QUADWORD + 8),
            Some(DATA_RA + QUADWORD + 8),
            None
        )
    );
}

/// [CBE-Handbook p:744 s:A.3.3 Table A-9] Note 4: lvrx accesses data only up to a 16-byte boundary, so it reads from the start of the quadword to EA.
#[test]
fn an_lvrx_that_reaches_owned_bytes_stops_at_the_first_one() {
    let mem = memory_owning(&[LVRX], QUADWORD);
    let (r, _, _) = run(real_unit(), &mem, DATA_RA + QUADWORD + 12);
    assert_eq!(
        stop(&r),
        (
            Some(FaultKind::Guest(FAULT_DEVICE_OWNED_STORAGE)),
            Some(DATA_RA + QUADWORD),
            Some(DATA_RA + QUADWORD),
            None
        )
    );
}

/// [PPC-Book2 p:18 s:3.2] A cache management instruction is treated as a Load only for translation, program order, protection, reference and change recording, and access ordering.
#[test]
fn a_cache_block_instruction_at_an_owned_byte_runs_on_either_thread() {
    let cases = [DCBST, DCBF, ICBI];
    let mut ran = 0;
    for insn in cases {
        for translating in [true, false] {
            let mem = memory(&[insn]);
            let (unit, at, pc) = if translating {
                (kernel_unit(), PAGE_EA + OWNED_OFFSET, SEGMENT)
            } else {
                (real_unit(), DATA_RA + OWNED_OFFSET, CODE_RA)
            };
            let (r, effects, unit) = run(unit, &mem, at);
            let what = format!("insn {insn:#010x} translating {translating}");
            assert_eq!(stop(&r), (None, None, None, None), "{what}");
            assert_eq!(unit.state().pc, pc + 4, "{what}");
            assert_eq!(writes(&effects), 0, "{what}");
            ran += 1;
        }
    }
    assert_eq!(ran, 6);
}

/// [PPC-Book2 p:18 s:3.2] A cache management instruction is treated as a Load only for translation, program order, protection, reference and change recording, and access ordering.
#[test]
fn a_break_skip_is_not_spent_by_the_rerun_of_a_cache_block_instruction_at_an_owned_byte() {
    let mut ran = 0;
    for translating in [true, false] {
        let (mut unit, at, pc) = if translating {
            (kernel_unit(), PAGE_EA + OWNED_OFFSET, SEGMENT)
        } else {
            (real_unit(), DATA_RA + OWNED_OFFSET, CODE_RA)
        };
        // The one skip covers this hit, so the dcbf runs and retires.
        unit.set_break_pc(pc, 1);
        let mem = memory(&[DCBF]);
        let (r, _, unit) = run(unit, &mem, at);
        assert_eq!(r.fault, None, "translating {translating}");
        assert_eq!(unit.state().pc, pc + 4, "translating {translating}");
        ran += 1;
    }
    assert_eq!(ran, 2);
}

/// [PPC-Book2 p:18 s:3.2] A cache management instruction is treated as a Load only for translation, program order, protection, reference and change recording, and access ordering.
#[test]
fn a_load_after_a_cache_block_instruction_at_an_owned_byte_still_stops_there() {
    let mut ran = 0;
    for translating in [true, false] {
        let mem = memory(&[DCBF, LOADS[0]]);
        let (unit, at, pc) = if translating {
            (kernel_unit(), PAGE_EA + OWNED_OFFSET, SEGMENT)
        } else {
            (real_unit(), DATA_RA + OWNED_OFFSET, CODE_RA)
        };
        let mut unit = unit;
        unit.state_mut().set_gpr(5, at);
        let ctx = ExecutionContext::new(&mem);
        let mut effects = Vec::new();
        let first = unit.run_until_yield(Budget::new(2), &ctx, &mut effects);
        assert_eq!(first.fault, None, "translating {translating}");
        assert_eq!(unit.state().pc, pc + 4, "translating {translating}");
        let second = unit.run_until_yield(Budget::new(2), &ctx, &mut effects);
        assert_eq!(
            stop(&second),
            (
                Some(FaultKind::Guest(FAULT_DEVICE_OWNED_STORAGE)),
                Some(at),
                Some(DATA_RA + OWNED_OFFSET),
                None
            ),
            "translating {translating}"
        );
        ran += 1;
    }
    assert_eq!(ran, 2);
}

#[test]
fn a_batch_after_one_that_a_cache_block_instruction_at_an_owned_byte_ended_runs_to_its_budget() {
    // `ori r0,r0,0`.
    let nop = 24u32 << 26;
    let mut ran = 0;
    for translating in [true, false] {
        let mem = memory(&[DCBF, nop, nop, nop]);
        let (mut unit, at, pc) = if translating {
            (kernel_unit(), PAGE_EA + OWNED_OFFSET, SEGMENT)
        } else {
            (real_unit(), DATA_RA + OWNED_OFFSET, CODE_RA)
        };
        unit.state_mut().set_gpr(5, at);
        let ctx = ExecutionContext::new(&mem);
        let mut effects = Vec::new();
        let first = unit.run_until_yield(Budget::new(2), &ctx, &mut effects);
        assert_eq!(first.fault, None, "translating {translating}");
        assert_eq!(unit.state().pc, pc + 4, "translating {translating}");
        let second = unit.run_until_yield(Budget::new(3), &ctx, &mut effects);
        assert_eq!(second.fault, None, "translating {translating}");
        assert_eq!(unit.state().pc, pc + 16, "translating {translating}");
        ran += 1;
    }
    assert_eq!(ran, 2);
}
