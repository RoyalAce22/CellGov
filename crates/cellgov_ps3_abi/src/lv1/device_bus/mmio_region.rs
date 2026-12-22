//! The MMIO regions that lv1's init gives devices 1 and 2 of bus 1, the
//! index of each device, and the real address of each region.

/// An MMIO region that lv1's init gives a device in one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MmioRegion {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the region's device.
    pub bus: u64,
    /// The device id of the region's device.
    pub device: u64,
    /// The index of the region's slot in the device.
    pub slot: u64,
    /// The bus address of the region.
    pub address: u64,
    /// The size of the region, in bytes.
    pub size: u64,
}

/// Each MMIO region of devices 1 and 2 of bus 1, by firmware, device and
/// slot.
///
/// lv1's init gives the 4.93 regions of each device:
/// - device 1 [OFW-4.93 lv1 a:0x3A9A60-0x3A9A9C], which the capture
///   [`MMIO_MAP_CAPTURE`] reads in slots 0 to 2;
/// - device 2 [OFW-4.93 lv1 a:0x3A9AB4-0x3A9AF0], which the capture
///   [`MMIO_DEVICE_2_CAPTURE`] reads in slots 0 to 2.
///
/// Each capture reads the other 5 slots of its device empty.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The MMIO region list`.
///
/// [`MMIO_DEVICE_2_CAPTURE`]: super::MMIO_DEVICE_2_CAPTURE
/// [`MMIO_MAP_CAPTURE`]: super::MMIO_MAP_CAPTURE
pub const MMIO_REGIONS: &[MmioRegion] = &[
    MmioRegion {
        firmware: "4.93",
        bus: 1,
        device: 1,
        slot: 0,
        address: 0x2400,
        size: 0x200,
    },
    MmioRegion {
        firmware: "4.93",
        bus: 1,
        device: 1,
        slot: 1,
        address: 0x301_0000,
        size: 0x1_0000,
    },
    MmioRegion {
        firmware: "4.93",
        bus: 1,
        device: 1,
        slot: 2,
        address: 0x381_0000,
        size: 0x1_0000,
    },
    MmioRegion {
        firmware: "4.93",
        bus: 1,
        device: 2,
        slot: 0,
        address: 0x2600,
        size: 0x200,
    },
    MmioRegion {
        firmware: "4.93",
        bus: 1,
        device: 2,
        slot: 1,
        address: 0x302_0000,
        size: 0x1_0000,
    },
    MmioRegion {
        firmware: "4.93",
        bus: 1,
        device: 2,
        slot: 2,
        address: 0x382_0000,
        size: 0x1_0000,
    },
];

/// Whether a source gives every MMIO region of device `device` of bus
/// `bus` at the firmware version `firmware`.
pub fn mmio_regions_read(firmware: &str, bus: u64, device: u64) -> bool {
    MMIO_REGIONS
        .iter()
        .any(|region| region.firmware == firmware && region.bus == bus && region.device == device)
}

/// The MMIO region of device `device` of bus `bus` whose bus address is
/// `bus_address`, or `None` when the device has no such region.
///
/// The device's MMIO map function compares the address for equality
/// [OFW-4.93 lv1 a:0x228C90-0x228C98].
pub fn mmio_region(
    firmware: &str,
    bus: u64,
    device: u64,
    bus_address: u64,
) -> Option<&'static MmioRegion> {
    region_in(MMIO_REGIONS, firmware, bus, device, bus_address)
}

/// The region of `regions` that [`mmio_region`] finds.
fn region_in<'a>(
    regions: &'a [MmioRegion],
    firmware: &str,
    bus: u64,
    device: u64,
    bus_address: u64,
) -> Option<&'a MmioRegion> {
    regions.iter().find(|region| {
        region.firmware == firmware
            && region.bus == bus
            && region.device == device
            && region.address == bus_address
    })
}

/// The index that lv1's init gives a device of [`MMIO_REGIONS`] in one
/// firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MmioDeviceIndex {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the device.
    pub bus: u64,
    /// The device id of the device.
    pub device: u64,
    /// The index, which lv1 keeps as the word at +128 of the device.
    pub index: u32,
}

/// The index of each device of [`MMIO_REGIONS`], by firmware and device.
///
/// lv1's init gives these 4.93 indexes:
/// - device 1 gets index 3 [OFW-4.93 lv1 a:0x3A9A4C-0x3A9A5C];
/// - device 2 gets index 4 [OFW-4.93 lv1 a:0x3A9AA0-0x3A9AB0].
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The MMIO device index`.
pub const MMIO_DEVICE_INDEXES: &[MmioDeviceIndex] = &[
    MmioDeviceIndex {
        firmware: "4.93",
        bus: 1,
        device: 1,
        index: 3,
    },
    MmioDeviceIndex {
        firmware: "4.93",
        bus: 1,
        device: 2,
        index: 4,
    },
];

/// The real address that lv1 gives to bus address 0 of a system bus
/// device [OFW-4.93 lv1 a:0x22BE2C-0x22BE44].
pub const MMIO_REAL_BASE: u64 = 0x240_0000_0000;

/// The device index for which lv1's address function also adds the
/// doubleword at +480 of the bus object
/// [OFW-4.93 lv1 a:0x22BE20] [OFW-4.93 lv1 a:0x22BE4C-0x22BE60].
pub const MMIO_BUS_DOUBLEWORD_INDEX: u32 = 6;

/// The answer of [`mmio_real_address`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MmioRealAddress {
    /// The region lies at this real address.
    Real(u64),
    /// [`mmio_region`] gives no region.
    NoRegion,
    /// No lv1 image read shows the index of the region's device.
    NoIndex,
    /// The device has [`MMIO_BUS_DOUBLEWORD_INDEX`]. CellGov does not hold
    /// the doubleword of the bus object that lv1 adds for that index.
    BusDoubleword,
}

/// The real address of the MMIO region at `bus_address` of device
/// `device` of bus `bus`.
///
/// The real address is [`MMIO_REAL_BASE`] plus the bus address. For a
/// device whose index in [`MMIO_DEVICE_INDEXES`] is
/// [`MMIO_BUS_DOUBLEWORD_INDEX`], lv1 also adds a doubleword of the bus
/// object.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The MMIO real address`.
pub fn mmio_real_address(
    firmware: &str,
    bus: u64,
    device: u64,
    bus_address: u64,
) -> MmioRealAddress {
    real_address_in(
        MMIO_REGIONS,
        MMIO_DEVICE_INDEXES,
        firmware,
        bus,
        device,
        bus_address,
    )
}

/// The answer of [`mmio_real_address`] over the tables `regions` and
/// `indexes`.
pub fn real_address_in(
    regions: &[MmioRegion],
    indexes: &[MmioDeviceIndex],
    firmware: &str,
    bus: u64,
    device: u64,
    bus_address: u64,
) -> MmioRealAddress {
    let Some(region) = region_in(regions, firmware, bus, device, bus_address) else {
        return MmioRealAddress::NoRegion;
    };
    let Some(entry) = indexes
        .iter()
        .find(|entry| (entry.firmware, entry.bus, entry.device) == (firmware, bus, device))
    else {
        return MmioRealAddress::NoIndex;
    };
    if entry.index == MMIO_BUS_DOUBLEWORD_INDEX {
        return MmioRealAddress::BusDoubleword;
    }
    MmioRealAddress::Real(MMIO_REAL_BASE + region.address)
}

/// The r3 of `write_htab_entry` for a valid entry whose page lies in an
/// MMIO mapping and is larger than the mapping's pages:
/// `LV1_ACCESS_VIOLATION` (-5), with r6 marked.
///
/// The check of an MMIO page does not read the writer's read only flag.
/// The writer stores the WIMG of an I/O range for the page; see
/// [`crate::lv1::page_table::stored_io_wimg`].
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `The MMIO memory region` and `The page size check of an MMIO page`.
pub const WRITE_HTAB_MMIO_PAGE_SIZE_R3: u64 = 0x0000_0008_FFFF_FFFB;
