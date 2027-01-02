use super::tests::stop_text;
use cellgov_boot::kernel::KernelRunStop;
use cellgov_boot::kernel::{DeviceOwnedAccess, DeviceOwnedCause, DeviceOwner};
use cellgov_ps3_abi::hw::ohci::HC_CONTROL;
use cellgov_ps3_abi::lv1::device_bus::mmio_region;

/// The owner of a byte through the HcControl register file of the 4.93
/// OHCI controller at bus 1 device `device` in region `address`.
fn controller(device: u64, address: u64) -> DeviceOwner {
    let region = *mmio_region("4.93", 1, device, address).expect("the 4.93 region");
    DeviceOwner {
        region,
        bus_address: region.address + HC_CONTROL,
    }
}

#[test]
fn an_owned_byte_stop_with_two_owners_names_both_devices_in_order() {
    let access = DeviceOwnedAccess {
        cause: DeviceOwnedCause::Table,
        thread: 1,
        pc: None,
        real: 0x84,
        owners: vec![controller(1, 0x301_0000), controller(2, 0x302_0000)],
    };
    assert_eq!(
        stop_text(&KernelRunStop::DeviceOwned(access)),
        "Fatal memory: Stopped: not modelled: the value of a byte that a device owns, when a \
         page table search reads it\n\
         Debug memory: a page table search by hardware thread 1, real address 0x84\n\
         Debug memory: the owner is bus 1 device 1, bus address 0x3010004 in region 0x3010000 \
         (slot 1)\n\
         Debug memory: the owner is bus 1 device 2, bus address 0x3020004 in region 0x3020000 \
         (slot 1)"
    );
}
