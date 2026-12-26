use super::*;
use crate::answer::HypercallRefusal;
use crate::group::device_bus::{DeviceBusChange, DmaMapping, OpenDevice};
use crate::{answered_numbers, Hypervisor};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, DmaWindow, DmaWindowChange, GuestAddr, PageSize, Region};
use cellgov_ps3_abi::lv1::call::{
    ALLOCATE_DEVICE_DMA_REGION, CLOSE_DEVICE, MAP_DEVICE_DMA_REGION, OPEN_DEVICE,
};
use cellgov_ps3_abi::lv1::device_bus::{
    GAME_OS_DMA_MAPPINGS, GAME_OS_DMA_MAP_FLAGS, GAME_OS_DMA_REGIONS,
};
use cellgov_ps3_abi::lv1::network::{
    RX_DMA_START_BUS_RANGE_R3, RX_DMA_START_NO_BUS_R3, RX_DMA_START_NO_DEVICE_R3,
};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's call
/// [OFW-4.93 lv2_kernel a:0x80000000000A5AA8].
const KERNEL_SC: u64 = 0x8000_0000_000A_5AA8;

/// The mapping that the console's lv1 made for the network device, from
/// the capture `lv1_device_dma_map`.
const MAPPING: DmaMapping = {
    let row = GAME_OS_DMA_MAPPINGS[0];
    DmaMapping {
        bus: row.bus,
        device: row.device,
        bus_address: row.bus_address,
        lpar_address: row.lpar_address,
        length: row.length,
    }
};

/// A synthetic descriptor in [`MAPPING`]. No source gives the address of
/// the kernel's own descriptor.
const DESCRIPTOR: u64 = MAPPING.bus_address + 0x4_0000;

fn request(bus: u64, device: u64, descriptor: u64, r6: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..4].copy_from_slice(&[bus, device, descriptor, r6]);
    HypercallRequest {
        unit: UnitId::new(0),
        number: NET_START_RX_DMA,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(40_000),
        time_base: 0,
    }
}

/// The network device open with [`MAPPING`].
fn mapped() -> DeviceBusState {
    let mut devices = DeviceBusState::default();
    devices.apply(DeviceBusChange::Opened(NETWORK_DEVICE));
    devices.apply(DeviceBusChange::DmaRegionMapped(MAPPING));
    devices
}

/// A storage that holds [`MAPPING`] with `status` in the status word of
/// the descriptor at each bus address of `descriptors`.
fn storage_with(descriptors: &[u64], status: u32) -> GuestMemory {
    let region = Region::new(
        MAPPING.lpar_address,
        MAPPING.length as usize,
        "partition",
        PageSize::Page64K,
    );
    let mut storage = GuestMemory::from_regions(vec![region]).expect("one region");
    storage
        .apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
            bus: MAPPING.bus,
            device: MAPPING.device,
            bus_address: MAPPING.bus_address,
            real: MAPPING.lpar_address,
            length: MAPPING.length,
        }))
        .expect("a window with no register file");
    for descriptor in descriptors {
        let real = MAPPING.lpar_address + (descriptor - MAPPING.bus_address) + 12;
        let word = ByteRange::new(GuestAddr::new(real), 4).expect("a word");
        storage
            .apply_commit(word, &status.to_be_bytes())
            .expect("a word in the region");
    }
    storage
}

/// The storage with a device-owned descriptor at the first, the last and
/// the [`DESCRIPTOR`] address of [`MAPPING`].
fn owned() -> GuestMemory {
    let last = MAPPING.bus_address + MAPPING.length - 32;
    storage_with(&[MAPPING.bus_address, DESCRIPTOR, last], 0xA000_0000)
}

fn running() -> NetworkState {
    let mut network = NetworkState::default();
    network.apply(NetworkChange::RxDmaStarted(DESCRIPTOR as u32));
    network
}

fn start(
    r: &HypercallRequest,
    devices: &DeviceBusState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    start_rx_dma(r, Some("4.93"), devices, &NetworkState::default(), storage)
}

fn answered(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7]))
}

fn started(descriptor: u32) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.push_change(NetworkChange::RxDmaStarted(descriptor));
    HypercallDisposition::Answered(answer)
}

fn refused(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: NET_START_RX_DMA,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// [OFW-4.93 lv1 a:0x242B24] stores only the low word of r5 in the
/// controller's register.
#[test]
fn a_start_in_the_device_mapping_gets_0_and_keeps_the_low_word_of_r5() {
    let first = MAPPING.bus_address;
    let last = first + MAPPING.length - 32;
    let cases = [
        (first, first),
        (DESCRIPTOR, DESCRIPTOR),
        (last, last),
        ((1 << 32) | DESCRIPTOR, DESCRIPTOR),
    ];
    assert_eq!(cases.len(), 4);
    for (r5, descriptor) in cases {
        assert_eq!(
            start(&request(1, 0, r5, 0), &mapped(), &owned()),
            started(descriptor as u32),
            "r5 {r5:#x}"
        );
    }
}

/// [OFW-4.93 lv2_kernel a:0x80000000000A59C4-0x80000000000A5A48] stores the high nibble 10.
#[test]
fn a_descriptor_that_is_unaligned_unmapped_or_not_device_owned_is_a_refusal() {
    let end = MAPPING.bus_address + MAPPING.length;
    let mut other_device = DeviceBusState::default();
    other_device.apply(DeviceBusChange::Opened(NETWORK_DEVICE));
    other_device.apply(DeviceBusChange::DmaRegionMapped(DmaMapping {
        device: 1,
        ..MAPPING
    }));
    let mut half = DeviceBusState::default();
    half.apply(DeviceBusChange::Opened(NETWORK_DEVICE));
    half.apply(DeviceBusChange::DmaRegionMapped(DmaMapping {
        length: 16,
        ..MAPPING
    }));
    let cases = [
        ("16 past", DESCRIPTOR + 16, mapped(), UNALIGNED_DESCRIPTOR),
        ("1 past", DESCRIPTOR + 1, mapped(), UNALIGNED_DESCRIPTOR),
        ("null", 0, mapped(), UNMAPPED_DESCRIPTOR),
        (
            "below",
            MAPPING.bus_address - 32,
            mapped(),
            UNMAPPED_DESCRIPTOR,
        ),
        ("end", end, mapped(), UNMAPPED_DESCRIPTOR),
        (
            "device 1",
            DESCRIPTOR,
            other_device.clone(),
            UNMAPPED_DESCRIPTOR,
        ),
        ("half", MAPPING.bus_address, half, UNMAPPED_DESCRIPTOR),
    ];
    assert_eq!(cases.len(), 7);
    for (case, r5, devices, what) in cases {
        let call = request(1, 0, r5, 0);
        assert_eq!(
            start(&call, &devices, &owned()),
            refused(&call, what.what),
            "{case}"
        );
    }
    let storages = [
        ("no window", GuestMemory::new(0)),
        ("status 0", storage_with(&[], 0)),
        ("nibble 9", storage_with(&[DESCRIPTOR], 0x9FFF_FFFF)),
        ("nibble 11", storage_with(&[DESCRIPTOR], 0xB000_0000)),
        ("next owned", storage_with(&[DESCRIPTOR + 32], 0xA000_0000)),
    ];
    assert_eq!(storages.len(), 5);
    for (case, storage) in storages {
        let call = request(1, 0, DESCRIPTOR, 0);
        assert_eq!(
            start(&call, &mapped(), &storage),
            refused(&call, UNOWNED_DESCRIPTOR.what),
            "{case}"
        );
    }
}

/// [OFW-4.93 lv1 a:0x308864-0x308878] checks the bus and the device before
/// the state word at [OFW-4.93 lv1 a:0x3088BC].
#[test]
fn each_failed_device_check_gets_its_marked_status_before_the_open_check() {
    let cases = [
        (5, 0, RX_DMA_START_BUS_RANGE_R3),
        ((1 << 32) | 1, 0, RX_DMA_START_BUS_RANGE_R3),
        (0, 0, RX_DMA_START_NO_BUS_R3),
        (4, 0, RX_DMA_START_NO_BUS_R3),
        (1, 1, RX_DMA_START_NO_DEVICE_R3),
        (1, 1 << 32, RX_DMA_START_NO_DEVICE_R3),
    ];
    assert_eq!(cases.len(), 6);
    for devices in [DeviceBusState::default(), mapped()] {
        for (bus, device, r3) in cases {
            assert_eq!(
                start(&request(bus, device, DESCRIPTOR, 1), &devices, &owned()),
                answered(r3),
                "bus {bus:#x} device {device:#x}"
            );
        }
    }
}

/// The handler checks r6 [OFW-4.93 lv1 a:0x308994-0x308998] before the
/// start function tests the running DMA [OFW-4.93 lv1 a:0x2429E4-0x242A0C].
#[test]
fn an_r6_other_than_0_then_a_running_dma_fails_the_call_before_the_descriptor() {
    let idle = NetworkState::default();
    let cases = [
        (DESCRIPTOR, 1, &idle, RX_DMA_START_R6_R3),
        (DESCRIPTOR, 1 << 32, &idle, RX_DMA_START_R6_R3),
        (DESCRIPTOR, 1, &running(), RX_DMA_START_R6_R3),
        (DESCRIPTOR, 0, &running(), RX_DMA_START_BUSY_R3),
        (DESCRIPTOR + 32, 0, &running(), RX_DMA_START_BUSY_R3),
        (1, 0, &running(), RX_DMA_START_BUSY_R3),
        (0, 0, &running(), RX_DMA_START_BUSY_R3),
    ];
    assert_eq!(cases.len(), 7);
    let storage = GuestMemory::new(0);
    for (r5, r6, network, r3) in cases {
        let call = request(1, 0, r5, r6);
        assert_eq!(
            start_rx_dma(&call, Some("4.93"), &mapped(), network, &storage),
            answered(r3),
            "r5 {r5:#x} r6 {r6:#x}"
        );
    }
}

/// The state word check [OFW-4.93 lv1 a:0x3088BC-0x3088C4] comes before
/// the r6 check [OFW-4.93 lv1 a:0x308994].
#[test]
fn a_call_before_the_partition_opened_the_network_device_is_a_refusal() {
    let mut other = DeviceBusState::default();
    other.apply(DeviceBusChange::Opened(OpenDevice { bus: 1, device: 1 }));
    for devices in [DeviceBusState::default(), other] {
        for r6 in [0, 1] {
            let call = request(1, 0, DESCRIPTOR, r6);
            assert_eq!(
                start(&call, &devices, &owned()),
                refused(&call, DEVICE_NOT_OPEN.what)
            );
        }
    }
}

#[test]
fn a_call_at_a_firmware_whose_handler_is_not_read_is_a_refusal_before_any_check() {
    for firmware in [None, Some("3.70"), Some("4.92")] {
        for bus in [1, 5] {
            let call = request(bus, 0, DESCRIPTOR, 0);
            assert_eq!(
                start_rx_dma(
                    &call,
                    firmware,
                    &mapped(),
                    &NetworkState::default(),
                    &owned()
                ),
                refused(&call, UNREAD_FIRMWARE.what),
                "{firmware:?} bus {bus}"
            );
        }
    }
}

fn dispatch(hv: &mut Hypervisor, number: u64, registers: &[u64]) -> HypercallAnswer {
    let mut inputs = [0; 8];
    inputs[..registers.len()].copy_from_slice(registers);
    let call = HypercallRequest {
        number,
        inputs,
        ..request(1, 0, 0, 0)
    };
    match hv.dispatch_with(&call, &owned()) {
        HypercallDisposition::Answered(answer) => answer,
        HypercallDisposition::Refused(refusal) => panic!("hypercall {number}: {refusal:?}"),
    }
}

/// Opens the network device and makes the DMA region and the mapping that
/// the captures `lv1_device_dma_region` and `lv1_device_dma_map` show.
fn open_and_map(hv: &mut Hypervisor) {
    let region = GAME_OS_DMA_REGIONS[0];
    assert_eq!(dispatch(hv, OPEN_DEVICE, &[1, 0, 0]).r3, 0);
    assert_eq!(
        dispatch(
            hv,
            ALLOCATE_DEVICE_DMA_REGION,
            &[1, 0, region.size, region.page_shift, 0]
        )
        .r3,
        0
    );
    let map = [
        1,
        0,
        MAPPING.lpar_address,
        MAPPING.bus_address,
        MAPPING.length,
        GAME_OS_DMA_MAP_FLAGS,
    ];
    assert_eq!(dispatch(hv, MAP_DEVICE_DMA_REGION, &map).r3, 0);
}

/// [OFW-4.93 lv1 a:0x23E010-0x23E014] stops the DMA at the close.
/// [OFW-4.93 lv1 a:0x242880-0x242884] stores 0 in the new object's word.
#[test]
fn a_started_dma_is_busy_until_the_close_and_starts_again_after_the_reopen() {
    assert!(answered_numbers().contains(&NET_START_RX_DMA));
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    open_and_map(&mut hv);
    let start = [1, 0, DESCRIPTOR, 0];
    for round in ["first", "after the reopen"] {
        assert_eq!(hv.groups().network().rx_dma(), None, "{round}");
        let answer = dispatch(&mut hv, NET_START_RX_DMA, &start);
        assert_eq!(answer.r3, 0, "{round}");
        assert_eq!(answer.outputs(), Some([0; 7]), "{round}");
        assert_eq!(
            hv.groups().network().rx_dma(),
            Some(DESCRIPTOR as u32),
            "{round}"
        );
        let before = hv.clone();
        assert_eq!(
            dispatch(&mut hv, NET_START_RX_DMA, &start).r3,
            RX_DMA_START_BUSY_R3,
            "{round}"
        );
        assert_eq!(hv, before, "{round}");
        assert_eq!(dispatch(&mut hv, CLOSE_DEVICE, &[1, 0]).r3, 0, "{round}");
        assert_eq!(hv.groups().network().rx_dma(), None, "{round}");
        open_and_map(&mut hv);
    }
}
