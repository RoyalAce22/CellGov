use super::*;
use cellgov_boot::kernel::DeviceOwner;
use cellgov_ps3_abi::hw::ohci::HC_CONTROL;
use cellgov_ps3_abi::lv1::device_bus::mmio_region;

const EA: u64 = 0x8000_0000_0000_0080;

/// A stop of hardware thread 0 by `cause` at real address 0x80, a byte
/// that the register file at the base of the 4.93 region in slot 1 of
/// device 1 of bus 1 owns.
fn census_owned(cause: DeviceOwnedCause, pc: Option<u64>) -> DeviceOwnedAccess {
    let region = *mmio_region("4.93", 1, 1, 0x301_0000).expect("the 4.93 region");
    DeviceOwnedAccess {
        cause,
        thread: 0,
        pc,
        real: 0x80,
        owners: vec![DeviceOwner {
            region,
            bus_address: region.address + HC_CONTROL,
        }],
    }
}

#[test]
fn an_owned_byte_stop_names_its_ea_its_real_address_and_the_owning_device() {
    let access = census_owned(
        DeviceOwnedCause::Storage { ea: EA },
        Some(0x8000_0000_0024_F000),
    );
    assert_eq!(
        stop_text(&KernelRunStop::DeviceOwned(access)),
        "an access to real address 0x80 and EA 0x8000000000000080 by hardware thread 0 at pc \
         0x800000000024f000, a byte that bus 1 device 1 owns through its register file at bus \
         address 0x3010004 in region 0x3010000 (slot 1), so CellGov does not know its value"
    );
}

#[test]
fn an_owned_table_stop_with_no_pc_names_the_real_address_and_the_owning_device() {
    let access = census_owned(DeviceOwnedCause::Table, None);
    assert_eq!(
        stop_text(&KernelRunStop::DeviceOwned(access)),
        "a page table search at real address 0x80 by hardware thread 0, a byte that bus 1 \
         device 1 owns through its register file at bus address 0x3010004 in region 0x3010000 \
         (slot 1), so CellGov does not know its value"
    );
}
