//! Hypercall 11 for a bitmap in a region that `allocate_memory` created.

use super::*;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::interrupt::pause::PausedThreadState;
use crate::group::interrupt::raise::{raise, RaiseState};
use crate::group::interrupt::InterruptGroupState;
use crate::group::memory::region::MemoryRegion;
use crate::group::memory::storage::{allocated_storage, ALLOCATED_STORAGE_BASE};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::ALLOCATE_MEMORY;
use cellgov_time::GuestTicks;

/// The kernel's second boot region in the console capture
/// `lv2_repository_boot_nodes`: 0xA0000 bytes in 64 KB pages.
const REGION: MemoryRegion = MemoryRegion {
    lpar_address: 0x0000_5000_0030_0000,
    size: 0xA_0000,
    page_size_exp: 16,
    unit_id: 1,
    counter: 3,
};

/// The kernel's first boot region in the same capture: 0x790_0000 bytes in
/// 1 MB pages.
const LARGE_PAGES: MemoryRegion = MemoryRegion {
    lpar_address: 0x0000_6c00_1000_0000,
    size: 0x790_0000,
    page_size_exp: 20,
    unit_id: 1,
    counter: 2,
};

/// A region that starts at the same address as [`REGION`] and is larger
/// than the storage.
const UNSTORED: MemoryRegion = MemoryRegion {
    size: 0x1000_0000,
    ..REGION
};

/// The offset of the bitmap, in the second page of [`REGION`].
const OFFSET: u64 = 0x1_0040;

/// Plug 70 is bit 63 - 6 of doubleword 1 (`plug_status_bit`).
const PLUG: u8 = 70;
const PLUG_BIT: u64 = 0x0200_0000_0000_0000;

fn key() -> IrqStateBitmapKey {
    IrqStateBitmapKey {
        ppe_id: 1,
        thread: 1,
    }
}

/// The call of thread 1 for its own bitmap at `offset` of [`REGION`].
fn request(offset: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..3].copy_from_slice(&[1, 1, REGION.lpar_address + offset]);
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONFIGURE_IRQ_STATE_BITMAP,
        inputs,
        pc: 0,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

fn holding(region: MemoryRegion) -> MemoryState {
    let mut regions = MemoryState::default();
    regions.create(region);
    regions
}

fn storage() -> GuestMemory {
    GuestMemory::from_regions(vec![allocated_storage()]).expect("the allocated storage")
}

/// Thread 1's shadow with [`PLUG_BIT`] in doubleword 1.
fn shadowed() -> IrqStateBitmapState {
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.write_shadow(StatusShadowWrite {
        key: key(),
        index: 1,
        value: PLUG_BIT,
    });
    bitmaps
}

fn configure(r: &HypercallRequest, regions: &MemoryState) -> HypercallDisposition {
    configure_bitmap(r, Some("4.93"), &shadowed(), regions, &storage())
}

fn written(address: u64, bytes: Vec<u8>) -> Effect {
    Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(address), bytes.len() as u64).expect("a range"),
        bytes: WritePayload::new(bytes),
        source: UnitId::new(1),
        source_time: GuestTicks::ZERO,
    }
}

#[test]
fn a_bitmap_in_an_allocated_region_registers_with_its_real_address() {
    // The second offset ends at the end of the region: lv1 refuses only a
    // bitmap past that end [OFW-4.93 lv1 a:0x2EA6A8-0x2EA6BC]. The third
    // bitmap crosses a 64 KB boundary inside one 1 MB page.
    for (region, offset) in [
        (REGION, OFFSET),
        (REGION, REGION.size - IRQ_STATE_BITMAP_BYTES),
        (LARGE_PAGES, 0x1_0000 - 8),
    ] {
        let regions = holding(region);
        let base = regions.storage_of(&region).expect("the region's storage");
        let mut r = request(0);
        r.inputs[2] = region.lpar_address + offset;
        let mut shadow = vec![0; 32];
        shadow[8..16].copy_from_slice(&PLUG_BIT.to_be_bytes());
        let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
        expected.effects.push(written(base + offset, shadow));
        expected.push_change(InterruptChange::BitmapRegistered(
            IrqStateBitmapRegistration {
                key: key(),
                lpar_address: region.lpar_address + offset,
            },
        ));
        expected.push_change(InterruptChange::BitmapStored(IrqStateBitmapStorage {
            key: key(),
            real_address: base + offset,
        }));
        assert_eq!(
            configure(&r, &regions),
            HypercallDisposition::Answered(expected),
            "{offset:#x}"
        );
    }
}

#[test]
fn a_bitmap_that_passes_the_end_of_an_allocated_region_gets_lv1s_r3() {
    // The lookup finds no region at or past the end
    // [OFW-4.93 lv1 a:0x2CE798-0x2CE7A8], and the handler compares the
    // bitmap's end with the region's end [OFW-4.93 lv1 a:0x2EA6A8-0x2EA6BC].
    for (offset, r3) in [
        (REGION.size - 56, 0x0000_0004_FFFF_FFF8),
        (REGION.size - 8, 0x0000_0004_FFFF_FFF8),
        (REGION.size, 0x0000_0004_FFFF_FFFA),
    ] {
        assert_eq!(
            configure(&request(offset), &holding(REGION)),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
            "{offset:#x}"
        );
    }
}

#[test]
fn a_bitmap_whose_storage_cellgov_cannot_give_is_a_refusal() {
    // lv1's translation gives the real address of one byte
    // [OFW-4.93 lv1 a:0x2DE268-0x2DE298].
    let across = "an interrupt state bitmap across two pages of an allocated region, of which lv1 \
                  translates the first only";
    for (offset, region, what) in [
        (0x1_0000 - 56, REGION, across),
        (0x1_0000 - 8, REGION, across),
        (
            OFFSET,
            UNSTORED,
            "an interrupt state bitmap in an allocated region that has no storage",
        ),
    ] {
        let r = request(offset);
        assert_eq!(
            configure(&r, &holding(region)),
            refuse(&r, what),
            "{offset:#x}"
        );
    }
}

#[test]
fn a_raise_writes_the_status_doubleword_in_the_storage_of_the_region() {
    let regions = holding(REGION);
    let HypercallDisposition::Answered(answer) = configure(&request(OFFSET), &regions) else {
        panic!("an answer");
    };
    let state = InterruptGroupState::default().after(&answer.changes);
    let mut raised = HypercallAnswer::lv1_status(0, []);
    raise(
        (&request(OFFSET)).into(),
        &RaiseState {
            bitmaps: state.bitmaps(),
            ports: &EventReceivePortState::default(),
            paused: &PausedThreadState::default(),
            storage: &storage(),
        },
        key(),
        PLUG,
        &mut raised,
    )
    .expect("the raise");
    let base = regions.storage_of(&REGION).expect("the region's storage");
    assert_eq!(
        raised.effects,
        vec![written(base + OFFSET + 8, PLUG_BIT.to_be_bytes().to_vec())]
    );
}

#[test]
fn the_hypervisor_registers_a_bitmap_in_the_region_that_its_own_allocation_gave() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let mut allocate = request(0);
    allocate.number = ALLOCATE_MEMORY;
    allocate.inputs = [REGION.size, 16, 0, 0, 0, 0, 0, 0];
    let HypercallDisposition::Answered(answer) = hv.dispatch_with(&allocate, &storage()) else {
        panic!("the allocation is a refusal");
    };
    let region = answer.outputs().expect("r4 to r10")[0];
    let mut call = request(0);
    call.inputs[2] = region + OFFSET;
    let disposition = hv.dispatch_with(&call, &storage());
    assert!(
        matches!(&disposition, HypercallDisposition::Answered(answer) if answer.r3 == 0),
        "{disposition:?}"
    );
    let bitmaps = hv.irq_state_bitmaps();
    assert_eq!(bitmaps.bitmaps().get(&key()), Some(&(region + OFFSET)));
    assert_eq!(bitmaps.bitmap(key()), Some(ALLOCATED_STORAGE_BASE + OFFSET));
}

#[test]
fn a_real_mode_registration_drops_the_real_address_of_the_earlier_bitmap() {
    let real_mode = IrqStateBitmapRegistration {
        key: key(),
        lpar_address: 0x0036_93c0,
    };
    let mut once = IrqStateBitmapState::default();
    once.register(real_mode);
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.store(IrqStateBitmapStorage {
        key: key(),
        real_address: 0x1200_0040,
    });
    bitmaps.register(real_mode);
    assert_eq!(bitmaps, once);
    assert_eq!(bitmaps.bitmap(key()), Some(0x0036_93c0));
}
