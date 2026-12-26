//! `configure_virtual_uart_irq` for a bitmap in a region that
//! `allocate_memory` created.

use super::*;
use crate::group::interrupt::object_table::support::boot_table_before_uart;
use crate::group::interrupt::raise::RaiseState;
use crate::group::memory::storage::{allocated_storage, ALLOCATED_STORAGE_BASE};
use crate::group::uart::set_param::VirtualUartPortParams;
use crate::group::uart::shadow::{status_step, StatusInput};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::ALLOCATE_MEMORY;
use cellgov_ps3_abi::lv1::uart::{game_os_virtual_uart_port, GAME_OS_VIRTUAL_UART_IRQ_CALLS};
use cellgov_time::GuestTicks;

/// The kernel's second boot region in the console capture
/// `lv2_repository_boot_nodes`: 0xA0000 bytes in 64 KB pages.
pub(super) const REGION: MemoryRegion = MemoryRegion {
    lpar_address: 0x0000_5000_0030_0000,
    size: 0xA_0000,
    page_size_exp: 16,
    unit_id: 1,
    counter: 3,
};

/// The kernel's first boot region in the same capture: 0x7900000 bytes in
/// 1 MB pages.
const LARGE_PAGES: MemoryRegion = MemoryRegion {
    lpar_address: 0x0000_6C00_1000_0000,
    size: 0x790_0000,
    page_size_exp: 20,
    unit_id: 1,
    counter: 2,
};

/// The offset of a bitmap across a 4 KB boundary in the second page of
/// [`REGION`].
pub(super) const OFFSET: u64 = 0x1_0FF0;

/// Port 10 is bit 63 - 10 of shadow doubleword 0
/// [OFW-4.93 lv1 a:0x2F2214-0x2F2248].
const PORT: u64 = 10;
const PORT_BIT: u64 = 1 << 53;

/// The call at the `sc` of the 4.93 kernel's call, whose outlet id a
/// source gives, with the bitmap `address`.
fn request(address: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONFIGURE_VIRTUAL_UART_IRQ,
        inputs: [address, 0, 0, 0, 0, 0, 0, 0],
        pc: GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].sc,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

pub(super) fn storage() -> GuestMemory {
    GuestMemory::from_regions(vec![allocated_storage()]).expect("the allocated storage")
}

/// The disposition of the call for a bitmap at `offset` of `region`, the
/// one region that the hypervisor holds, with no interrupt configuration.
fn configure(region: MemoryRegion, offset: u64) -> HypercallDisposition {
    configure_in(&UartState::default(), region, offset)
}

/// The disposition of [`configure`], with the virtual UART's state `uart`.
fn configure_in(uart: &UartState, region: MemoryRegion, offset: u64) -> HypercallDisposition {
    let mut memory = MemoryState::default();
    memory.create(region);
    configure_irq(
        &request(region.lpar_address + offset),
        Some("4.93"),
        &IrqState {
            uart,
            objects: boot_table_before_uart(),
            memory: &memory,
            storage: &storage(),
        },
    )
}

fn written(address: u64, bytes: Vec<u8>) -> Effect {
    Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(address), bytes.len() as u64).expect("a range"),
        bytes: WritePayload::new(bytes),
        source: UnitId::new(1),
        source_time: GuestTicks::ZERO,
    }
}

/// The configuration of the bitmap at `offset` of the one region that the
/// hypervisor holds, whose storage starts at the base of the allocated
/// storage.
fn irq(offset: u64) -> VirtualUartIrq {
    VirtualUartIrq {
        outlet: GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet,
        bitmap: ALLOCATED_STORAGE_BASE + offset,
    }
}

#[test]
fn a_bitmap_in_one_page_of_an_allocated_region_gets_the_outlet_and_its_real_address() {
    // lv1 takes the page size from the region
    // [OFW-4.93 lv1 a:0x2F290C-0x2F2944], translates the address through the
    // region's page array [OFW-4.93 lv1 a:0x2F2954-0x2F2984], and keeps the
    // real address [OFW-4.93 lv1 a:0x2F1834]. The last bitmap crosses a
    // 64 KB boundary in a 1 MB page.
    for (region, offset) in [
        (REGION, 0),
        (REGION, 0x1_0000 - 33),
        (REGION, OFFSET),
        (LARGE_PAGES, 0x1_0000 - 16),
    ] {
        let irq = irq(offset);
        let mut expected = HypercallAnswer::lv1_status(0, [irq.outlet, 0, 0, 0, 0, 0, 0]);
        expected.effects.push(written(irq.bitmap, vec![0; 32]));
        expected.push_change(InterruptChange::OutletConstructed(EventReceivePort::new(
            irq.outlet,
        )));
        expected.push_change(UartChange::IrqConfigured(irq));
        assert_eq!(
            configure(region, offset),
            HypercallDisposition::Answered(expected),
            "{region:x?} {offset:#x}"
        );
    }
}

#[test]
fn a_bitmap_that_fails_a_check_of_an_allocated_region_gets_lv1s_r3() {
    // lv1 checks the region [OFW-4.93 lv1 a:0x2CE798-0x2CE7A8], the size
    // [OFW-4.93 lv1 a:0x2F2914-0x2F2924], then the page of the first byte and
    // of the byte after the end [OFW-4.93 lv1 a:0x2F2928-0x2F2944]. It reads
    // the virtual UART's outlet after these checks
    // [OFW-4.93 lv1 a:0x2F1474-0x2F1480], so a call after a configuration gets
    // the same r3.
    let mut configured = UartState::default();
    configured.apply(UartChange::IrqConfigured(irq(OFFSET)));
    for (offset, r3) in [
        (0x1_0000 - 32, 0x0000_0001_FFFF_FFEF),
        (0x1_0000 - 1, 0x0000_0001_FFFF_FFEF),
        (REGION.size - 32, 0x0000_0001_FFFF_FFEF),
        (REGION.size - 31, 0x0000_0001_FFFF_FFF8),
        (REGION.size, 0x0000_0001_FFFF_FFFA),
    ] {
        for uart in [&UartState::default(), &configured] {
            assert_eq!(
                configure_in(uart, REGION, offset),
                HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
                "{offset:#x} {:?}",
                uart.irq()
            );
        }
    }
}

#[test]
fn a_status_step_writes_the_shadow_in_the_storage_of_the_region() {
    let hv = configured_hypervisor();
    let interrupt = hv.groups().interrupt();
    let storage = storage();
    let input = StatusInput {
        uart: hv.groups().uart(),
        raise: RaiseState {
            bitmaps: interrupt.bitmaps(),
            ports: interrupt.ports(),
            paused: interrupt.paused(),
            storage: &storage,
        },
    };
    // The kernel's receive trigger, the buffer size less 1, sets the receive
    // status for one received byte
    // [OFW-4.93 lv2_kernel a:0x80000000000177bc-0x80000000000177ec].
    let trigger = game_os_virtual_uart_port("4.93", PORT)
        .expect("the port of the kernel's open")
        .rx_buffer_size
        - 1;
    let params = VirtualUartPortParams {
        port: PORT,
        tx_trigger: trigger,
        rx_trigger: trigger,
        interrupt_mask: 2,
    };
    let mut answer = HypercallAnswer::lv1_status(0, []);
    status_step(&request(0), "4.93", &input, &params, 1, &mut answer).expect("the status step");
    assert_eq!(
        answer.effects,
        vec![written(
            ALLOCATED_STORAGE_BASE + OFFSET,
            PORT_BIT.to_be_bytes().to_vec()
        )]
    );
}

#[test]
fn the_hypervisor_configures_a_bitmap_in_the_region_that_its_own_allocation_gave() {
    assert_eq!(
        configured_hypervisor().groups().uart().irq(),
        Some(&irq(OFFSET))
    );
}

/// A 4.93 hypervisor after a call that allocates a region of the size of
/// [`REGION`], and a call that configures a bitmap at [`OFFSET`] of it.
fn configured_hypervisor() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.hold_boot_objects_below(GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet);
    let allocate = HypercallRequest {
        number: ALLOCATE_MEMORY,
        inputs: [REGION.size, 16, 0, 0, 0, 0, 0, 0],
        ..request(0)
    };
    let HypercallDisposition::Answered(answer) = hv.dispatch_with(&allocate, &storage()) else {
        panic!("the allocation is a refusal");
    };
    let region = answer.outputs().expect("r4 to r10")[0];
    let disposition = hv.dispatch_with(&request(region + OFFSET), &storage());
    assert!(
        matches!(&disposition, HypercallDisposition::Answered(answer) if answer.r3 == 0),
        "{disposition:?}"
    );
    hv
}
