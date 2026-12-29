//! An access or a fetch that reaches an unsourced byte stops at that byte, on
//! a translating thread and on one that does not translate.

use super::*;
use crate::fault_codes::FAULT_UNSOURCED_STORAGE;
use cellgov_mem::UnsourcedOrigin;

/// The offset in the data page of the 8 unsourced bytes.
const UNSOURCED: u64 = OWNED_OFFSET;
const NOP: u32 = 24 << 26;

/// dcbst, dcbf and icbi with RA = 0 and RB = r5.
const CACHE_BLOCKS: [u32; 3] = [
    (31 << 26) | (5 << 11) | (54 << 1),
    (31 << 26) | (5 << 11) | (86 << 1),
    (31 << 26) | (5 << 11) | (982 << 1),
];

/// `lmw r30,0(r5)`.
const LMW: u32 = (46 << 26) | (30 << 21) | (5 << 16);
/// `stmw r30,0(r5)`.
const STMW: u32 = (47 << 26) | (30 << 21) | (5 << 16);
/// `lwarx r4,0,r5`.
const LWARX: u32 = (31 << 26) | (4 << 21) | (5 << 11) | (20 << 1);
/// `stwcx. r4,0,r5`.
const STWCX: u32 = (31 << 26) | (4 << 21) | (5 << 11) | (150 << 1) | 1;
/// `dcbz 0,r5`.
const DCBZ: u32 = (31 << 26) | (5 << 11) | (1014 << 1);

/// An instruction, the offset of r5 from the unsourced bytes, and the offset
/// in them of the first one that the instruction reaches.
type Reach = (u32, i64, u64);

fn mark(mem: &mut GuestMemory, at: u64, len: u64) {
    let origin = UnsourcedOrigin {
        hypercall: 67,
        what: "a copy of a register",
    };
    let range = ByteRange::new(GuestAddr::new(at), len).unwrap();
    mem.mark_unsourced(range, origin).unwrap();
}

/// Memory with `code`, with 0x11 in the 4 bytes on each side of the
/// unsourced ones.
fn marked_memory(code: &[u32]) -> GuestMemory {
    let mut mem = GuestMemory::new(0x8_0000);
    map_page(&mut mem, 0, CODE_RA);
    map_page(&mut mem, PAGE, DATA_RA);
    for (i, word) in code.iter().enumerate() {
        put(&mut mem, CODE_RA + 4 * i as u64, &word.to_be_bytes());
    }
    put(&mut mem, DATA_RA + UNSOURCED - 4, &[0x11; 16]);
    mark(&mut mem, DATA_RA + UNSOURCED, 8);
    mem
}

/// The unit, its first pc, and the address of the data page.
fn on_thread(translating: bool) -> (PpuExecutionUnit, u64, u64) {
    if translating {
        return (kernel_unit(), SEGMENT, PAGE_EA);
    }
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().pc = CODE_RA;
    (unit, CODE_RA, DATA_RA)
}

fn stopped_at(ea: u64, ra: u64) -> (Option<FaultKind>, Option<u64>, Option<u64>, Option<u64>) {
    let fault = FaultKind::Guest(FAULT_UNSOURCED_STORAGE);
    (Some(fault), Some(ea), Some(ra), None)
}

#[test]
fn an_access_that_reaches_an_unsourced_byte_stops_at_the_first_one() {
    let mut rows: Vec<Reach> = Vec::new();
    rows.extend(LOADS.iter().chain(&STORES).map(|&insn| (insn, 0, 0)));
    rows.extend([(LOADS[3], -4, 0), (LOADS[0], 7, 7), (LWZ, 6, 6)]);
    rows.extend([(STORES[3], -4, 0), (LMW, -4, 0), (STMW, -4, 0)]);
    rows.extend([(LWARX, 0, 0), (STWCX, 0, 0), (DCBZ, 0x40, 0)]);
    assert_eq!(rows.len(), 17);
    for (insn, offset, first) in rows {
        for translating in [true, false] {
            let mem = marked_memory(&[insn]);
            let (unit, _, page) = on_thread(translating);
            let at = (page + UNSOURCED).wrapping_add_signed(offset);
            let (r, effects, _) = run(unit, &mem, at);
            let what = format!("insn {insn:#010x} offset {offset} translating {translating}");
            let first = UNSOURCED + first;
            assert_eq!(
                stop(&r),
                stopped_at(page + first, DATA_RA + first),
                "{what}"
            );
            assert_eq!(writes(&effects), 0, "{what}");
        }
    }
}

#[test]
fn a_load_beside_unsourced_bytes_and_a_cache_block_instruction_on_them_run() {
    let beside = [(LWZ, UNSOURCED - 4), (LWZ, UNSOURCED + 8)];
    let blocks = CACHE_BLOCKS.map(|insn| (insn, UNSOURCED));
    for (insn, offset) in beside.into_iter().chain(blocks) {
        for translating in [true, false] {
            let mem = marked_memory(&[insn]);
            let (unit, pc, page) = on_thread(translating);
            let (r, _, unit) = run(unit, &mem, page + offset);
            let what = format!("insn {insn:#010x} offset {offset:#x} translating {translating}");
            assert_eq!(stop(&r), (None, None, None, None), "{what}");
            assert_eq!(unit.state().pc, pc + 4, "{what}");
            if insn == LWZ {
                assert_eq!(unit.state().gpr[4], 0x1111_1111, "{what}");
            }
        }
    }
}

#[test]
fn a_load_of_bytes_that_a_later_write_gave_a_value_reads_them() {
    let mut mem = marked_memory(&[LOADS[3]]);
    put(&mut mem, DATA_RA + UNSOURCED, &[0x22; 8]);
    for translating in [true, false] {
        let (unit, _, page) = on_thread(translating);
        let (r, _, unit) = run(unit, &mem, page + UNSOURCED);
        assert_eq!(r.fault, None);
        assert_eq!(unit.state().gpr[4], 0x2222_2222_2222_2222);
    }
}

#[test]
fn a_fetch_of_a_word_with_an_unsourced_byte_stops_there_after_the_word_before_it() {
    for offset in [4, 6] {
        for translating in [true, false] {
            let mut mem = marked_memory(&[NOP, NOP, NOP]);
            mark(&mut mem, CODE_RA + offset, 2);
            let (unit, pc, _) = on_thread(translating);
            let (before, _, mut unit) = run(unit, &mem, 0);
            assert_eq!(before.fault, None);
            assert_eq!(unit.state().pc, pc + 4);
            let budget = Budget::new(1);
            let r = unit.run_until_yield(budget, &ExecutionContext::new(&mem), &mut Vec::new());
            let what = format!("offset {offset} translating {translating}");
            let expected = stopped_at(pc + offset, CODE_RA + offset);
            assert_eq!(stop(&r), expected, "{what}");
        }
    }
}
