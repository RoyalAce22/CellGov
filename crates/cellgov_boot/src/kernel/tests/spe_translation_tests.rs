//! The page and the refusal that each access of a type 1 SPE gets. The search
//! of the page table has its own tests in `cellgov_ppu`.

use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_L, SLB_KP, SLB_KS, SLB_L};
use cellgov_ps3_abi::hw::ppu_supervisor::{PPE_SLB_LP, SLB_VALID};

use super::*;

/// The page table: 2^11 groups from 256 KB to the end of the memory.
const HTAB: u64 = 0x4_0000;
const SEGMENT: u64 = 0x8000_0000_0000_0000;
const VSID: u64 = 0x123;
const PAGE: u64 = SEGMENT + 0x2000;

/// The real address of the entry of [`PAGE`].
///
/// [PPC-Book3 p:38 s:4.5.3] The hash is the VSID XOR the page index.
const ENTRY: u64 = HTAB + (VSID ^ 2) * 128;

/// A memory whose page table maps page 2 of the segment with the L bit
/// `large` and the doubleword 1 `d1`.
fn memory(large: u64, d1: u64) -> GuestMemory {
    let mut memory = GuestMemory::new(0x8_0000);
    for (at, word) in [(ENTRY, (VSID << 12) | large | 1), (ENTRY + 8, d1)] {
        let range = ByteRange::new(GuestAddr::new(at), 8).unwrap();
        memory.apply_commit(range, &word.to_be_bytes()).unwrap();
    }
    memory
}

/// The registers of an SPE whose SLB starts with `entries`.
fn tables(entries: &[(u64, u64)]) -> SpeTables {
    let mut slb = [(0, 0); 8];
    slb[..entries.len()].copy_from_slice(entries);
    SpeTables {
        slb,
        sdr: HTAB,
        // Large pages of 64 KB with LP 0 and of 1 MB with LP 1.
        page_sizes: 0b1001,
    }
}

#[test]
fn a_privileged_access_gets_its_page_and_the_entry_bytes_that_it_changes() {
    // The kernel's entries set Kp. A privileged access takes its key from
    // Ks, so Kp refuses nothing.
    let small = tables(&[(0, 0), (SEGMENT | SLB_VALID, (VSID << 12) | SLB_KP)]);
    // [PPC-Book3 p:36 s:4.5.1] R is bit 55 of doubleword 1, and C is bit 56.
    let (r, c) = ((ENTRY + 14, 0x51), (ENTRY + 15, 0x82));
    for (d1, write, entry_writes) in [
        (0x5000, false, vec![r]),
        (0x5002, true, vec![r, c]),
        (0x5182, true, vec![]),
    ] {
        let expected = SpePage {
            ea: PAGE,
            ra: 0x5000,
            len: 0x1000,
            entry_writes,
        };
        let given = translate(&small, &memory(0, d1), PAGE + 0x380, write);
        assert_eq!(given, Ok(expected), "{d1:#x}, write {write}");
    }
    // [CBE-Handbook p:111 s:4.3.5.3] Table 4-13: the LP bit of the SLB entry selects one of the two large page sizes.
    // Bit 51 of doubleword 1 is the LP bit of the page table entry.
    for (lp, d1, ra, len) in [
        (0, 0x5_0182, 0x5_0000, 0x1_0000),
        (PPE_SLB_LP, 0x50_1182, 0x50_0000, 0x10_0000),
    ] {
        let large = tables(&[(SEGMENT | SLB_VALID, (VSID << 12) | SLB_L | lp)]);
        let ea = SEGMENT + 2 * len;
        let expected = SpePage {
            ea,
            ra,
            len,
            entry_writes: vec![],
        };
        let given = translate(&large, &memory(PTE_L, d1), ea + 0x1234, true);
        assert_eq!(given, Ok(expected), "a page of {len:#x} bytes");
    }
}

/// The SLB entries and the address of an access, with the real address of
/// its page or the reason that it has none.
type Row<'a> = (&'a [(u64, u64)], u64, Result<u64, &'static str>);

#[test]
fn an_access_with_no_page_gives_its_reason() {
    let entry = (SEGMENT | SLB_VALID, VSID << 12);
    let other = (SEGMENT | SLB_VALID, 0x124 << 12);
    let invalid = (SEGMENT, 0x124 << 12);
    let next = ((SEGMENT + 0x1000_0000) | SLB_VALID, 0x125 << 12);
    let two_entries = "an SPE with two different SLB entries for one segment";
    // PP 00 permits an access with key 0 and none with key 1.
    let memory = memory(0, 0x5180);
    let rows: [Row<'_>; 6] = [
        (
            &[invalid],
            PAGE,
            Err("an SPE access in a segment that no SLB entry holds"),
        ),
        (
            &[entry],
            PAGE + 0x1000,
            Err("an SPE access to a page that no page table entry holds"),
        ),
        (&[entry, other], PAGE, Err(two_entries)),
        (&[other, entry], PAGE, Err(two_entries)),
        (
            &[(entry.0, entry.1 | SLB_KS)],
            PAGE,
            Err("an SPE access that its page does not permit"),
        ),
        // Two equal entries, an entry that is not valid and the entry of the
        // next segment refuse nothing.
        (&[entry, invalid, next, entry], PAGE, Ok(0x5000)),
    ];
    for (row, (slb, ea, expected)) in rows.into_iter().enumerate() {
        let given = translate(&tables(slb), &memory, ea, false);
        let given = given.map(|page| page.ra).map_err(|error| error.what);
        assert_eq!(given, expected, "row {row}");
    }
    let past = SpeTables {
        sdr: 0x10_0000,
        ..tables(&[entry])
    };
    assert_eq!(
        translate(&past, &memory, PAGE, false).map_err(|error| error.what),
        Err("the memory does not give the bytes of the page table")
    );
}
