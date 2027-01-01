use super::super::multicast::{self, add_multicast_address, remove_multicast_address};
use super::super::rx_dma::{self, start_rx_dma, stop_rx_dma};
use super::super::tx_dma::{self, start_tx_dma, stop_tx_dma};
use super::super::NetworkChange;
use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use crate::group::device_bus::{DeviceBusChange, DmaMapping, OpenDevice};
use crate::{answered_numbers, Hypervisor};
use cellgov_diag::Gap;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, DmaWindow, DmaWindowChange, GuestAddr, PageSize, Region};
use cellgov_ps3_abi::lv1::call::{
    ALLOCATE_DEVICE_DMA_REGION, CLOSE_DEVICE, MAP_DEVICE_DMA_REGION, NET_ADD_MULTICAST_ADDRESS,
    NET_REMOVE_MULTICAST_ADDRESS, NET_START_RX_DMA, NET_START_TX_DMA, NET_STOP_RX_DMA,
    NET_STOP_TX_DMA, OPEN_DEVICE,
};
use cellgov_ps3_abi::lv1::device_bus::{
    GAME_OS_DMA_MAPPINGS, GAME_OS_DMA_MAP_FLAGS, GAME_OS_DMA_REGIONS,
};
use cellgov_ps3_abi::lv1::network::{
    NETWORK_DMA_BUS_RANGE_R3, NETWORK_DMA_NO_BUS_R3, NETWORK_DMA_NO_DEVICE_R3,
    NETWORK_DMA_START_BUSY_R3, NETWORK_DMA_START_R6_R3,
};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's call of 189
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

/// A second synthetic descriptor in [`MAPPING`].
const NEXT: u64 = DESCRIPTOR + 32;

/// One direction's start call.
#[derive(Clone, Copy)]
struct Start {
    number: u64,
    handler: fn(
        &HypercallRequest,
        Option<&str>,
        &DeviceBusState,
        &NetworkState,
        &GuestMemory,
    ) -> HypercallDisposition,
    started: fn(u32) -> NetworkChange,
    unread_firmware: UnmodelledError,
    not_open: UnmodelledError,
}

const TX: Start = Start {
    number: NET_START_TX_DMA,
    handler: start_tx_dma,
    started: NetworkChange::TxDmaStarted,
    unread_firmware: tx_dma::START_UNREAD_FIRMWARE,
    not_open: tx_dma::START_DEVICE_NOT_OPEN,
};

const RX: Start = Start {
    number: NET_START_RX_DMA,
    handler: start_rx_dma,
    started: NetworkChange::RxDmaStarted,
    unread_firmware: rx_dma::START_UNREAD_FIRMWARE,
    not_open: rx_dma::START_DEVICE_NOT_OPEN,
};

const STARTS: [Start; 2] = [TX, RX];

/// A call that reads no storage and makes the shared device checks.
struct Plain {
    number: u64,
    handler:
        fn(&HypercallRequest, Option<&str>, &DeviceBusState, &NetworkState) -> HypercallDisposition,
    unread_firmware: UnmodelledError,
    not_open: UnmodelledError,
}

const STOP_TX: Plain = Plain {
    number: NET_STOP_TX_DMA,
    handler: stop_tx_dma,
    unread_firmware: tx_dma::STOP_UNREAD_FIRMWARE,
    not_open: tx_dma::STOP_DEVICE_NOT_OPEN,
};

const STOP_RX: Plain = Plain {
    number: NET_STOP_RX_DMA,
    handler: stop_rx_dma,
    unread_firmware: rx_dma::STOP_UNREAD_FIRMWARE,
    not_open: rx_dma::STOP_DEVICE_NOT_OPEN,
};

const ADD_MULTICAST: Plain = Plain {
    number: NET_ADD_MULTICAST_ADDRESS,
    handler: add_multicast_address,
    unread_firmware: multicast::ADD_UNREAD_FIRMWARE,
    not_open: multicast::ADD_DEVICE_NOT_OPEN,
};

const REMOVE_MULTICAST: Plain = Plain {
    number: NET_REMOVE_MULTICAST_ADDRESS,
    handler: remove_multicast_address,
    unread_firmware: multicast::REMOVE_UNREAD_FIRMWARE,
    not_open: multicast::REMOVE_DEVICE_NOT_OPEN,
};

const PLAIN: [Plain; 4] = [STOP_TX, STOP_RX, ADD_MULTICAST, REMOVE_MULTICAST];

impl Start {
    fn request(&self, r5: u64, r6: u64) -> HypercallRequest {
        request(self.number, 1, 0, r5, r6)
    }

    /// The disposition of `call` at 4.93 for a network with no DMA.
    fn idle(
        &self,
        call: &HypercallRequest,
        devices: &DeviceBusState,
        storage: &GuestMemory,
    ) -> HypercallDisposition {
        (self.handler)(
            call,
            Some("4.93"),
            devices,
            &NetworkState::default(),
            storage,
        )
    }
}

fn request(number: u64, bus: u64, device: u64, r5: u64, r6: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..4].copy_from_slice(&[bus, device, r5, r6]);
    HypercallRequest {
        unit: UnitId::new(0),
        number,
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

fn network(changes: &[NetworkChange]) -> NetworkState {
    let mut network = NetworkState::default();
    for change in changes {
        network.apply(change.clone());
    }
    network
}

/// Both DMA running, with a queued transmit start.
fn busy() -> NetworkState {
    network(&[
        NetworkChange::RxDmaStarted(DESCRIPTOR as u32),
        NetworkChange::TxDmaStarted(DESCRIPTOR as u32),
        NetworkChange::TxDmaQueued(NEXT),
    ])
}

fn answered(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7]))
}

/// An answer 0 with `change`. The model sends no frame, so a transmit start is
/// a stub.
fn changed(change: NetworkChange) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    if matches!(
        change,
        NetworkChange::TxDmaStarted(_) | NetworkChange::TxDmaQueued(_)
    ) {
        answer = answer.assuming(unmodelled("the transmit of a network frame"));
    }
    answer.push_change(change);
    HypercallDisposition::Answered(answer)
}

fn refused(request: &HypercallRequest, what: Gap) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// [OFW-4.93 lv1 a:0x243618] and [OFW-4.93 lv1 a:0x242B24] store only the
/// low word of r5 in the controller's register.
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
    for start in STARTS {
        for (r5, descriptor) in cases {
            assert_eq!(
                start.idle(&start.request(r5, 0), &mapped(), &owned()),
                changed((start.started)(descriptor as u32)),
                "{} r5 {r5:#x}",
                start.number
            );
        }
    }
}

/// [OFW-4.93 lv2_kernel a:0x80000000000A4C90-0x80000000000A4CB0] and
/// [OFW-4.93 lv2_kernel a:0x80000000000A59C4-0x80000000000A5A48] store status nibble 10.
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
    let storages = [
        ("no window", GuestMemory::new(0)),
        ("status 0", storage_with(&[], 0)),
        ("nibble 9", storage_with(&[DESCRIPTOR], 0x9FFF_FFFF)),
        ("nibble 11", storage_with(&[DESCRIPTOR], 0xB000_0000)),
        ("next owned", storage_with(&[NEXT], 0xA000_0000)),
    ];
    assert_eq!(storages.len(), 5);
    for start in STARTS {
        for (case, r5, devices, what) in &cases {
            let call = start.request(*r5, 0);
            assert_eq!(
                start.idle(&call, devices, &owned()),
                refused(&call, what.what),
                "{} {case}",
                start.number
            );
        }
        for (case, storage) in &storages {
            let call = start.request(DESCRIPTOR, 0);
            assert_eq!(
                start.idle(&call, &mapped(), storage),
                refused(&call, UNOWNED_DESCRIPTOR.what),
                "{} {case}",
                start.number
            );
        }
    }
}

/// - 185: [OFW-4.93 lv1 a:0x3072D0-0x3072E4], the device checks, before
///   [OFW-4.93 lv1 a:0x307324-0x307330], the state word check.
/// - 186: [OFW-4.93 lv1 a:0x307774-0x307788] before
///   [OFW-4.93 lv1 a:0x3077C8-0x3077D4].
/// - 187: [OFW-4.93 lv1 a:0x307530-0x307544] before
///   [OFW-4.93 lv1 a:0x307584-0x307590].
/// - 188: [OFW-4.93 lv1 a:0x3070B8-0x3070CC] before
///   [OFW-4.93 lv1 a:0x30710C-0x307118].
/// - 189: [OFW-4.93 lv1 a:0x308864-0x308878] before
///   [OFW-4.93 lv1 a:0x3088BC].
/// - 190: [OFW-4.93 lv1 a:0x308650-0x308664] before
///   [OFW-4.93 lv1 a:0x3086A4-0x3086B0].
#[test]
fn each_failed_device_check_gets_its_marked_status_before_the_open_check() {
    let cases = [
        (5, 0, NETWORK_DMA_BUS_RANGE_R3),
        ((1 << 32) | 1, 0, NETWORK_DMA_BUS_RANGE_R3),
        (0, 0, NETWORK_DMA_NO_BUS_R3),
        (4, 0, NETWORK_DMA_NO_BUS_R3),
        (1, 1, NETWORK_DMA_NO_DEVICE_R3),
        (1, 1 << 32, NETWORK_DMA_NO_DEVICE_R3),
    ];
    assert_eq!(cases.len(), 6);
    for devices in [DeviceBusState::default(), mapped()] {
        for (bus, device, r3) in cases {
            for start in STARTS {
                let call = request(start.number, bus, device, DESCRIPTOR, 1);
                assert_eq!(
                    start.idle(&call, &devices, &owned()),
                    answered(r3),
                    "{}: bus {bus:#x} device {device:#x}",
                    start.number
                );
            }
            for plain in PLAIN {
                let call = request(plain.number, bus, device, DESCRIPTOR, 2);
                assert_eq!(
                    (plain.handler)(&call, Some("4.93"), &devices, &busy()),
                    answered(r3),
                    "{}: bus {bus:#x} device {device:#x}",
                    plain.number
                );
            }
        }
    }
}

/// - 187: [OFW-4.93 lv1 a:0x307660-0x307664], the r6 check, before
///   [OFW-4.93 lv1 a:0x243558-0x243568], the running DMA check.
/// - 189: [OFW-4.93 lv1 a:0x308994-0x308998] before
///   [OFW-4.93 lv1 a:0x2429E4-0x242A0C].
#[test]
fn an_r6_other_than_0_then_a_busy_dma_fails_the_call_before_the_descriptor() {
    let cases = [
        (DESCRIPTOR, 1, false, NETWORK_DMA_START_R6_R3),
        (DESCRIPTOR, 1 << 32, false, NETWORK_DMA_START_R6_R3),
        (DESCRIPTOR, 1, true, NETWORK_DMA_START_R6_R3),
        (DESCRIPTOR, 0, true, NETWORK_DMA_START_BUSY_R3),
        (NEXT, 0, true, NETWORK_DMA_START_BUSY_R3),
        (1, 0, true, NETWORK_DMA_START_BUSY_R3),
        (0, 0, true, NETWORK_DMA_START_BUSY_R3),
    ];
    assert_eq!(cases.len(), 7);
    let storage = GuestMemory::new(0);
    for start in STARTS {
        for (r5, r6, runs, r3) in cases {
            let network = if runs {
                busy()
            } else {
                NetworkState::default()
            };
            let call = start.request(r5, r6);
            assert_eq!(
                (start.handler)(&call, Some("4.93"), &mapped(), &network, &storage),
                answered(r3),
                "{} r5 {r5:#x} r6 {r6:#x}",
                start.number
            );
        }
    }
}

/// [OFW-4.93 lv1 a:0x24356C-0x243584] stores all 64 bits of r5 in an empty
/// queue, and reads nothing at the descriptor.
#[test]
fn a_start_while_the_transmit_dma_runs_queues_r5_with_no_descriptor_check() {
    let running = network(&[NetworkChange::TxDmaStarted(DESCRIPTOR as u32)]);
    let storage = GuestMemory::new(0);
    for (r5, disposition) in [
        (NEXT, changed(NetworkChange::TxDmaQueued(NEXT))),
        (1, changed(NetworkChange::TxDmaQueued(1))),
        (1 << 32, changed(NetworkChange::TxDmaQueued(1 << 32))),
        (0, answered(0)),
    ] {
        assert_eq!(
            start_tx_dma(
                &TX.request(r5, 0),
                Some("4.93"),
                &mapped(),
                &running,
                &storage
            ),
            disposition,
            "r5 {r5:#x}"
        );
    }
}

/// - 185: [OFW-4.93 lv1 a:0x307324-0x307330], the state word check, before
///   [OFW-4.93 lv1 a:0x307400], the r6 check.
/// - 186: [OFW-4.93 lv1 a:0x3077C8-0x3077D4] before
///   [OFW-4.93 lv1 a:0x3078A4].
/// - 187: [OFW-4.93 lv1 a:0x307584-0x307590] before
///   [OFW-4.93 lv1 a:0x307660].
/// - 189: [OFW-4.93 lv1 a:0x3088BC-0x3088C4] before
///   [OFW-4.93 lv1 a:0x308994].
#[test]
fn a_call_before_the_partition_opened_the_network_device_is_a_refusal() {
    let mut other = DeviceBusState::default();
    other.apply(DeviceBusChange::Opened(OpenDevice { bus: 1, device: 1 }));
    for devices in [DeviceBusState::default(), other] {
        for r6 in [0, 2] {
            for start in STARTS {
                let call = start.request(DESCRIPTOR, r6);
                assert_eq!(
                    start.idle(&call, &devices, &owned()),
                    refused(&call, start.not_open.what)
                );
            }
            for plain in PLAIN {
                let call = request(plain.number, 1, 0, DESCRIPTOR, r6);
                assert_eq!(
                    (plain.handler)(&call, Some("4.93"), &devices, &NetworkState::default()),
                    refused(&call, plain.not_open.what)
                );
            }
        }
    }
}

#[test]
fn a_call_at_a_firmware_whose_handler_is_not_read_is_a_refusal_before_any_check() {
    for firmware in [None, Some("3.70"), Some("4.92")] {
        for bus in [1, 5] {
            for start in STARTS {
                let call = request(start.number, bus, 0, DESCRIPTOR, 0);
                assert_eq!(
                    (start.handler)(
                        &call,
                        firmware,
                        &mapped(),
                        &NetworkState::default(),
                        &owned()
                    ),
                    refused(&call, start.unread_firmware.what),
                    "{} {firmware:?} bus {bus}",
                    start.number
                );
            }
            for plain in PLAIN {
                let call = request(plain.number, bus, 0, DESCRIPTOR, 0);
                assert_eq!(
                    (plain.handler)(&call, firmware, &mapped(), &busy()),
                    refused(&call, plain.unread_firmware.what),
                    "{} {firmware:?} bus {bus}",
                    plain.number
                );
            }
        }
    }
}

fn dispatch(hv: &mut Hypervisor, number: u64, registers: &[u64]) -> HypercallAnswer {
    let mut inputs = [0; 8];
    inputs[..registers.len()].copy_from_slice(registers);
    let call = HypercallRequest {
        inputs,
        ..request(number, 1, 0, 0, 0)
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

fn opened_and_mapped() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    open_and_map(&mut hv);
    hv
}

/// - [OFW-4.93 lv1 a:0x242810-0x242818] clears the running word at a stop.
/// - [OFW-4.93 lv1 a:0x23E010-0x23E014] stops the DMA at the close.
/// - [OFW-4.93 lv1 a:0x242880-0x242884] clears the new object's running word.
#[test]
fn a_started_receive_dma_is_busy_until_a_stop_or_the_close_and_then_starts_again() {
    for number in [
        NET_START_TX_DMA,
        NET_STOP_TX_DMA,
        NET_START_RX_DMA,
        NET_STOP_RX_DMA,
    ] {
        assert!(answered_numbers().contains(&number), "{number}");
    }
    let mut hv = opened_and_mapped();
    let start = [1, 0, DESCRIPTOR, 0];
    for (round, end) in [
        ("first", NET_STOP_RX_DMA),
        ("after the stop", CLOSE_DEVICE),
        ("after the reopen", NET_STOP_RX_DMA),
    ] {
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
            NETWORK_DMA_START_BUSY_R3,
            "{round}"
        );
        assert_eq!(hv, before, "{round}");
        assert_eq!(dispatch(&mut hv, end, &[1, 0]).r3, 0, "{round}");
        assert_eq!(hv.groups().network().rx_dma(), None, "{round}");
        if end == CLOSE_DEVICE {
            open_and_map(&mut hv);
        }
    }
}

/// - [OFW-4.93 lv1 a:0x2435CC-0x243628] starts an idle DMA with its queue kept.
/// - [OFW-4.93 lv1 a:0x23DFC4-0x23DFE4] stops the transmit DMA at the close.
/// - [OFW-4.93 lv1 a:0x2439B4-0x2439C0] stops a DMA with its queue kept.
/// - [OFW-4.93 lv1 a:0x2438C4-0x2438D8] empties the queue when no DMA runs.
#[test]
fn a_queued_transmit_start_outlives_a_stop_or_the_close_of_a_running_dma_only() {
    let tx = |hv: &Hypervisor| {
        let network = hv.groups().network();
        (network.tx_dma(), network.queued_tx_dma())
    };
    let descriptor = Some(DESCRIPTOR as u32);
    for end in [NET_STOP_TX_DMA, CLOSE_DEVICE] {
        let mut hv = opened_and_mapped();
        let steps = [
            (NET_START_TX_DMA, DESCRIPTOR, 0, (descriptor, None)),
            (NET_START_TX_DMA, NEXT, 0, (descriptor, Some(NEXT))),
            (end, 0, 0, (None, Some(NEXT))),
            (NET_START_TX_DMA, DESCRIPTOR, 0, (descriptor, Some(NEXT))),
            (
                NET_START_TX_DMA,
                DESCRIPTOR,
                NETWORK_DMA_START_BUSY_R3,
                (descriptor, Some(NEXT)),
            ),
            (end, 0, 0, (None, Some(NEXT))),
            (end, 0, 0, (None, None)),
        ];
        assert_eq!(steps.len(), 7);
        for (step, (number, r5, r3, state)) in steps.into_iter().enumerate() {
            let answer = dispatch(&mut hv, number, &[1, 0, r5, 0]);
            assert_eq!(answer.r3, r3, "end {end} step {step}");
            assert_eq!(tx(&hv), state, "end {end} step {step}");
            if number == CLOSE_DEVICE {
                open_and_map(&mut hv);
                assert_eq!(tx(&hv), state, "step {step}: after the reopen");
            }
        }
    }
}

/// - [OFW-4.93 lv1 a:0x307030-0x307230] and
///   [OFW-4.93 lv1 a:0x3085C8-0x3087C8] read no input after r4.
/// - [OFW-4.93 lv1 a:0x2438D4] and [OFW-4.93 lv1 a:0x2439B8] give 188's 0.
/// - [OFW-4.93 lv1 a:0x308790] gives 190's 0.
#[test]
fn a_stop_gets_0_for_a_running_or_idle_dma_and_reads_no_input_after_r4() {
    for (stop, stopped) in [
        (STOP_TX, NetworkChange::TxDmaStopped),
        (STOP_RX, NetworkChange::RxDmaStopped),
    ] {
        for network in [NetworkState::default(), busy()] {
            for (r5, r6) in [(0, 0), (1, 0), (0, 1), (u64::MAX, u64::MAX)] {
                let call = request(stop.number, 1, 0, r5, r6);
                assert_eq!(
                    (stop.handler)(&call, Some("4.93"), &mapped(), &network),
                    changed(stopped.clone()),
                    "{} r5 {r5:#x} r6 {r6:#x} {network:?}",
                    stop.number
                );
            }
        }
    }
}
