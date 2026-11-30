use super::*;
use crate::lv1::device_bus::mmio_region;
use crate::lv1::repository::{field, first_field, NODES};

/// The first value of the bus node of lpar 1 at `firmware` whose last
/// three key words are `n`, or `None` when the repository table holds no
/// such node.
fn bus_value(firmware: &str, bus: u64, n: [u64; 3]) -> Option<u64> {
    NODES
        .iter()
        .find(|node| {
            let key = &node.key;
            key.n1 == first_field(b"bus", bus)
                && [key.n2, key.n3, key.n4] == n
                && node.firmware.contains(&firmware)
        })
        .map(|node| node.v1)
}

#[test]
fn each_controller_region_has_the_ohci_region_type_of_a_usb_device() {
    assert_eq!(OHCI_CONTROLLERS.len(), 2);
    for c in OHCI_CONTROLLERS {
        let dev = field(b"dev", c.device);
        let slot = (0..8)
            .find(|&k| {
                bus_value(
                    c.firmware,
                    c.bus,
                    [dev, field(b"reg", k), field(b"data", 0)],
                ) == Some(c.region)
            })
            .unwrap_or_else(|| panic!("no repository region at 0x{:x}", c.region));
        let region_type = [dev, field(b"reg", slot), field(b"type", 0)];
        assert_eq!(
            bus_value(c.firmware, c.bus, region_type),
            Some(OHCI_REGION_TYPE),
            "{c:?}"
        );
        // Linux `arch/powerpc/platforms/ps3/platform.h`: PS3_DEV_TYPE_SB_USB = 4.
        let device_type = [dev, field(b"type", 0), 0];
        assert_eq!(bus_value(c.firmware, c.bus, device_type), Some(4), "{c:?}");
    }
}

#[test]
fn each_controller_region_holds_every_modelled_register() {
    assert_eq!(OHCI_CONTROLLERS.len(), 2);
    for c in OHCI_CONTROLLERS {
        let region = mmio_region(c.firmware, c.bus, c.device, c.region)
            .unwrap_or_else(|| panic!("no MMIO region for {c:?}"));
        assert_eq!(region.slot, 1, "{c:?}");
        assert!(HC_RH_DESCRIPTOR_B + 4 <= region.size, "{c:?}");
    }
}

#[test]
fn the_halt_read_back_passes_every_hccontrol_bit_but_the_list_enables() {
    let [first, flush] = OHCI_HALT_READERS else {
        panic!("{OHCI_HALT_READERS:?}");
    };
    // rlwinm r0,r0,26,4,31 then rlwinm r0,r0,6,0,31 keeps ControlBulkServiceRatio.
    assert_eq!((first.kept, first.passes), (0, 0xFFFF_FFC3));
    assert_eq!(first.writer, Some(OHCI_HALT_STORES[0].store));
    assert_eq!((flush.kept, flush.passes, flush.writer), (0, 0, None));
}
