//! The page, the page table bytes and the refusal that each access of an SPE
//! gets from the PPE's table search.

use cellgov_ps3_abi::hw::ppu_mmu::{PTE_L, SLB_KP, SLB_KS, SLB_L};
use cellgov_ps3_abi::hw::ppu_supervisor::PPE_SLB_LP;

use super::*;

/// The page table: 2^11 groups from 256 KB to the end of the memory.
const HTAB: u64 = 0x4_0000;
const SEGMENT: u64 = 0x8000_0000_0000_0000;
const VSID: u64 = 0x123;
/// Large pages of 64 KB with LP 0 and of 1 MB with LP 1.
const PAGE_SIZES: u8 = 0b1001;
const PAGE: u64 = 2;

/// The real address of the entry of page [`PAGE`] of the segment.
///
/// [PPC-Book3 p:38 s:4.5.3] The hash is the VSID XOR the page index.
const ENTRY: u64 = HTAB + (VSID ^ PAGE) * 128;

/// A memory whose page table maps [`PAGE`] with the L bit `large` and the
/// doubleword 1 `d1`.
fn memory(large: u64, d1: u64) -> GuestMemory {
    let mut memory = GuestMemory::new(0x8_0000);
    for (at, word) in [(ENTRY, (VSID << 12) | large | 1), (ENTRY + 8, d1)] {
        let range = ByteRange::new(GuestAddr::new(at), 8).unwrap();
        memory.apply_commit(range, &word.to_be_bytes()).unwrap();
    }
    memory
}

type Page = Result<(u64, u64, u64, Vec<(u64, u8)>), &'static str>;

fn translate(slb: &[(u64, u64)], memory: &GuestMemory, ea: u64, write: bool) -> Page {
    translate_spe_address(slb, HTAB, PAGE_SIZES, memory, ea, write)
        .map(|(page, writes)| (page.ea, page.ra, page.len, writes))
        .map_err(|error| error.what)
}

#[test]
fn an_access_gets_its_page_and_the_entry_bytes_that_it_changes() {
    // [PPC-Book3 p:36 s:4.5.1] R is bit 55 of doubleword 1, and C is bit 56.
    // [PPC-Book3 p:45 s:4.10.1] With key 0, PP 00 and PP 10 are read/write,
    // and PP 11 is read only. With key 1, PP 00 is no access.
    let refused = Err("an SPE access that its page does not permit");
    let page = |writes: Vec<(u64, u8)>| Ok((SEGMENT + 0x2000, 0x5000, 0x1000, writes));
    let (r, c) = ((ENTRY + 14, 0x51), (ENTRY + 15, 0x82));
    let rows = [
        (0x5000, false, page(vec![r])),
        (0x5002, false, page(vec![r])),
        (0x5002, true, page(vec![r, c])),
        (0x5182, true, page(vec![])),
        (0x5103, false, page(vec![])),
        (0x5103, true, refused),
    ];
    // The kernel's entries set Kp. A privileged access takes its key from
    // Ks, so Kp refuses nothing.
    let slb = [(0, 0), (SEGMENT | SLB_VALID, (VSID << 12) | SLB_KP)];
    for (d1, write, expected) in rows {
        let given = translate(&slb, &memory(0, d1), SEGMENT + 0x2380, write);
        assert_eq!(given, expected, "{d1:#x}, write {write}");
    }
    // [CBE-Handbook p:111] Table 4-13: the LP bit of the SLB entry selects one of the two large page sizes.
    // Bit 51 of doubleword 1 is the LP bit of the page table entry.
    let large_rows = [
        (0, 0x5_0182, 0x5_0000, 0x1_0000),
        (PPE_SLB_LP, 0x50_1182, 0x50_0000, 0x10_0000),
    ];
    for (lp, d1, ra, len) in large_rows {
        let slb = [(SEGMENT | SLB_VALID, (VSID << 12) | SLB_L | lp)];
        let ea = SEGMENT + PAGE * len;
        let given = translate(&slb, &memory(PTE_L, d1), ea + 0x1234, true);
        assert_eq!(given, Ok((ea, ra, len, vec![])), "{len:#x}");
    }
}

#[test]
fn an_access_with_no_page_gives_its_reason() {
    let entry = (SEGMENT | SLB_VALID, VSID << 12);
    let other = (SEGMENT | SLB_VALID, 0x124 << 12);
    let at = SEGMENT + 0x2000;
    let rows = [
        (
            vec![(SEGMENT, VSID << 12)],
            at,
            "an SPE access in a segment that no SLB entry holds",
        ),
        (
            vec![entry],
            at + 0x1000,
            "an SPE access to a page that no page table entry holds",
        ),
        (
            vec![entry, other],
            at,
            "an SPE with two different SLB entries for one segment",
        ),
        (
            vec![(SEGMENT | SLB_VALID, (VSID << 12) | SLB_KS)],
            at,
            "an SPE access that its page does not permit",
        ),
    ];
    // PP 00 permits an access with key 0 and none with key 1.
    let memory = memory(0, 0x5180);
    for (slb, ea, what) in rows {
        assert_eq!(translate(&slb, &memory, ea, false), Err(what));
    }
    // Two equal entries, an entry that is not valid and the entry of the next
    // segment refuse nothing.
    let invalid = (SEGMENT, 0x124 << 12);
    let next = ((SEGMENT + 0x1000_0000) | SLB_VALID, 0x125 << 12);
    assert_eq!(
        translate(&[entry, invalid, next, entry], &memory, at, false),
        Ok((at, 0x5000, 0x1000, vec![]))
    );
    let past = translate_spe_address(&[entry], 0x10_0000, PAGE_SIZES, &memory, at, false);
    assert_eq!(
        past.err().map(|error| error.what),
        Some("an SPE page table search of bytes that the memory does not give")
    );
    let reserved = translate_spe_address(&[entry], HTAB, 0b1011, &memory, at, false);
    assert_eq!(
        reserved.err().map(|error| error.what),
        Some("an SPE whose registers name no page table or a reserved page size")
    );
}
