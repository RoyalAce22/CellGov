use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

const DEVICE_1: OpenDevice = OpenDevice { bus: 1, device: 1 };
const DEVICE_2: OpenDevice = OpenDevice { bus: 1, device: 2 };

fn region(device: OpenDevice, address: u64, size: u64, page_shift: u64) -> DmaRegion {
    DmaRegion {
        bus: device.bus,
        device: device.device,
        address,
        size,
        page_shift,
    }
}

fn holding(regions: &[DmaRegion]) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for &region in regions {
        state.apply(DeviceBusChange::DmaRegionAllocated(region));
    }
    state
}

/// The term of `state`, which holds only regions and their blocks,
/// without the terms of the regions.
fn block_term(state: &DeviceBusState) -> u128 {
    (0u64..)
        .zip(state.dma_regions())
        .fold(state.sync_term(), |sum, (index, region)| {
            sum.wrapping_sub(lanes::value_term(DMA_REGION_SOURCE, index, &region))
        })
}

#[test]
fn dma_block_sync_term_lane_vector_golden() {
    // Device 1's block at 0xC000_0000 goes away and a later region makes it
    // again, so it follows the block at 0xD000_0000.
    let first = region(DEVICE_1, 0xC000_0000, 0x4_0000, 16);
    let mut state = holding(&[
        region(DEVICE_2, 0xC000_0000, 0x3_0000, 16),
        first,
        region(DEVICE_1, 0xD000_0000, 0x80_0000, 20),
    ]);
    state.apply(DeviceBusChange::DmaRegionFreed(first));
    state.apply(DeviceBusChange::DmaRegionAllocated(region(
        DEVICE_1,
        0xC000_0000,
        0x1_0000,
        12,
    )));
    let lane = |object, field, value| contribution(LaneIndex::new(188, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 1, 1),
        lane(0, 2, 1),
        lane(0, 3, 0xD000_0000),
        lane(0, 4, 20),
        lane(0, 5, 0x1000_0000),
        lane(1, 0, 1),
        lane(1, 1, 1),
        lane(1, 2, 1),
        lane(1, 3, 0xC000_0000),
        lane(1, 4, 12),
        lane(1, 5, 0x80_0000),
        lane(2, 0, 1),
        lane(2, 1, 1),
        lane(2, 2, 2),
        lane(2, 3, 0xC000_0000),
        lane(2, 4, 16),
        lane(2, 5, 0x200_0000),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    assert_eq!(block_term(&state), sum);
}

#[test]
fn two_histories_have_one_term_exactly_when_they_leave_lv1_in_one_state() {
    // A block keeps its size and its place in the list of its own device,
    // and does not keep the size of its first region. For devices 1 and 2
    // the size is 128 times the rounded size of the first region, at most
    // 256 MB [OFW-4.93 lv1 a:0x22A460-0x22A4C4].
    //
    // A row: a name, the regions that each history allocates, how many of
    // the first ones it then frees, and whether lv1's states are the same.
    let low = region(DEVICE_1, 0xC000_0000, 0x4_0000, 16);
    let high = region(DEVICE_1, 0xD000_0000, 0x4_0000, 16);
    let other = region(DEVICE_2, 0xC000_0000, 0x4_0000, 16);
    let head = |size| region(DEVICE_1, 0xC000_0000, size, 16);
    let later = region(DEVICE_1, 0xC080_0000, 0x80_0000, 16);
    let cases = [
        (
            "the order of one device's blocks",
            [vec![low, high, other], vec![high, low, other]],
            0,
            false,
        ),
        (
            "the order of two devices' blocks",
            [vec![low, high, other], vec![low, other, high]],
            0,
            true,
        ),
        (
            "two freed first regions that made one block size, 256 MB",
            [vec![head(0x20_0000), later], vec![head(0x40_0000), later]],
            1,
            true,
        ),
        (
            "two freed first regions that made two block sizes, 32 MB and 64 MB",
            [vec![head(0x4_0000), later], vec![head(0x8_0000), later]],
            1,
            false,
        ),
    ];
    for (name, histories, freed, same) in cases {
        let [one, two] = histories.map(|regions| {
            let mut state = holding(&regions);
            for &region in &regions[..freed] {
                state.apply(DeviceBusChange::DmaRegionFreed(region));
            }
            state
        });
        assert!(one.dma_regions().eq(two.dma_regions()), "{name}");
        assert_eq!(one == two, same, "{name}");
        assert_eq!(one.sync_term() == two.sync_term(), same, "{name}");
    }
}

#[test]
fn a_block_keeps_its_size_until_its_last_region_leaves() {
    // A free that leaves an entry in a block keeps the block's size
    // [OFW-4.93 lv1 a:0x22AB28-0x22AB88], and a free that leaves no entry
    // unlinks the block [OFW-4.93 lv1 a:0x22ABBC-0x22AC14].
    let head = region(DEVICE_1, 0xC000_0000, 0x4_0000, 16);
    let later = region(DEVICE_1, 0xC008_0000, 0x8_0000, 16);
    let made = DmaBlock {
        bus: 1,
        device: 1,
        address: 0xC000_0000,
        page_shift: 16,
        size: 0x200_0000,
    };
    let mut state = holding(&[head, later]);
    assert_eq!(state.dma_blocks().collect::<Vec<_>>(), [made]);
    state.apply(DeviceBusChange::DmaRegionFreed(head));
    assert_eq!(state.dma_blocks().collect::<Vec<_>>(), [made]);
    let mut closed = state.clone();
    closed.apply(DeviceBusChange::Closed(DEVICE_1));
    state.apply(DeviceBusChange::DmaRegionFreed(later));
    for emptied in [state, closed] {
        assert_eq!(emptied, DeviceBusState::default());
        assert_eq!(emptied.sync_term(), 0);
    }
}
