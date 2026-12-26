//! The MMIO unmap and the device close while a device owns bytes of a page
//! table.

use super::super::mmio_unmap::unmap_mmio;
use super::*;
use crate::answer::HypercallRefusal;
use crate::group::device_bus::MmioMapping;
use crate::group::memory::page_table::PAGE_TABLE_STORAGE_BASE;
use crate::{page_table_storage, AddressSpace, AddressSpaceChange};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, DmaView, GuestAddr, OwnedBytes, RegisterStore, RegisterWord};
use cellgov_ps3_abi::lv1::call::UNMAP_DEVICE_MMIO_REGION;
use cellgov_ps3_abi::lv1::device_bus::{mmio_real_address, MmioRealAddress, GAME_OS_MMIO_MAPPINGS};
use cellgov_time::GuestTicks;

/// The real address of the owning device's one register word.
const FILE: u64 = 0x240_0381_0010;

/// The first byte that the device owns, in entry 6 of the table.
const OWNED: u64 = PAGE_TABLE_STORAGE_BASE + 6 * 16 + 8;

fn call(number: u64, registers: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..registers.len()].copy_from_slice(registers);
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: 0,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

/// The kernel's address space with a 256 KB page table, whose storage
/// starts at [`PAGE_TABLE_STORAGE_BASE`].
fn spaces() -> AddressSpaceState {
    let mut spaces = AddressSpaceState::default();
    spaces.apply(AddressSpaceChange::Constructed(AddressSpace {
        vas_id: 2,
        htab_size_exp: 18,
        page_size_count: 2,
        page_shifts: 0x1014_0000_0000_0000,
        mapping: None,
    }));
    assert_eq!(spaces.table_real(2), Some(PAGE_TABLE_STORAGE_BASE));
    spaces
}

fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 8)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// The table storage with a valid entry that maps the real address `real`.
fn mapped_storage(real: u64) -> GuestMemory {
    let mut storage = GuestMemory::from_regions(vec![page_table_storage()]).expect("storage");
    let mut entry = 0x1_0001u64.to_be_bytes().to_vec();
    entry.extend_from_slice(&(real | 0x2C).to_be_bytes());
    let at = GuestAddr::new(PAGE_TABLE_STORAGE_BASE + 0x89 * 16);
    storage
        .apply_commit(ByteRange::new(at, 16).expect("range"), &entry)
        .expect("write");
    storage
}

/// [`mapped_storage`] with a device that owns [`OWNED`] in another entry.
fn owned_storage(real: u64) -> GuestMemory {
    let mut storage = mapped_storage(real);
    storage
        .declare_unmodelled(FILE - 0x10, 0x1000)
        .expect("span");
    let word = RegisterWord::known(u32::try_from(OWNED).expect("a word"));
    storage
        .declare_registers(&[(FILE, word)], refuse_stores)
        .expect("registers");
    storage
        .declare_register_owner(FILE, at_word)
        .expect("owner");
    storage
}

/// The mapping of the kernel's first boot call, and the real address of
/// its region.
fn kernel_mapping() -> (MmioMapping, u64) {
    let row = GAME_OS_MMIO_MAPPINGS[0];
    let mapping = MmioMapping {
        bus: row.bus,
        device: row.device,
        bus_address: row.bus_address,
        size: row.size,
        lpar_address: row.lpar_address,
        page_shift: row.page_shift,
    };
    let real = mmio_real_address("4.93", mapping.bus, mapping.device, mapping.bus_address);
    let MmioRealAddress::Real(real) = real else {
        panic!("the region's real address");
    };
    (mapping, real)
}

#[test]
fn an_owned_byte_of_a_table_makes_the_mmio_unmap_and_the_close_refusals() {
    let (mapping, real) = kernel_mapping();
    let mut state = DeviceBusState::default();
    state.apply(DeviceBusChange::Opened(OpenDevice {
        bus: mapping.bus,
        device: mapping.device,
    }));
    state.apply(DeviceBusChange::MmioRegionMapped(mapping));

    let spaces = spaces();
    let unmap = call(
        UNMAP_DEVICE_MMIO_REGION,
        &[mapping.bus, mapping.device, mapping.lpar_address],
    );
    let close = call(CLOSE_DEVICE, &[mapping.bus, mapping.device]);
    let answers = |storage: &GuestMemory| {
        [
            unmap_mmio(&unmap, Some("4.93"), &state, &spaces, storage),
            close_device(&close, Some("4.93"), &state, &spaces, storage),
        ]
    };
    let refused = |request: &HypercallRequest, what| {
        HypercallDisposition::Refused(HypercallRefusal::DeviceOwnedByte {
            number: request.number,
            unit: request.unit,
            pc: request.pc,
            what,
            addr: OWNED,
            owner: FILE,
            owners: 1,
        })
    };
    assert_eq!(
        answers(&owned_storage(real)),
        [
            refused(
                &unmap,
                "an unmap_device_mmio_region call's page table search"
            ),
            refused(&close, "a close_device call's page table search"),
        ]
    );

    // A table with no storage holds no entry.
    for disposition in answers(&GuestMemory::new(0)) {
        assert!(
            matches!(&disposition, HypercallDisposition::Answered(answer) if answer.r3 == 0),
            "{disposition:?}"
        );
    }
}
