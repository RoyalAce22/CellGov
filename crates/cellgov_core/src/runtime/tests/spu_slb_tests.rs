//! The SLB of a physical SPU without a kernel: its entries after each
//! store, the bits and the invalidates that it takes, and the translations
//! that find no page table for the SPE.

use cellgov_lv1::{AddressSpace, AddressSpaceChange};
use cellgov_ps3_abi::hw::ppu_supervisor::SLB_VALID;

use super::super::spu_privilege_1::tests::{enabled, runtime, SPU};
use super::*;

const SEGMENT: u64 = 0xC000_0000;
const CLASS: u64 = SLB_VSID_CLASS;

/// An SLB with the valid entries `entries`, each a segment and a VSID
/// doubleword, from index 0.
fn slb(entries: &[(u64, u64)]) -> MfcSlb {
    let mut slb = MfcSlb::default();
    for (index, &(segment, vsid)) in (0..).zip(entries) {
        slb.store(SlbRegister::Index, index);
        slb.store(SlbRegister::Vsid, vsid);
        slb.store(SlbRegister::Esid, segment | SLB_VALID);
    }
    slb
}

fn words(slb: &MfcSlb) -> Vec<(u64, u64)> {
    let entries = slb.entries.iter();
    entries.map(|entry| (entry.esid, entry.vsid)).collect()
}

#[test]
fn each_slb_register_takes_the_bits_of_its_layout() {
    // The bits `first` to `last` of a doubleword, bit 0 the most significant.
    let bits = |first: u32, last: u32| (!0_u64 >> first) & (!0_u64 << (63 - last));
    let rows = [
        // [CBE-Handbook p:103 s:4.3.3] The SLB has 8 entries.
        (SlbRegister::Index, 7),
        // [CBEA p:196 s:14.2.3] Bits 0:35 are the ESID, and bit 36 is V.
        (SlbRegister::Esid, bits(0, 36)),
        // [CBE-Handbook p:103 s:4.3.3] The MFC implements 37 bits of the VSID, so bits 15:51.
        // [CBEA p:197 s:14.2.4] Ks, Kp, N, L and C are bits 52:56.
        // [CBEA p:198 s:14.2.4] LP is bits 58:59, of which the MFC has one.
        (SlbRegister::Vsid, bits(15, 56) | bits(59, 59)),
        // [CBEA p:199 s:14.2.5] Bits 0:35 are the ESID, and bit 36 is the class.
        (SlbRegister::InvalidateEntry, bits(0, 36)),
        // [CBE-Handbook p:106 s:4.3.3.4] The register retains no data.
        (SlbRegister::InvalidateAll, !0),
    ];
    for (register, taken) in rows {
        assert_eq!(register.store_bits(), taken, "{register:?}");
    }
}

#[test]
fn a_translation_without_an_area_a_page_table_or_two_large_page_sizes_is_refused() {
    const EA: u64 = 0xC000_0000;
    let space = |page_size_count| AddressSpace {
        vas_id: 2,
        htab_size_exp: 18,
        page_size_count,
        page_shifts: 0x1014_0000_0000_0000,
        mapping: None,
    };
    let unmodelled = |what| Err(MfcTranslationError::Unmodelled { ea: EA, what });
    // The page size count of the SPE's address space, or no address space,
    // and the answer to a translation.
    // Facts: `hw.spu.area_enable.page_sizes`.
    let rows = [
        (
            None,
            unmodelled("the hypervisor holds no page table for the SPE's address space"),
        ),
        (
            Some(1),
            unmodelled("the SPE's address space does not name two large page sizes"),
        ),
        // The translator of the runtime gives the segment fault, so that
        // fault shows that the search ran.
        (Some(2), Err(MfcTranslationError::Segment { ea: EA })),
    ];
    for (page_sizes, answer) in rows {
        let mut rt = runtime();
        if let Some(count) = page_sizes {
            let constructed = AddressSpaceChange::Constructed(space(count));
            rt.hypervisor.apply_change_unchecked(constructed.into());
        }
        for change in enabled(40) {
            rt.hypervisor.apply_change_unchecked(change.into());
        }
        let given = rt.translate_spu_mfc_address(SPU, EA, MfcAccess::Get);
        assert_eq!(given, answer, "{page_sizes:?}");
        let other = rt.translate_spu_mfc_address(SPU + 1, EA, MfcAccess::Get);
        assert_eq!(other, unmodelled("the SPU has no area"), "{page_sizes:?}");
    }
}

#[test]
fn a_store_before_any_index_store_lands_in_the_last_entry_of_lv1s_reset() {
    // The reset clears the entries from index 0 to index 7, and stores no
    // index after that [OFW-4.93 lv1 a:0x2F8A80-0x2F8AC4].
    let mut slb = MfcSlb::default();
    slb.store(SlbRegister::Vsid, 0x12_3400);
    slb.store(SlbRegister::Esid, SEGMENT | SLB_VALID);
    let mut expected = [(0, 0); 8];
    expected[7] = (SEGMENT | SLB_VALID, 0x12_3400);
    assert_eq!(words(&slb), expected);
}

#[test]
fn an_invalidate_clears_v_of_the_entries_that_it_names_and_leaves_the_other_bits() {
    const OTHER: u64 = 0xD000_0000;
    let before = [(SEGMENT, 0x12_3500), (OTHER, 0x45_6400)];
    let valid = |segment, vsid| (segment | SLB_VALID, vsid);
    let [first, second] = before;
    let rows = [
        (
            SlbRegister::InvalidateEntry,
            SEGMENT,
            [first, valid(OTHER, second.1)],
        ),
        (
            SlbRegister::InvalidateEntry,
            0xE000_0000,
            before.map(|(segment, vsid)| valid(segment, vsid)),
        ),
        (SlbRegister::InvalidateAll, 0, before),
    ];
    for (register, value, after) in rows {
        let mut slb = slb(&before);
        assert_eq!(slb.check_store(register, value), Ok(()), "{register:?}");
        slb.store(register, value);
        assert_eq!(words(&slb)[..2], after, "{register:?} {value:#x}");
        assert!(words(&slb)[2..].iter().all(|&entry| entry == (0, 0)));
        assert_eq!(slb.load(register), Some(0), "{register:?}");
    }
}

#[test]
fn an_invalidate_with_the_other_class_of_a_valid_entry_is_refused() {
    let refused = Err(SpuAreaRefusal::SlbClass);
    let class = SLB_INVALIDATE_CLASS;
    let rows = [
        (0, SEGMENT, Ok(())),
        (0, SEGMENT | class, refused),
        (CLASS, SEGMENT, refused),
        (CLASS, SEGMENT | class, Ok(())),
        (CLASS, 0xD000_0000, Ok(())),
    ];
    for (vsid, value, expected) in rows {
        let mut slb = slb(&[(SEGMENT, vsid)]);
        let checked = slb.check_store(SlbRegister::InvalidateEntry, value);
        assert_eq!(checked, expected, "{vsid:#x} {value:#x}");
        // A store to SLB_ESID is no invalidate, although its V bit is at the
        // position of the class bit.
        let checked = slb.check_store(SlbRegister::Esid, value);
        assert_eq!(checked, Ok(()), "{vsid:#x} {value:#x}");
        // An entry with V 0 matches no invalidate.
        slb.store(SlbRegister::InvalidateAll, 0);
        let checked = slb.check_store(SlbRegister::InvalidateEntry, value);
        assert_eq!(checked, Ok(()), "{vsid:#x} {value:#x}");
    }
}
