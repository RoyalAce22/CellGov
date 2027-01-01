use super::super::storage::tests::Machine;
use super::*;
use crate::answer::HypercallDisposition;
use crate::{
    page_table_storage, AddressSpaceChange, DeviceBusChange, HypercallRefusal, MmioMapping,
    PAGE_TABLE_STORAGE_BASE,
};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_G, PTE_I, PTE_L, PTE_V};
use cellgov_ps3_abi::lv1::call::{
    GPU_CONTEXT_ALLOCATE, GPU_DEVICE_MAP, GPU_DEVICE_UNMAP, WRITE_HTAB_ENTRY,
};

/// The WIMG of a memory page, M.
const M: u64 = 0x10;

/// The vas id of the 4.93 kernel's address space.
const VAS_ID: u64 = 2;

/// Each device that `gpu_device_map` maps in CellGov.
const DEVICES: [u64; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// The machine with the GPU open, a context in the slots 0 and 1, each of
/// [`DEVICES`] mapped and the kernel's address space selected.
pub(super) fn machine() -> Machine {
    let mut machine = Machine::with_memory();
    let selected = AddressSpaceChange::Selected(VAS_ID);
    machine.hv.apply_change_unchecked(selected.into());
    for _ in 0..2 {
        let context = [0x5A5A_5A5A, 0x820];
        assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    }
    for device in DEVICES {
        assert_eq!(machine.call(GPU_DEVICE_MAP, &[device]), 0);
    }
    machine
}

/// The logical partition address of the region of `device`.
fn device_address(machine: &Machine, device: u64) -> u64 {
    machine.hv.groups().gpu().device_regions()[&device].lpar_address
}

/// Doubleword 0 of a valid entry whose page number is `page`.
fn doubleword0(page: u64) -> u64 {
    (page << 12) | PTE_V
}

/// Writes entry `index` for a page at `address`, with `flags` in doubleword
/// 1. The result is r3 and doubleword 1 of the entry.
pub(super) fn map(machine: &mut Machine, index: u64, address: u64, flags: u64) -> (u64, u64) {
    let registers = [0, index, doubleword0(index), address | flags];
    let r3 = machine.call(WRITE_HTAB_ENTRY, &registers);
    let words = machine.words(PAGE_TABLE_STORAGE_BASE + index * 16 + 8, 2);
    (r3, u64::from(words[0]) << 32 | u64::from(words[1]))
}

/// - [OFW-4.93 lv1 a:0x2DB9C4-0x2DB9E0] adds the page's offset.
/// - [OFW-4.93 lv1 a:0x2D3178-0x2D3190] keeps the caller's G.
/// - [OFW-4.93 lv1 a:0x2D31C8-0x2D31D4] stores I and G for a register page.
/// - [OFW-4.93 lv1 a:0x20B83C-0x20B888] gives device 2 an address with bit
///   0x100 set, which the writer keeps [OFW-4.93 lv1 a:0x2D3120-0x2D312C].
/// - [OFW-4.93 lv1 a:0x20B7F0-0x20B834] gives the offset of device 3.
/// - [OFW-4.93 lv1 a:0x20BADC-0x20BB20] gives that of device 4.
/// - [OFW-4.93 lv1 a:0x20B6E0-0x20B7C0] gives those of devices 7, 6 and 5.
#[test]
fn an_entry_in_each_region_of_the_gpu_maps_its_real_address() {
    let mut machine = machine();
    let open = machine.hv.groups().gpu().regions().expect("an open");
    let devices = DEVICES.map(|device| device_address(&machine, device));
    // Each row: the page, the caller's WIMG, and the stored doubleword 1.
    let rows = [
        (open.local_memory + 0x123_4000, 0, 0x280_8123_4000 | PTE_I),
        // In the kept area, this offset is in the reports of an empty slot.
        (open.local_memory + 0x2_0000, 0, 0x280_8002_0000 | PTE_I),
        (open.lv1_area + 0x4000, PTE_I | PTE_G, 0x1080_4000 | M),
        (open.kept_area + 0x1_1000, 0, 0x280_8FE1_1000 | PTE_I),
        (
            open.kept_area + 0x1_1000,
            PTE_G,
            0x280_8FE1_1000 | PTE_I | PTE_G,
        ),
        (
            open.register_area + 0x1000,
            0,
            0x280_00C0_1000 | PTE_I | PTE_G,
        ),
        (devices[0], 0, 0x280_8FF2_0000 | PTE_I),
        (devices[1] + 0x7000, 0, 0x280_0008_7100 | PTE_I | PTE_G),
        (devices[2], 0, 0x280_0100_0000 | PTE_I | PTE_G),
        (devices[3] + 0x1F_F000, 0, 0x280_019F_F000 | PTE_I | PTE_G),
        (devices[4], 0, 0x280_0008_A000 | PTE_I | PTE_G),
        (devices[5], 0, 0x280_0020_0000 | PTE_I | PTE_G),
        (devices[6] + 0xF000, 0, 0x280_0060_F000 | PTE_I | PTE_G),
        (devices[7], 0, 0x280_8FF1_0000 | PTE_I),
    ];
    for (index, (page, flags, stored)) in (0..).zip(rows) {
        let index = index * 8;
        assert_eq!(
            map(&mut machine, index, page, flags),
            (0, stored),
            "{page:#x}"
        );
    }
}

/// [OFW-4.93 lv1 a:0x2DB990-0x2DB9C0] refuses a page above the page size of
/// the region.
#[test]
fn a_large_page_maps_only_in_the_local_memory() {
    let mut machine = machine();
    let open = machine.hv.groups().gpu().regions().expect("an open");
    let device = device_address(&machine, 8);
    // The kernel's page shifts are 16 and 20: a large page field of 0x1000
    // names the second one.
    let large = |machine: &mut Machine, index, address: u64| {
        let doublewords = [doubleword0(index) | PTE_L, address | 0x1000];
        machine.call(
            WRITE_HTAB_ENTRY,
            &[0, index, doublewords[0], doublewords[1]],
        )
    };
    assert_eq!(large(&mut machine, 0, open.local_memory + 0x10_0000), 0);
    let entry = machine.words(PAGE_TABLE_STORAGE_BASE + 8, 2);
    assert_eq!(entry, [0x280, 0x8010_1000 | PTE_I as u32]);
    for (index, page) in [
        (8, open.kept_area),
        (16, open.register_area),
        (24, open.lv1_area),
    ] {
        // Each of these regions is smaller than 1 MB, and the page's address
        // alone finds it.
        let gpu = machine.hv.groups().gpu();
        let answer = region_page(gpu, &machine.mem, page, 20);
        assert_eq!(answer, Some(GpuRegionPage::Lv1(0x8_FFFF_FFFB)), "{index}");
        // A large page field of 0 names the page shift 16.
        let registers = [0, index, doubleword0(index) | PTE_L, page];
        let r3 = machine.call(WRITE_HTAB_ENTRY, &registers);
        assert_eq!(r3, 0x8_FFFF_FFFB, "{index}");
    }
    let gpu = machine.hv.groups().gpu();
    // The size check comes before the check of the slot: slot 2 is empty.
    for page in [device, open.kept_area + 0x2_0000] {
        assert_eq!(
            region_page(gpu, &machine.mem, page, 16),
            Some(GpuRegionPage::Lv1(0x8_FFFF_FFFB)),
            "{page:#x}"
        );
    }
}

#[test]
fn a_page_past_a_region_is_no_page_of_the_gpu() {
    let machine = machine();
    let gpu = machine.hv.groups().gpu();
    let open = gpu.regions().expect("an open");
    let ends = [
        open.local_memory + 0xFE0_0000,
        open.lv1_area + 0xC000,
        open.kept_area + 0x4_0000,
        open.register_area + 0x2_0000,
        device_address(&machine, 2) + 0x8000,
    ];
    for end in ends {
        assert_eq!(region_page(gpu, &machine.mem, end, 12), None, "{end:#x}");
        let last = region_page(gpu, &machine.mem, end - 0x1000, 12);
        assert!(matches!(last, Some(GpuRegionPage::Real(_))), "{end:#x}");
    }
}

/// The reason for which CellGov refuses an entry that maps `page`.
fn refused(machine: &mut Machine, page: u64) -> &'static str {
    let answer = machine.dispatch(WRITE_HTAB_ENTRY, &[0, 0, doubleword0(0), page]);
    let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = answer
    else {
        panic!("not refused: {answer:?}");
    };
    what.thing
}

#[test]
fn an_entry_of_a_gpu_page_whose_bytes_no_source_gives_is_refused() {
    let mut machine = machine();
    let open = machine.hv.groups().gpu().regions().expect("an open");
    // The slots 0 and 1 hold a context, and slot 2 holds none.
    for page in [open.kept_area + 0x2_0000, open.kept_area + 0x2_F000] {
        assert_eq!(
            refused(&mut machine, page),
            "a valid entry whose page lies in the reports of a GPU context slot with no context",
            "{page:#x}"
        );
    }
    machine.mem =
        cellgov_mem::GuestMemory::from_regions(vec![page_table_storage()]).expect("storage");
    assert_eq!(
        refused(&mut machine, open.lv1_area),
        "a valid entry whose page lies in a GPU region, in an address space with no GPU memory"
    );
}

#[test]
fn an_entry_of_a_page_in_an_mmio_mapping_and_a_gpu_region_is_refused() {
    let mut machine = machine();
    let open = machine.hv.groups().gpu().regions().expect("an open");
    let mapping = MmioMapping {
        bus: 1,
        device: 1,
        bus_address: 0x301_0000,
        size: 0x1_0000,
        lpar_address: open.register_area,
        page_shift: 12,
    };
    let mapped = DeviceBusChange::MmioRegionMapped(mapping);
    machine.hv.apply_change_unchecked(mapped.into());
    assert_eq!(
        refused(&mut machine, open.register_area),
        "a valid entry whose page lies in an MMIO mapping and in another region"
    );
    let past_mapping = open.register_area + mapping.size;
    assert_eq!(map(&mut machine, 0, past_mapping, 0).0, 0);
}

/// - [OFW-4.93 lv1 a:0x2DCBB4-0x2DCBC4] tears down the region.
/// - [OFW-4.93 lv1 a:0x2D3C6C-0x2D3C7C] stores doubleword 0 with V cleared.
#[test]
fn an_unmap_clears_v_in_the_entries_of_the_device_s_region_alone() {
    let mut machine = machine();
    let open = machine.hv.groups().gpu().regions().expect("an open");
    let open = open.addresses().into_iter().zip(GPU_OPEN_REGION_SIZES);
    let devices = DEVICES.map(|device| {
        let size = gpu_device_bytes(device).expect("a size");
        (Some(device), device_address(&machine, device), size)
    });
    // The first and the last page of each region, each with its device.
    let pages: Vec<(Option<u64>, u64)> = open
        .map(|(address, size)| (None, address, size))
        .chain(devices)
        .flat_map(|(device, address, size)| [(device, address), (device, address + size - 0x1000)])
        .collect();
    for (index, &(_, page)) in (0..).zip(&pages) {
        assert_eq!(map(&mut machine, index * 8, page, 0).0, 0, "{page:#x}");
    }
    let count = pages.len() as u64;
    let entries = |machine: &Machine| -> Vec<Vec<u32>> {
        (0..count)
            .map(|index| machine.words(PAGE_TABLE_STORAGE_BASE + index * 8 * 16, 4))
            .collect()
    };
    let mut expected = entries(&machine);
    for unmapped in DEVICES {
        assert_eq!(machine.call(GPU_DEVICE_UNMAP, &[unmapped]), 0);
        for (entry, &(device, _)) in expected.iter_mut().zip(&pages) {
            if device == Some(unmapped) {
                assert_eq!(entry[1] & 1, 1, "{unmapped}");
                entry[1] &= !1;
            }
        }
        assert_eq!(entries(&machine), expected, "{unmapped}");
    }
}
