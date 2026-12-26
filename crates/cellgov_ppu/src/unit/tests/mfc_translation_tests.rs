//! The page, the page table bytes and the fault that each access of an MFC
//! gets from the PPE's table search.

use cellgov_exec::MfcSlbEntry;
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_G, PTE_I, PTE_N, SLB_KP, SLB_KS, SLB_L, SLB_N};
use cellgov_ps3_abi::hw::ppu_supervisor::{PPE_SLB_LP, SLB_VALID};

use super::*;

/// The page table: 2^11 groups from 256 KB to the end of the memory.
const HTAB: u64 = 0x4_0000;
const SEGMENT: u64 = 0x8000_0000_0000_0000;
const VSID: u64 = 0x123;
/// Large pages of 64 KB with LP 0 and of 1 MB with LP 1.
const PAGE_SIZES: u8 = 0b1001;

const RW: u64 = 0b10;
const READ_ONLY: u64 = 0b11;
const KEYED: u64 = 0b00;
const R: u64 = 0x100;
const C: u64 = 0x80;

/// The entry of page `index` of the segment, in slot 0 of its primary
/// group.
///
/// [PPC-Book3 p:38 s:4.5.3] The hash is the VSID XOR the page index.
fn entry(index: u64) -> u64 {
    HTAB + ((VSID ^ index) & 0x7FF) * 128
}

/// A memory whose page table maps page `index` of the segment with the
/// doubleword 1 `d1`, and with the L bit `large` in doubleword 0.
fn memory(index: u64, d1: u64, large: u64) -> GuestMemory {
    let mut memory = GuestMemory::new(0x8_0000);
    let words = [(VSID << 12) | large | 1, d1];
    for (at, word) in (entry(index)..).step_by(8).zip(words) {
        let range = ByteRange::new(GuestAddr::new(at), 8).unwrap();
        memory.apply_commit(range, &word.to_be_bytes()).unwrap();
    }
    memory
}

fn registers(flags: u64, problem_state: bool) -> MfcTranslationRegisters {
    let mut slb = [MfcSlbEntry::default(); 8];
    slb[5] = MfcSlbEntry {
        esid: SEGMENT | SLB_VALID,
        vsid: (VSID << 12) | flags,
    };
    MfcTranslationRegisters {
        slb,
        sdr: HTAB,
        page_sizes: PAGE_SIZES,
        problem_state,
    }
}

#[test]
fn an_access_gets_its_page_with_r_and_a_put_gets_c() {
    use MfcAccess::{Get, Put};
    const SMALL: u64 = 0x1000;
    // The segment's flags, the page's index and doubleword 1, the access, and
    // the page's real address and length with the entry bytes that change.
    //
    // [PPC-Book3 p:36 s:4.5.1] R is bit 55 of doubleword 1, and C is bit 56.
    let rows = [
        (0, 2, 0x5000 | RW, Get, 0x5000, SMALL, vec![(14, 0x51)]),
        (0, 2, 0x5000 | RW | R, Get, 0x5000, SMALL, vec![]),
        (
            0,
            2,
            0x5000 | RW,
            Put,
            0x5000,
            SMALL,
            vec![(14, 0x51), (15, 0x82)],
        ),
        (0, 2, 0x5000 | RW | R | C, Put, 0x5000, SMALL, vec![]),
        (0, 2, 0x5000 | READ_ONLY | R, Get, 0x5000, SMALL, vec![]),
        // [CBEA p:197 s:14.2.4] The N bit of a segment refuses no MFC command.
        // [PPC-Book3 p:45 s:4.10.1] N and G of the page refuse only instruction fetches.
        (
            SLB_N,
            2,
            0x5000 | RW | R | PTE_G | PTE_N,
            Get,
            0x5000,
            SMALL,
            vec![],
        ),
        (SLB_L, 2, 0x3_0000 | RW | R, Get, 0x3_0000, 0x1_0000, vec![]),
        (
            SLB_L | PPE_SLB_LP,
            2,
            0x20_1000 | RW | R,
            Get,
            0x20_0000,
            0x10_0000,
            vec![],
        ),
    ];
    // WIMG is bits 57:60 of doubleword 1. The second setting is W, M and G
    // without I, and the last one is those three with I.
    // [CBE-Handbook p:90 s:4.2.6.7] Table 4-4: a page with I 0 is cacheable, whatever W, M and G are.
    let settings = [(0, false), (0x58, false), (PTE_I, true), (0x78, true)];
    let cases = settings
        .into_iter()
        .flat_map(|setting| rows.clone().map(|row| (row, setting)));
    for (row, ((flags, index, d1, access, ra, len, writes), setting)) in cases.enumerate() {
        let (wimg, caching_inhibited) = setting;
        let d1 = d1 | wimg;
        let large = if flags & SLB_L != 0 { 0x4 } else { 0 };
        let memory = memory(index, d1, large);
        let page = SEGMENT + index * len;
        let given = translate_mfc_address(&registers(flags, false), &memory, page + 0x380, access);
        let entry_writes = writes
            .into_iter()
            .map(|(at, byte)| {
                // Byte 15 holds C and WIMG.
                let byte = if at == 15 { byte | wimg as u8 } else { byte };
                let at = GuestAddr::new(entry(index) + at);
                (ByteRange::new(at, 1).unwrap(), byte)
            })
            .collect();
        let expected = MfcPage {
            ea: page,
            ra,
            len,
            caching_inhibited,
            entry_writes,
        };
        assert_eq!(given, Ok(expected), "row {row}");
    }
}

#[test]
fn an_access_that_no_page_permits_gets_its_fault() {
    use MfcAccess::{Get, Put};
    let ea = SEGMENT + 0x2010;
    let segment = |ea| MfcTranslationError::Segment { ea };
    let protection = MfcTranslationError::Protection { ea };
    let ok = |access, d1, flags, problem_state| {
        let registers = registers(flags, problem_state);
        translate_mfc_address(&registers, &memory(2, d1 | R | C, 0), ea, access).map(|page| page.ra)
    };
    // [PPC-Book3 p:45 s:4.10.1] With key 1, PP 00 permits no access. PP 11
    // permits no store with either key. The key is Ks, or Kp in problem
    // state.
    let rows = [
        (Put, READ_ONLY, 0, false, Err(protection)),
        (Get, KEYED, SLB_KS, false, Err(protection)),
        (Get, KEYED, SLB_KP, true, Err(protection)),
        (Get, KEYED, SLB_KP, false, Ok(0x5000)),
        (Put, KEYED, SLB_KP, false, Ok(0x5000)),
    ];
    for (row, (access, pp, flags, problem_state, expected)) in rows.into_iter().enumerate() {
        let given = ok(access, 0x5000 | pp, flags, problem_state);
        assert_eq!(given, expected, "row {row}");
    }

    let memory = memory(2, 0x5000 | RW, 0);
    let registers = registers(0, false);
    let translate = |registers: &_, ea| translate_mfc_address(registers, &memory, ea, Get);
    let hole = SEGMENT + 0x3000;
    let next = SEGMENT + 0x1000_2010;
    let mut invalid = registers;
    invalid.slb[5].esid &= !SLB_VALID;
    let not_found = MfcTranslationError::NotFound { ea: hole };
    let rows = [
        ("a page that no entry maps", registers, hole, not_found),
        (
            "a segment that no entry holds",
            registers,
            next,
            segment(next),
        ),
        ("an entry with V 0", invalid, ea, segment(ea)),
    ];
    for (name, registers, ea, expected) in rows {
        assert_eq!(translate(&registers, ea), Err(expected), "{name}");
    }

    // A table past the end of the memory, and a reserved page size.
    for (sdr, page_sizes) in [(0x10_0000, PAGE_SIZES), (HTAB, 0b1011)] {
        let refused = MfcTranslationRegisters {
            sdr,
            page_sizes,
            ..registers
        };
        assert!(
            matches!(
                translate(&refused, ea),
                Err(MfcTranslationError::Unmodelled { ea: at, .. }) if at == ea
            ),
            "{sdr:#x} {page_sizes:#b}"
        );
    }
}

#[path = "mfc_translation_slb_order_tests.rs"]
mod slb_order;
