//! `destruct_logical_spe` while a device owns a byte of a page table.

use super::tests::{held, request};
use super::*;
use crate::group::memory::page_table::{page_table_storage, PAGE_TABLE_STORAGE_BASE};
use crate::group::spe::{id_checks, shadow_storage, EnabledSpe};
use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, OwnedBytes, RegisterStore, RegisterWord,
};

/// The real address of the device's one register word.
const FILE: u64 = 0x240_0381_0010;

fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 8)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

#[test]
fn a_destruct_of_an_idle_or_enabled_spe_is_refused_whole_at_an_owned_table_byte() {
    let addr = PAGE_TABLE_STORAGE_BASE + 6 * 16;
    let mut storage =
        GuestMemory::from_regions(vec![page_table_storage(), shadow_storage()]).expect("storage");
    storage
        .declare_unmodelled(FILE - 0x10, 0x1000)
        .expect("span");
    let word = RegisterWord::known(u32::try_from(addr).expect("a word"));
    storage
        .declare_registers(&[(FILE, word)], refuse_stores)
        .expect("registers");
    storage
        .declare_register_owner(FILE, at_word)
        .expect("owner");
    let id = id_checks::type_0_calls()[2].id;
    for enabled in [false, true] {
        let mut hv = held();
        id_checks::hold_type_0_spes(&mut hv);
        if enabled {
            hv.apply_change_unchecked(SpeChange::Enabled(EnabledSpe { spe: id, spu: 2 }).into());
        }
        let before = hv.groups().clone();
        let r = request(id);
        assert_eq!(
            hv.dispatch_with(&r, &storage),
            HypercallDisposition::Refused(HypercallRefusal::DeviceOwnedByte {
                number: r.number,
                unit: r.unit,
                pc: r.pc,
                what: "an SPE destruct call's page table search",
                addr,
                owner: FILE,
                owners: 1,
            }),
            "enabled {enabled}"
        );
        assert_eq!(hv.groups(), &before, "enabled {enabled}");
    }
}
