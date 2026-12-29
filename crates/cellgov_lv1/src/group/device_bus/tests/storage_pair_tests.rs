use super::super::registration::{STORAGE_PAIR_BLOCK_SOURCE, STORAGE_PAIR_SOURCE};
use super::super::{DeviceBusChange, DeviceBusState};
use super::*;
use cellgov_mem::lanes::{self, contribution, LaneIndex};

const DRIVE: u64 = 2;
const DISK: u64 = 3;

fn region(device: u64, address: u64, size: u64, page_shift: u64) -> DmaRegion {
    DmaRegion {
        bus: STORAGE_BUS,
        device,
        address,
        size,
        page_shift,
    }
}

/// The device, the address of the first region and that of the second one,
/// of each region of `pairs`.
fn addresses(pairs: &StoragePairs) -> Vec<(u64, u64, u64)> {
    (pairs.pairs())
        .map(|pair| (pair.device, pair.address, pair.second.address))
        .collect()
}

#[test]
fn the_second_regions_of_two_devices_share_one_range() {
    let mut pairs = StoragePairs::default();
    let disk = region(DISK, 0xC000_0000, 0x1_0000, 16);
    let drive = region(DRIVE, 0xC000_0000, 0x2_0000, 16);
    let later = region(DISK, 0xC001_0000, 0x1_0000, 16);
    let other_shift = region(DISK, 0xD000_0000, 0x1000, 12);
    let bus_1 = DmaRegion { bus: 1, ..disk };
    for first in [&disk, &drive, &bus_1, &later, &other_shift] {
        pairs.add(first);
    }
    let expected = [
        (DRIVE, 0xC000_0000, 0xC002_0000),
        (DISK, 0xC000_0000, 0xC000_0000),
        (DISK, 0xC001_0000, 0xC001_0000),
        (DISK, 0xD000_0000, 0xD000_0000),
    ];
    assert_eq!(addresses(&pairs), expected);
    // The block of the first region has 128 times its size.
    let blocks: Vec<_> = (pairs.blocks().iter())
        .map(|block| (block.address, block.page_shift, block.size))
        .collect();
    assert_eq!(
        blocks,
        [(0xC000_0000, 16, 0x80_0000), (0xD000_0000, 12, 0x8_0000)]
    );
    assert_eq!(pairs.address_of_next(0x1_0000, 16), Ok(Some(0xC004_0000)));

    pairs.keep(&BTreeSet::from([drive]));
    assert_eq!(addresses(&pairs), [(DRIVE, 0xC000_0000, 0xC002_0000)]);
    assert_eq!(pairs.blocks().len(), 1);
    // The search tries no place before the first region of a block.
    assert_eq!(pairs.address_of_next(0x1_0000, 16), Ok(Some(0xC004_0000)));
}

#[test]
fn a_freed_or_closed_storage_region_leaves_no_second_region() {
    let disk = region(DISK, 0xC000_0000, 0x1_0000, 16);
    let drive = region(DRIVE, 0xC000_0000, 0x1_0000, 16);
    let holding = |regions: &[DmaRegion]| {
        let mut state = DeviceBusState::default();
        for &region in regions {
            state.apply(DeviceBusChange::DmaRegionAllocated(region));
        }
        state
    };
    let closed = DeviceBusChange::Closed(super::super::OpenDevice {
        bus: STORAGE_BUS,
        device: DISK,
    });
    for change in [DeviceBusChange::DmaRegionFreed(disk), closed] {
        let mut state = holding(&[drive, disk]);
        state.apply(change.clone());
        assert_eq!(state, holding(&[drive]), "{change:?}");
    }
}

#[test]
fn storage_pair_sync_term_lane_vector_golden() {
    let mut state = DeviceBusState::default();
    let regions = [
        region(DISK, 0xC000_0000, 0x1_0000, 16),
        region(DRIVE, 0xC000_0000, 0x1_0000, 16),
    ];
    let mut others = 0u128;
    for region in regions {
        state.apply(DeviceBusChange::DmaRegionAllocated(region));
    }
    for (index, region) in (0u64..).zip(state.dma_regions()) {
        others = others.wrapping_add(lanes::value_term(177, index, &region));
    }
    for (index, block) in (0u64..).zip(state.dma_blocks()) {
        others = others.wrapping_add(lanes::value_term(188, index, &block));
    }
    let lane = |source, object, field, value| {
        contribution(LaneIndex::new(source, object, field, 0), value)
    };
    assert_eq!((STORAGE_PAIR_SOURCE, STORAGE_PAIR_BLOCK_SOURCE), (189, 190));
    let sum = [
        lane(189, 0, 0, 1),
        lane(189, 0, 1, DRIVE),
        lane(189, 0, 2, 0xC000_0000),
        lane(189, 0, 3, 0xC001_0000),
        lane(189, 1, 0, 1),
        lane(189, 1, 1, DISK),
        lane(189, 1, 2, 0xC000_0000),
        lane(189, 1, 3, 0xC000_0000),
        lane(190, 0, 0, 1),
        lane(190, 0, 1, STORAGE_BUS),
        lane(190, 0, 2, 0),
        lane(190, 0, 3, 0xC000_0000),
        lane(190, 0, 4, 16),
        lane(190, 0, 5, 0x80_0000),
    ]
    .into_iter()
    .fold(others, u128::wrapping_add);
    assert_eq!(state.sync_term(), sum);
}
