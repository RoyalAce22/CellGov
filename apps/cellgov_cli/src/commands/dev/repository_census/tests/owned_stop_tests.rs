use super::tests::stop_text;
use cellgov_boot::kernel::KernelRunStop;
use cellgov_boot::kernel::{DeviceOwnedAccess, DeviceOwnedCause, DeviceOwner};
use cellgov_lv1::HypercallRefusal;
use cellgov_ps3_abi::hw::ohci::HC_CONTROL;
use cellgov_ps3_abi::lv1::call as lv1_call;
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
        "Fatal memory: Stopped: not modelled: the value of a byte that a device owns\n\
         Debug memory: an access at EA 0x8000000000000080 by hardware thread 0 at pc \
         0x800000000024f000, real address 0x80\n\
         Debug memory: the owner is bus 1 device 1, bus address 0x3010004 in region 0x3010000 \
         (slot 1)"
    );

    // A hypercall that reaches such a byte has the same reason.
    let refusal = HypercallRefusal::DeviceOwnedByte {
        number: lv1_call::READ_HTAB_ENTRIES,
        unit: cellgov_event::UnitId::new(1),
        pc: 0x40,
        what: "a page table read",
        addr: 0x80,
        owner: 0x100,
        owners: 2,
    };
    assert_eq!(
        stop_text(&KernelRunStop::Refused(refusal)),
        "Fatal lv1: Stopped: not modelled: the value of a byte that a device owns\n\
         Debug lv1: read_htab_entries (95) from UnitId(1) at pc 0x0000000000000040: a page table \
         read at real 0x0000000000000080, a byte that the device of the register file at real \
         0x0000000000000100 owns (owners: 2)"
    );
}

#[test]
fn an_owned_table_stop_with_no_pc_names_the_real_address_and_the_owning_device() {
    let access = census_owned(DeviceOwnedCause::Table, None);
    assert_eq!(
        stop_text(&KernelRunStop::DeviceOwned(access)),
        "Fatal memory: Stopped: not modelled: the value of a byte that a device owns, when a \
         page table search reads it\n\
         Debug memory: a page table search by hardware thread 0, real address 0x80\n\
         Debug memory: the owner is bus 1 device 1, bus address 0x3010004 in region 0x3010000 \
         (slot 1)"
    );
}
