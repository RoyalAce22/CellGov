//! The SLB of a physical SPU without a kernel: its entries after each
//! store, and the invalidates that it refuses.

use cellgov_ps3_abi::hw::ppu_supervisor::SLB_VALID;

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
        // An entry with V 0 matches no invalidate.
        slb.store(SlbRegister::InvalidateAll, 0);
        let checked = slb.check_store(SlbRegister::InvalidateEntry, value);
        assert_eq!(checked, Ok(()), "{vsid:#x} {value:#x}");
    }
}
